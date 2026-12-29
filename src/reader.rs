use std::sync::Arc;

use blitz_traits::net::NetProvider;
use gpui::RenderImage;

use crate::book::{Book, BookError};
use crate::font_scale;
use crate::reader_css::reader_css;
use crate::render::{ChapterRenderer, RenderParams};
use crate::state::{ReadingPosition, Settings};

pub const CHAPTER_GAP: f32 = 24.0;

#[derive(Clone)]
pub struct PaintedSlice {
    pub image: Arc<RenderImage>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

pub struct ReaderLayout {
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub total_height: f32,
    pub chapter_count: usize,
    pub chapters: Vec<ChapterRenderer>,
    pub offsets: Vec<f32>,
    pub heights: Vec<f32>,
}

impl ReaderLayout {
    pub fn build(
        book: &Book,
        settings: &Settings,
        dark: bool,
        width: f32,
        height: f32,
        scale: f32,
    ) -> Result<Self, BookError> {
        let css = reader_css(settings, dark);
        let factor = crate::reader_css::font_scale(settings);
        let resources = font_scale::resources(book.resources.clone(), factor);
        let params = RenderParams {
            width,
            height,
            scale,
            dark,
        };
        let xml = book.extension() == "epub";
        let mut layout = Self::empty(book.chapter_count(), width, height);
        for index in 0..book.chapter_count() {
            let renderer = build_chapter(
                book,
                index,
                &css,
                factor,
                &resources,
                xml,
                params,
            )?;
            layout.push_chapter(renderer);
        }
        Ok(layout)
    }

    fn empty(chapter_count: usize, width: f32, height: f32) -> Self {
        Self {
            viewport_width: width,
            viewport_height: height,
            total_height: 0.0,
            chapter_count,
            chapters: Vec::with_capacity(chapter_count),
            offsets: Vec::with_capacity(chapter_count),
            heights: Vec::with_capacity(chapter_count),
        }
    }

    fn push_chapter(&mut self, renderer: ChapterRenderer) {
        let height = renderer.content_height().max(1.0);
        if self.chapters.is_empty() {
            self.viewport_width = renderer.logical_width();
            self.viewport_height = renderer.logical_height();
        } else {
            self.total_height += CHAPTER_GAP;
        }
        let top = self.total_height;
        self.offsets.push(top);
        self.heights.push(height);
        self.total_height += height;
        self.chapters.push(renderer);
    }

    pub fn is_complete(&self) -> bool {
        self.chapters.len() >= self.chapter_count
    }

    pub fn max_scroll(&self) -> f32 {
        (self.total_height - self.viewport_height).max(0.0)
    }

    fn chapter_at(&self, y: f32) -> usize {
        let count = self.offsets.len();
        if count == 0 {
            return 0;
        }
        let y = y.max(0.0);
        let index = match self.offsets.binary_search_by(|offset| {
            offset
                .partial_cmp(&y)
                .unwrap_or(std::cmp::Ordering::Less)
        }) {
            Ok(index) => index,
            Err(index) => index.saturating_sub(1),
        };
        if index + 1 < count && y >= self.offsets[index] + self.heights[index] {
            index + 1
        } else {
            index.min(count - 1)
        }
    }

    /// Fraction read for the scroll offset: 0 at the document start, 1 at
    /// the end (or 1 when the document fits without scrolling).
    pub fn progress_at(&self, scroll_y: f32) -> f32 {
        let max = self.max_scroll();
        if max <= 0.0 {
            return 1.0;
        }
        (scroll_y.clamp(0.0, max) / max).clamp(0.0, 1.0)
    }

    pub fn position_at(&self, scroll_y: f32) -> ReadingPosition {
        if self.heights.is_empty() {
            return ReadingPosition::default();
        }
        let y = scroll_y.clamp(0.0, self.max_scroll());
        let chapter = self.chapter_at(y);
        let local = (y - self.offsets[chapter]).max(0.0);
        let max = (self.heights[chapter] - self.viewport_height).max(0.0);
        let fraction = if max > 0.0 {
            (local / max).clamp(0.0, 1.0)
        } else {
            0.0
        };
        ReadingPosition { chapter, fraction }
    }

    pub fn scroll_for_position(&self, position: &ReadingPosition) -> f32 {
        if self.offsets.is_empty() {
            return 0.0;
        }
        let chapter = position.chapter.min(self.offsets.len() - 1);
        let max = (self.heights[chapter] - self.viewport_height).max(0.0);
        let local = position.fraction.clamp(0.0, 1.0) * max;
        (self.offsets[chapter] + local).min(self.max_scroll())
    }

    /// Scroll offset inside `chapter` that shows `anchor` at the top.
    pub fn anchor_offset(&self, chapter: usize, anchor: &str) -> Option<f32> {
        let renderer = self.chapters.get(chapter)?;
        let offset = renderer.fragment_offset(anchor)?;
        let max = (self.heights[chapter] - self.viewport_height).max(0.0);
        Some(offset.min(max))
    }

    /// Ensure the slices covering the viewport at `scroll_y` are rendered and
    /// return them positioned relative to the reading column (content
    /// coordinates, i.e. before subtracting the scroll offset).
    pub fn visible_slices(&mut self, scroll_y: f32) -> Result<Vec<PaintedSlice>, String> {
        let scroll_y = scroll_y.clamp(0.0, self.max_scroll());
        let viewport_end = scroll_y + self.viewport_height;
        // Only the slices in the current viewport are kept in memory. This
        // keeps scrolling through a long book bounded in RAM; a slice that
        // leaves the viewport is rasterized again when it returns.
        let mut planned = Vec::with_capacity(self.chapters.len());
        for chapter in 0..self.chapters.len() {
            let start = self.offsets[chapter];
            let end = start + self.heights[chapter];
            if end <= scroll_y || start >= viewport_end {
                planned.push(None);
            } else {
                let local_top = (scroll_y - start).max(0.0);
                planned.push(Some(self.chapters[chapter].visible_slices(local_top)));
            }
        }
        for (chapter, range) in planned.iter().enumerate() {
            if let Some(range) = range {
                self.chapters[chapter].retain_cached_slices(|index| range.contains(&index));
            } else {
                self.chapters[chapter].clear_cached_slices();
            }
        }

        let mut out = Vec::new();
        for (chapter, range) in planned.into_iter().enumerate() {
            let Some(range) = range else {
                continue;
            };
            let start = self.offsets[chapter];
            let width = self.chapters[chapter].logical_width();
            let height = self.chapters[chapter].logical_height();
            for index in range {
                let top = start + self.chapters[chapter].slice_top(index);
                if top >= viewport_end || top + height <= scroll_y {
                    continue;
                }
                let image = self.chapters[chapter].render_slice(index)?;
                out.push(PaintedSlice {
                    image,
                    x: 0.0,
                    y: top,
                    width,
                    height,
                });
            }
        }
        Ok(out)
    }

    /// Link at a point in the reading column, using coordinates relative to
    /// the column's viewport (CSS px).
    pub fn link_at(&self, scroll_y: f32, x: f32, y: f32) -> Option<String> {
        if self.chapters.is_empty() {
            return None;
        }
        let document_y = scroll_y + y;
        let chapter = self.chapter_at(document_y);
        let local_y = document_y - self.offsets[chapter];
        self.chapters[chapter].link_at(x, local_y)
    }

    /// Whether a checkbox sits at a point in the reading column (CSS px,
    /// relative to the column viewport).
    pub fn checkbox_at(&self, scroll_y: f32, x: f32, y: f32) -> bool {
        if self.chapters.is_empty() {
            return false;
        }
        let document_y = scroll_y + y;
        let chapter = self.chapter_at(document_y);
        let local_y = document_y - self.offsets[chapter];
        self.chapters[chapter].checkbox_at(x, local_y)
    }

    /// Toggle the checkbox at a point. Returns `(chapter, checked, ordinal, states)`:
    /// the chapter it lives in, its new checked state, its index in document
    /// order across all chapters, and every checkbox's state in document
    /// order. Returns `None` when there is no checkbox there.
    pub fn toggle_checkbox_at(
        &mut self,
        scroll_y: f32,
        x: f32,
        y: f32,
    ) -> Option<(usize, bool, usize, Vec<bool>)> {
        if self.chapters.is_empty() {
            return None;
        }
        let document_y = scroll_y + y;
        let chapter = self.chapter_at(document_y);
        let local_y = document_y - self.offsets[chapter];
        let (local_ordinal, checked) = self.chapters[chapter].toggle_checkbox_at(x, local_y)?;
        let before: usize = self
            .chapters
            .iter()
            .take(chapter)
            .map(|renderer| renderer.checkbox_count())
            .sum();
        Some((chapter, checked, before + local_ordinal, self.checkbox_states()))
    }

    /// Checked state of every rendered checkbox, in document order.
    pub fn checkbox_states(&self) -> Vec<bool> {
        self.chapters
            .iter()
            .flat_map(|chapter| chapter.checkbox_states())
            .collect()
    }

    /// Force the checkbox with the given document-order `ordinal` to
    /// `checked` in the DOM. Returns the updated states, or `None` when the
    /// ordinal does not exist.
    pub fn apply_checkbox_state(&mut self, ordinal: usize, checked: bool) -> Option<Vec<bool>> {
        let mut offset = 0usize;
        for chapter in self.chapters.iter_mut() {
            let count = chapter.checkbox_count();
            if ordinal < offset + count {
                chapter.set_checkbox_state_at(ordinal - offset, checked)?;
                return Some(self.checkbox_states());
            }
            offset += count;
        }
        None
    }

    /// Search every laid-out chapter for `query` and return all match
    /// fragments in reading order. Only chapters built so far are searched;
    /// callers should wait for `is_complete()` for a full-document search.
    pub fn search(&self, query: &str) -> Vec<SearchHit> {
        let mut hits = Vec::new();
        for (chapter, renderer) in self.chapters.iter().enumerate() {
            let chapter_offset = self.offsets.get(chapter).copied().unwrap_or(0.0);
            for m in renderer.search_text(query) {
                hits.push(SearchHit {
                    chapter,
                    x: m.x,
                    // `y` is the reading-order document coordinate (chapter
                    // offset included), which is what the reader scrolls to.
                    y: chapter_offset + m.y,
                    width: m.width,
                    height: m.height,
                });
            }
        }
        hits.sort_by(|a, b| {
            a.y.partial_cmp(&b.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
        });
        hits
    }
}

/// A search hit in reading order: a rect in the reader's document
/// coordinates (CSS px, chapter offsets included, unscrolled).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SearchHit {
    pub chapter: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

pub enum LayoutStep {
    Pending,
    Installed,
    Appended,
    Complete,
}

/// Builds the chapters of a book one at a time. A prefix job builds until the
/// requested chapter is available and installs that prefix; subsequent steps
/// append the remaining chapters. A tail job appends to an existing layout.
pub struct ReaderLayoutJob {
    book: Arc<Book>,
    css: String,
    factor: f32,
    resources: Arc<dyn NetProvider>,
    params: RenderParams,
    xml: bool,
    next_chapter: usize,
    target_chapter: usize,
    pending: Option<ReaderLayout>,
}

impl ReaderLayoutJob {
    pub fn new_prefix(
        book: Arc<Book>,
        settings: &Settings,
        dark: bool,
        width: f32,
        height: f32,
        scale: f32,
        target_chapter: usize,
    ) -> Self {
        let chapter_count = book.chapter_count();
        Self {
            css: reader_css(settings, dark),
            factor: crate::reader_css::font_scale(settings),
            resources: font_scale::resources(book.resources.clone(), crate::reader_css::font_scale(settings)),
            params: RenderParams {
                width,
                height,
                scale,
                dark,
            },
            xml: book.extension() == "epub",
            pending: Some(ReaderLayout::empty(chapter_count, width, height)),
            book,
            next_chapter: 0,
            target_chapter: target_chapter.min(chapter_count.saturating_sub(1)),
        }
    }

    pub fn new_tail(
        book: Arc<Book>,
        settings: &Settings,
        dark: bool,
        width: f32,
        height: f32,
        scale: f32,
        start_chapter: usize,
    ) -> Self {
        let chapter_count = book.chapter_count();
        Self {
            css: reader_css(settings, dark),
            factor: crate::reader_css::font_scale(settings),
            resources: font_scale::resources(book.resources.clone(), crate::reader_css::font_scale(settings)),
            params: RenderParams {
                width,
                height,
                scale,
                dark,
            },
            xml: book.extension() == "epub",
            pending: None,
            book,
            next_chapter: start_chapter.min(chapter_count),
            target_chapter: 0,
        }
    }

    pub fn is_complete(&self) -> bool {
        self.pending.is_none() && self.next_chapter >= self.book.chapter_count()
    }

    pub fn next_chapter(&self) -> usize {
        self.next_chapter
    }

    pub fn raise_target(&mut self, target_chapter: usize) {
        if self.pending.is_some() {
            self.target_chapter = self
                .target_chapter
                .max(target_chapter.min(self.book.chapter_count().saturating_sub(1)));
        }
    }

    pub fn advance(
        &mut self,
        layout: &mut Option<ReaderLayout>,
    ) -> Result<LayoutStep, BookError> {
        if self.next_chapter >= self.book.chapter_count() {
            if self.pending.is_some() {
                *layout = self.pending.take();
                return Ok(LayoutStep::Installed);
            }
            return Ok(LayoutStep::Complete);
        }

        let renderer = build_chapter(
            &self.book,
            self.next_chapter,
            &self.css,
            self.factor,
            &self.resources,
            self.xml,
            self.params,
        )?;
        self.next_chapter += 1;

        if self.pending.is_some() {
            let pending = self.pending.as_mut().expect("pending layout");
            pending.push_chapter(renderer);
            let ready = pending.chapters.len() > self.target_chapter
                || self.next_chapter >= self.book.chapter_count();
            if ready {
                *layout = self.pending.take();
                return Ok(LayoutStep::Installed);
            }
            return Ok(LayoutStep::Pending);
        }

        let Some(layout) = layout.as_mut() else {
            return Err(BookError::Content(
                "the incremental layout has no prefix".to_string(),
            ));
        };
        layout.push_chapter(renderer);
        Ok(LayoutStep::Appended)
    }
}

fn build_chapter(
    book: &Book,
    index: usize,
    css: &str,
    factor: f32,
    resources: &Arc<dyn NetProvider>,
    xml: bool,
    params: RenderParams,
) -> Result<ChapterRenderer, BookError> {
    let html = book.chapter_html(index, css)?;
    let html = font_scale::scale_html(&html, factor);
    ChapterRenderer::new(
        &html,
        &book.chapters[index].url,
        xml,
        params,
        resources.clone(),
    )
    .map_err(BookError::Content)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(total: f32, heights: Vec<f32>, viewport: f32) -> ReaderLayout {
        // This test helper only needs the geometry fields; chapters are empty.
        ReaderLayout {
            viewport_width: 400.0,
            viewport_height: viewport,
            total_height: total,
            chapter_count: heights.len(),
            chapters: Vec::new(),
            offsets: vec![0.0],
            heights,
        }
    }

    #[test]
    fn position_round_trips_through_scroll_offset() {
        let layout = layout(1000.0, vec![1000.0], 300.0);
        let pos = layout.position_at(350.0);
        assert_eq!(pos.chapter, 0);
        assert!((pos.fraction - 0.5).abs() < 0.001);
        assert!((layout.scroll_for_position(&pos) - 350.0).abs() < 0.01);
        assert!((layout.progress_at(350.0) - 0.5).abs() < 0.001);
        assert!((layout.progress_at(700.0) - 1.0).abs() < 0.001);
    }

    fn mini_book() -> Arc<Book> {
        let path = format!(
            "{}/tests/fixtures/mini.epub",
            env!("CARGO_MANIFEST_DIR")
        );
        Arc::new(Book::load(path, 1).unwrap())
    }

    #[test]
    fn search_returns_hits_across_chapters_in_reading_order() {
        let settings = Settings::default();
        let book = mini_book();
        let layout = ReaderLayout::build(&book, &settings, false, 480.0, 300.0, 1.0).unwrap();
        let hits = layout.search("e");
        // Every hit is inside the laid-out document and ordered top-to-bottom.
        assert!(!hits.is_empty(), "expected matches in the mini EPUB");
        for pair in hits.windows(2) {
            assert!(pair[0].y <= pair[1].y + 0.01, "{hits:?}");
        }
        let chapter_count = layout.chapters.len();
        assert!(hits.iter().all(|hit| hit.chapter < chapter_count));
        assert!(layout.search("").is_empty());
        assert!(layout.search("zzzz-no-such-text").is_empty());
    }

    #[test]
    fn incremental_layout_installs_a_prefix_then_appends_the_tail() {
        let settings = Settings::default();
        let book = mini_book();
        let mut job =
            ReaderLayoutJob::new_prefix(book.clone(), &settings, false, 480.0, 300.0, 1.0, 0);
        let mut incremental = None;
        assert!(matches!(
            job.advance(&mut incremental).unwrap(),
            LayoutStep::Installed
        ));
        let prefix = incremental.as_ref().unwrap();
        assert_eq!(prefix.chapters.len(), 1);
        assert!(!prefix.is_complete());
        assert!(!job.is_complete());

        assert!(matches!(
            job.advance(&mut incremental).unwrap(),
            LayoutStep::Appended
        ));
        assert!(job.is_complete());
        let incremental = incremental.unwrap();
        let full =
            ReaderLayout::build(&book, &settings, false, 480.0, 300.0, 1.0).unwrap();
        assert!(incremental.is_complete());
        assert_eq!(incremental.chapters.len(), full.chapters.len());
        assert!((incremental.total_height - full.total_height).abs() < 0.01);
        assert_eq!(incremental.offsets, full.offsets);
        assert_eq!(incremental.heights, full.heights);
    }

    #[test]
    fn prefix_waits_for_the_target_chapter_and_tail_jobs_resume_a_partial_layout() {
        let settings = Settings::default();
        let book = mini_book();
        let mut job =
            ReaderLayoutJob::new_prefix(book.clone(), &settings, false, 480.0, 300.0, 1.0, 1);
        let mut partial = None;
        assert!(matches!(
            job.advance(&mut partial).unwrap(),
            LayoutStep::Pending
        ));
        assert!(partial.is_none());
        assert!(matches!(
            job.advance(&mut partial).unwrap(),
            LayoutStep::Installed
        ));
        let partial = partial.unwrap();
        assert!(partial.is_complete());

        // A fresh job can resume from a layout left by another job.
        let mut prefix_job =
            ReaderLayoutJob::new_prefix(book.clone(), &settings, false, 480.0, 300.0, 1.0, 0);
        let mut resumed = None;
        prefix_job.advance(&mut resumed).unwrap();
        drop(prefix_job);
        let mut tail =
            ReaderLayoutJob::new_tail(book.clone(), &settings, false, 480.0, 300.0, 1.0, 1);
        assert!(matches!(
            tail.advance(&mut resumed).unwrap(),
            LayoutStep::Appended
        ));
        assert!(tail.is_complete());
        let resumed = resumed.unwrap();
        assert!(resumed.is_complete());
        assert_eq!(resumed.chapters.len(), 2);
    }
}
