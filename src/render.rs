use std::collections::HashMap;
use std::sync::Arc;

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{Document, DocumentConfig, Point as BlitzPoint};
use blitz_html::HtmlDocument;
use blitz_traits::net::NetProvider;
use blitz_traits::shell::{ColorScheme, Viewport};
use blitz_traits::time::Timestamp;
use gpui::RenderImage;
use smallvec::smallvec;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderParams {
    /// Reading column width in CSS pixels.
    pub width: f32,
    /// Reading viewport height in CSS pixels.
    pub height: f32,
    pub scale: f32,
    pub dark: bool,
}

pub struct ChapterRenderer {
    doc: HtmlDocument,
    base_url: String,
    logical_width: f32,
    logical_height: f32,
    physical_width: u32,
    physical_height: u32,
    scale: f32,
    content_height: f32,
    slices: HashMap<u32, Arc<RenderImage>>,
}

impl ChapterRenderer {
    pub fn new(
        html: &str,
        base_url: &str,
        xml: bool,
        params: RenderParams,
        net: Arc<dyn NetProvider>,
    ) -> Result<Self, String> {
        let scale = params.scale.max(0.5);
        let physical_width = ((params.width * scale).round() as u32).max(1);
        let physical_height = ((params.height * scale).round() as u32).max(1);
        let logical_width = physical_width as f32 / scale;
        let logical_height = physical_height as f32 / scale;
        let viewport = Viewport::new(
            physical_width,
            physical_height,
            scale,
            if params.dark {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            },
        );
        let config = DocumentConfig {
            viewport: Some(viewport),
            base_url: Some(base_url.to_string()),
            net_provider: Some(net),
            ..Default::default()
        };
        let mut doc = if xml {
            HtmlDocument::from_xml(html, config)
        } else {
            HtmlDocument::from_html(html, config)
        };
        settle(&mut doc);

        let root = doc.root_element();
        let content_height = root
            .final_layout()
            .size
            .height
            .max(root.scroll_height())
            .max(0.0);

        Ok(Self {
            doc,
            base_url: base_url.to_string(),
            logical_width,
            logical_height,
            physical_width,
            physical_height,
            scale,
            content_height,
            slices: HashMap::new(),
        })
    }

    pub fn logical_width(&self) -> f32 {
        self.logical_width
    }

    pub fn logical_height(&self) -> f32 {
        self.logical_height
    }

    pub fn content_height(&self) -> f32 {
        self.content_height
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content_height - self.logical_height).max(0.0)
    }

    pub fn slice_count(&self) -> u32 {
        ((self.content_height / self.logical_height).ceil() as u32).max(1)
    }

    /// Content position (CSS px) at which slice `index` starts. The last
    /// slice is shifted back so the viewport never scrolls past the content.
    pub fn slice_top(&self, index: u32) -> f32 {
        (index as f32 * self.logical_height).min(self.max_scroll())
    }

    /// Slice indices that cover the viewport at `local_scroll` within this
    /// chapter.
    pub fn visible_slices(&self, local_scroll: f32) -> std::ops::RangeInclusive<u32> {
        let first = (local_scroll.max(0.0) / self.logical_height).floor() as u32;
        let last = ((local_scroll.max(0.0) + self.logical_height) / self.logical_height).ceil()
            as u32;
        let last = last.min(self.slice_count().saturating_sub(1));
        first.min(last)..=last
    }

    pub fn render_slice(&mut self, index: u32) -> Result<Arc<RenderImage>, String> {
        if let Some(image) = self.slices.get(&index) {
            return Ok(image.clone());
        }
        let top = self.slice_top(index);
        self.doc.set_viewport_scroll(BlitzPoint {
            x: 0.0,
            y: top as f64,
        });
        settle(&mut self.doc);

        let (width, height) = (self.physical_width, self.physical_height);
        let scale = self.scale as f64;
        let mut renderer = VelloCpuImageRenderer::new(width, height);
        let mut buffer = Vec::new();
        renderer.render_to_vec(
            |scene| {
                blitz_paint::paint_scene(scene, &mut self.doc, scale, width, height, 0, 0);
            },
            &mut buffer,
        );
        if buffer.len() != (width * height * 4) as usize {
            return Err("renderer returned an unexpected buffer size".to_string());
        }
        // Anyrender returns RGBA8; GPUI's RenderImage buffers are BGRA.
        for pixel in buffer.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let image = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_raw(width, height, buffer)
            .ok_or_else(|| "could not wrap the rendered buffer".to_string())?;
        let image = Arc::new(RenderImage::new(smallvec![image::Frame::new(image)]));
        self.slices.insert(index, image.clone());
        Ok(image)
    }

    pub fn clear_cached_slices(&mut self) {
        self.slices.clear();
    }

    pub fn retain_cached_slices(&mut self, keep: impl Fn(u32) -> bool) {
        self.slices.retain(|index, _| keep(*index));
    }

    /// Scroll offset (CSS px) that brings the element with `fragment` to the
    /// top of the viewport, if the fragment exists.
    pub fn fragment_offset(&self, fragment: &str) -> Option<f32> {
        let decoded = percent_encoding::percent_decode_str(fragment)
            .decode_utf8_lossy()
            .into_owned();
        let node_id = self.doc.get_fragment_target(&decoded)?;
        let node = self.doc.get_node(node_id)?;
        let position = node.absolute_position(0.0, 0.0);
        Some((position.y as f32).max(0.0))
    }


    /// Resolve the href of the link under a point in this document's
    /// coordinates (unscrolled, CSS px). Returns an absolute URL.
    pub fn link_at(&self, x: f32, y: f32) -> Option<String> {
        let hit = self.doc.hit(x, y)?;
        let mut node_id = Some(hit.node_id);
        while let Some(id) = node_id {
            let node = self.doc.get_node(id)?;
            if node
                .element_data()
                .is_some_and(|element| element.name.local == blitz_dom::local_name!("a"))
                && let Some(href) = node.attr(blitz_dom::local_name!("href"))
            {
                let base = url::Url::parse(&self.base_url).ok()?;
                return base.join(href).ok().map(|url| url.to_string());
            }
            node_id = node.parent;
        }
        None
    }

    /// Node ids of every `<input type="checkbox">` in this document, in
    /// document (tree) order.
    fn checkbox_nodes(&self) -> Vec<blitz_dom::NodeId> {
        let mut nodes = Vec::new();
        let mut stack = vec![self.doc.root_node().id];
        while let Some(id) = stack.pop() {
            let Some(node) = self.doc.get_node(id) else {
                continue;
            };
            if let Some(element) = node.element_data()
                && element.name.local == blitz_dom::local_name!("input")
                && element.attrs.iter().any(|attr| {
                    attr.name.local == blitz_dom::local_name!("type")
                        && attr.value.eq_ignore_ascii_case("checkbox")
                })
            {
                nodes.push(id);
            }
            for child in node.children.iter().rev() {
                stack.push(*child);
            }
        }
        nodes
    }

    pub fn checkbox_count(&self) -> usize {
        self.checkbox_nodes().len()
    }

    pub fn checkbox_states(&self) -> Vec<bool> {
        self.checkbox_nodes()
            .into_iter()
            .filter_map(|id| {
                self.doc
                    .get_node(id)?
                    .element_data()?
                    .checkbox_input_checked()
            })
            .collect()
    }

    fn checkbox_node_at(&self, x: f32, y: f32) -> Option<blitz_dom::NodeId> {
        let hit = self.doc.hit(x, y)?;
        let mut node_id = Some(hit.node_id);
        while let Some(id) = node_id {
            let node = self.doc.get_node(id)?;
            if let Some(element) = node.element_data()
                && element.name.local == blitz_dom::local_name!("input")
                && element.attrs.iter().any(|attr| {
                    attr.name.local == blitz_dom::local_name!("type")
                        && attr.value.eq_ignore_ascii_case("checkbox")
                })
            {
                return Some(id);
            }
            node_id = node.parent;
        }
        None
    }

    /// Whether there is an interactive checkbox under a point (unscrolled
    /// document coordinates, CSS px).
    pub fn checkbox_at(&self, x: f32, y: f32) -> bool {
        self.checkbox_node_at(x, y).is_some()
    }

    fn set_checkbox_node_checked(&mut self, id: blitz_dom::NodeId, checked: bool) {
        self.doc
            .snapshot_node_and(id, stylo_dom::ElementState::CHECKED, |node| {
                if let Some(element) = node.element_data_mut() {
                    element.set_checkbox_input_checked(checked);
                    node.mark_ancestors_dirty();
                }
            });
        settle(&mut self.doc);
        self.slices.clear();
    }

    /// Index (in document order) of the checkbox under a point.
    pub fn checkbox_index_at(&self, x: f32, y: f32) -> Option<usize> {
        let id = self.checkbox_node_at(x, y)?;
        self.checkbox_nodes().iter().position(|node| *node == id)
    }

    /// Toggle the checkbox under a point. Returns `(ordinal, new_checked)`,
    /// or `None` when the point is not over a checkbox.
    pub fn toggle_checkbox_at(&mut self, x: f32, y: f32) -> Option<(usize, bool)> {
        let id = self.checkbox_node_at(x, y)?;
        let nodes = self.checkbox_nodes();
        let ordinal = nodes.iter().position(|node| *node == id)?;
        let current = self
            .doc
            .get_node(id)?
            .element_data()?
            .checkbox_input_checked()
            .unwrap_or(false);
        let checked = !current;
        self.set_checkbox_node_checked(id, checked);
        Some((ordinal, checked))
    }

    /// Force the checkbox at document-order `ordinal` to `checked` in the
    /// DOM without re-parsing. Returns `None` when the ordinal does not exist.
    pub fn set_checkbox_state_at(&mut self, ordinal: usize, checked: bool) -> Option<bool> {
        let id = *self.checkbox_nodes().get(ordinal)?;
        self.set_checkbox_node_checked(id, checked);
        Some(checked)
    }

    /// Find every case-insensitive occurrence of `query` in this chapter's
    /// rendered text, in document order. Each match carries the document
    /// coordinates (CSS px, chapter content space) of the rect(s) covering it
    /// so the reader can scroll to and highlight it.
    pub fn search_text(&self, query: &str) -> Vec<SearchMatch> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let needle = query.to_lowercase();
        let mut out = Vec::new();
        let mut stack = vec![self.doc.root_node().id];
        while let Some(id) = stack.pop() {
            let Some(node) = self.doc.get_node(id) else {
                continue;
            };
            for child in node.children.iter().rev() {
                stack.push(*child);
            }
            let Some(element) = node.element_data() else {
                continue;
            };
            let Some(inline) = element.inline_layout_data.as_ref() else {
                continue;
            };
            let text = inline.text.as_str();
            let haystack = text.to_lowercase();
            if haystack.len() != text.len() {
                // Lowercasing changed the byte length (rare Unicode cases);
                // fall back to a case-sensitive scan so byte offsets stay
                // valid for Parley.
                let mut search_from = 0;
                while let Some(found) = text[search_from..].find(query) {
                    let start = search_from + found;
                    let end = start + query.len();
                    self.push_match(&mut out, id, start, end);
                    search_from = end.max(start + 1);
                }
                continue;
            }
            let mut search_from = 0;
            while let Some(found) = haystack[search_from..].find(&needle) {
                let start = search_from + found;
                let end = start + needle.len();
                // Skip matches that include an inline-box placeholder; it
                // stands in for a non-text box and has no glyph geometry.
                if text.is_char_boundary(start)
                    && text.is_char_boundary(end)
                    && !text[start..end].contains('\u{FFFC}')
                {
                    self.push_match(&mut out, id, start, end);
                }
                search_from = end.max(start + 1);
            }
        }
        out
    }

    fn push_match(
        &self,
        out: &mut Vec<SearchMatch>,
        node_id: blitz_dom::NodeId,
        start: usize,
        end: usize,
    ) {
        let Some(node) = self.doc.get_node(node_id) else {
            return;
        };
        let Some(element) = node.element_data() else {
            return;
        };
        let Some(inline) = element.inline_layout_data.as_ref() else {
            return;
        };
        let layout = &inline.layout;
        let scale = layout.scale().max(1e-6) as f64;
        let cursor_start =
            parley::Cursor::from_byte_index(layout, start, parley::Affinity::Downstream);
        let cursor_end =
            parley::Cursor::from_byte_index(layout, end, parley::Affinity::Downstream);
        let selection = parley::Selection::new(cursor_start, cursor_end);
        let mut line_rects: Vec<(f64, f64, f64, f64)> = Vec::new();
        selection.geometry_with(layout, |rect, _line_idx| {
            line_rects.push((
                rect.x0 / scale,
                rect.y0 / scale,
                rect.x1 / scale,
                rect.y1 / scale,
            ));
        });
        if line_rects.is_empty() {
            return;
        }
        // Document-space origin of the inline root's content box, matching
        // the geometry blitz-paint uses for text selection highlights.
        let absolute = node.absolute_position(0.0, 0.0);
        let layout_box = node.final_layout();
        let origin_x = absolute.x + layout_box.padding.left + layout_box.border.left;
        let origin_y = absolute.y + layout_box.padding.top + layout_box.border.top;
        let origin_x = origin_x as f64;
        let origin_y = (origin_y + inline.block_offset) as f64;
        for (x0, y0, x1, y1) in line_rects {
            out.push(SearchMatch {
                x: (origin_x + x0) as f32,
                y: (origin_y + y0) as f32,
                width: (x1 - x0) as f32,
                height: (y1 - y0) as f32,
            });
        }
    }
}

/// One line fragment of a text match, in the chapter's content coordinates
/// (CSS px, unscrolled, relative to the chapter's top-left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SearchMatch {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

fn settle(doc: &mut HtmlDocument) {
    doc.resolve_and_settle(Timestamp::ZERO, None);
    for _ in 0..4 {
        if !doc.has_pending_critical_resources() {
            break;
        }
        doc.resolve_and_settle(Timestamp::ZERO, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_traits::net::{NetHandler, Request};

    struct NoNet;

    impl NetProvider for NoNet {
        fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
            handler.error(request.url.to_string(), "blocked in test".to_string());
        }
    }

    fn renderer(html: &str) -> ChapterRenderer {
        ChapterRenderer::new(
            html,
            "https://ebla.local/1/document.html",
            false,
            RenderParams {
                width: 400.0,
                height: 300.0,
                scale: 1.0,
                dark: false,
            },
            Arc::new(NoNet),
        )
        .unwrap()
    }

    #[test]
    fn tall_documents_report_multiple_slices() {
        let html = "<html><body style=\"margin:0\"><div style=\"height:1000px;background:red\">x</div></body></html>";
        let mut renderer = renderer(html);
        assert!(renderer.content_height() >= 1000.0, "{}", renderer.content_height());
        assert!(renderer.slice_count() >= 4);
        let image = renderer.render_slice(0).unwrap();
        let (w, h) = (image.size(0).width.0, image.size(0).height.0);
        assert_eq!((w, h), (400, 300));
    }

    #[test]
    fn search_finds_matches_with_document_geometry() {
        let html = "<html><body style='margin:0'><p style='margin:0'>Hello world, hello again.</p><p style='margin:0'><div style='height:400px'></div></p><p style='margin:0'>Second hello</p></body></html>";
        let renderer = renderer(html);
        let matches = renderer.search_text("hello");
        assert_eq!(matches.len(), 3, "matches: {matches:?}");
        // Every match has a sensible rect.
        for m in &matches {
            assert!(m.width > 1.0 && m.height > 1.0, "{m:?}");
            assert!(m.x >= 0.0 && m.y >= 0.0, "{m:?}");
        }
        // The third match is on a different line far below the first two.
        assert!(matches[2].y > matches[0].y + 300.0, "{matches:?}");
        // Case-insensitive by default.
        assert_eq!(renderer.search_text("HELLO").len(), 3);
        // Empty or whitespace queries match nothing.
        assert!(renderer.search_text("   ").is_empty());
        assert!(renderer.search_text("absent").is_empty());
    }

    #[test]
    fn search_skips_inline_box_placeholders() {
        let html = "<html><body style='margin:0'><p style='margin:0'>a<img style='width:8px;height:8px'>b</p></body></html>";
        let renderer = renderer(html);
        assert!(renderer.search_text("ab").is_empty());
    }

    #[test]
    fn last_slice_stops_at_the_end_of_the_content() {
        let html = "<html><body style=\"margin:0\"><div style=\"height:1000px\">x</div></body></html>";
        let renderer = renderer(html);
        assert_eq!(
            renderer.slice_top(renderer.slice_count() - 1),
            renderer.max_scroll()
        );
    }

    #[test]
    fn fragment_offsets_are_relative_to_the_document() {
        let html = "<html><body><h1 id='a'>A</h1><div style='height:200px'></div><h2 id='sub'>Sub</h2></body></html>";
        let renderer = renderer(html);
        let offset = renderer.fragment_offset("sub").expect("fragment target");
        assert!(offset > 100.0, "offset was {offset}");
    }

    #[test]
    fn fragment_offsets_work_for_xml_documents() {
        let html = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head>
<body><h1 id="one">One</h1><p>Hello</p><h2 id="sub">One A</h2></body></html>"#;
        let renderer = ChapterRenderer::new(
            html,
            "https://ebla.local/1/OEBPS/chapter1.xhtml",
            true,
            RenderParams {
                width: 400.0,
                height: 300.0,
                scale: 1.0,
                dark: false,
            },
            Arc::new(NoNet),
        )
        .unwrap();
        let offset = renderer.fragment_offset("sub").expect("fragment target");
        assert!(offset > 20.0, "offset was {offset}");
    }

    #[test]
    fn link_hit_testing_resolves_relative_targets() {
        let html = "<html><body style='margin:0'><p style='margin:0'><a href='chapter2.xhtml#two' style='display:block;width:120px;height:40px'>Next</a></p></body></html>";
        let renderer = renderer(html);
        let link = renderer.link_at(5.0, 5.0).expect("link under the pointer");
        assert_eq!(link, "https://ebla.local/1/chapter2.xhtml#two");
    }

    #[test]
    fn checkbox_states_and_hit_testing() {
        let html = "<html><body style='margin:0'><p style='margin:0'><input type='checkbox' style='display:block;width:20px;height:20px'> task</p></body></html>";
        let mut renderer = renderer(html);
        assert_eq!(renderer.checkbox_count(), 1);
        assert_eq!(renderer.checkbox_states(), vec![false]);
        assert_eq!(renderer.checkbox_index_at(4.0, 4.0), Some(0));
        assert!(renderer.checkbox_at(4.0, 4.0));
        assert_eq!(renderer.toggle_checkbox_at(4.0, 4.0), Some((0, true)));
        assert_eq!(renderer.checkbox_states(), vec![true]);
        assert_eq!(renderer.set_checkbox_state_at(0, false), Some(false));
        assert_eq!(renderer.checkbox_states(), vec![false]);
        assert_eq!(renderer.toggle_checkbox_at(200.0, 250.0), None);
    }

    #[test]
    fn checkboxes_are_indexed_in_document_order() {
        let html = "<html><body style='margin:0'><p style='margin:0'><input type='checkbox' style='display:block;width:20px;height:20px'> one</p><p style='margin:0'><input type='checkbox' style='display:block;width:20px;height:20px'> two</p></body></html>";
        let mut renderer = renderer(html);
        assert_eq!(renderer.checkbox_count(), 2);
        assert_eq!(renderer.checkbox_states(), vec![false, false]);
        assert_eq!(renderer.toggle_checkbox_at(4.0, 4.0), Some((0, true)));
        assert_eq!(renderer.checkbox_states(), vec![true, false]);
        assert_eq!(renderer.set_checkbox_state_at(1, true), Some(true));
        assert_eq!(renderer.checkbox_states(), vec![true, true]);
    }

    /// Diagnostic for the paint-bridge decision in `docs/paint-bridge-spike.md`.
    /// Run with `./scripts/cargo.sh test --lib render::tests::paint_scene_inventory_probe -- --ignored --nocapture`.
    #[test]
    #[ignore = "paint-bridge diagnostic, not a regression test"]
    fn paint_scene_inventory_probe() {
        use anyrender::recording::{RenderCommand, Scene};
        use crate::book::Book;
        use crate::reader_css::reader_css;
        use crate::state::Settings;

        fn inventory(label: &str, renderer: &mut ChapterRenderer) {
            let mut scene = Scene::new();
            blitz_paint::paint_scene(
                &mut scene,
                &mut renderer.doc,
                renderer.scale as f64,
                renderer.physical_width,
                renderer.physical_height,
                0,
                0,
            );
            let mut fills = 0;
            let mut strokes = 0;
            let mut glyph_runs = 0;
            let mut glyphs = 0;
            let mut layers = 0;
            let mut clip_layers = 0;
            let mut mask_layers = 0;
            let mut shadows = 0;
            let mut gradients = 0;
            let mut images = 0;
            let mut patterns = 0;
            let mut filtered_layers = 0;
            let mut blended_layers = 0;
            for command in &scene.commands {
                match command {
                    RenderCommand::Fill(command) => {
                        fills += 1;
                        match &command.brush {
                            anyrender::Paint::Gradient(_) => gradients += 1,
                            anyrender::Paint::Image(_) | anyrender::Paint::Resource(_) => {
                                images += 1;
                            }
                            anyrender::Paint::Pattern(_) => patterns += 1,
                            _ => {}
                        }
                    }
                    RenderCommand::Stroke(_) => strokes += 1,
                    RenderCommand::GlyphRun(command) => {
                        glyph_runs += 1;
                        glyphs += command.glyphs.len();
                    }
                    RenderCommand::PushLayer(command) => {
                        layers += 1;
                        if command.filter.is_some() || command.backdrop_filter.is_some() {
                            filtered_layers += 1;
                        }
                        if command.blend != Default::default() {
                            blended_layers += 1;
                        }
                    }
                    RenderCommand::PushClipLayer(_) => clip_layers += 1,
                    RenderCommand::PushMaskLayer(_) => mask_layers += 1,
                    RenderCommand::PopLayer => {}
                    RenderCommand::BoxShadow(_) => shadows += 1,
                }
            }
            eprintln!(
                "{label}: fills={fills} strokes={strokes} glyph_runs={glyph_runs} glyphs={glyphs} layers={layers} clip_layers={clip_layers} mask_layers={mask_layers} shadows={shadows} gradients={gradients} images={images} patterns={patterns} filtered_layers={filtered_layers} blended_layers={blended_layers} total={}",
                scene.commands.len()
            );
        }

        let path = format!(
            "{}/tests/fixtures/sample.md",
            env!("CARGO_MANIFEST_DIR")
        );
        let book = Book::load(path, 7).unwrap();
        let css = reader_css(&Settings::default(), false);
        let html = book.chapter_html(0, &css).unwrap();
        let mut sample_renderer = ChapterRenderer::new(
            &html,
            &book.chapters[0].url,
            false,
            RenderParams {
                width: 480.0,
                height: 320.0,
                scale: 1.0,
                dark: false,
            },
            book.resources.clone(),
        )
        .unwrap();
        inventory("sample.md chapter", &mut sample_renderer);

        let epub_path = format!(
            "{}/tests/fixtures/mini.epub",
            env!("CARGO_MANIFEST_DIR")
        );
        let epub = Book::load(epub_path, 8).unwrap();
        let epub_html = epub.chapter_html(0, &css).unwrap();
        let mut epub_renderer = ChapterRenderer::new(
            &epub_html,
            &epub.chapters[0].url,
            true,
            RenderParams {
                width: 480.0,
                height: 320.0,
                scale: 1.0,
                dark: false,
            },
            epub.resources.clone(),
        )
        .unwrap();
        inventory("mini.epub chapter", &mut epub_renderer);

        let html = "<html><head><style>\
            body { margin: 0; font-family: sans-serif; }\
            .gradient { width: 200px; height: 60px; background: linear-gradient(90deg, #f00 0%, #00f 100%); }\
            .radius { width: 200px; height: 60px; border-radius: 12px; background: #eee; box-shadow: 0 2px 4px rgba(0,0,0,.5); }\
            .clip { width: 60px; height: 60px; background: #0f0; clip-path: circle(30px at 30px 30px); }\
            .filtered { width: 60px; height: 60px; background: #00f; filter: blur(2px); }\
            .masked { width: 60px; height: 60px; background: #f0f; mask-image: linear-gradient(90deg, #000, transparent); }\
            p { text-decoration: underline; }\
        </style></head><body>\
            <div class=\"gradient\">Gradient</div>\
            <div class=\"radius\">Shadow and radius</div>\
            <div class=\"clip\">Clip</div>\
            <div class=\"filtered\">Filter</div>\
            <div class=\"masked\">Mask</div>\
            <p>Links and underlined text that wraps.</p>\
        </body></html>";
        let mut rich = renderer(html);
        inventory("css-rich html", &mut rich);

        let common = "<html><head><style>\
            body { margin: 0; font-family: sans-serif; }\
            .gradient { width: 200px; height: 60px; background: linear-gradient(90deg, #f00 0%, #00f 100%); }\
            .radius { width: 200px; height: 60px; border-radius: 12px; background: #eee; box-shadow: 0 2px 4px rgba(0,0,0,.5); }\
            .clipped { width: 60px; height: 60px; overflow: hidden; border-radius: 8px; background: #f0f; }\
            p { text-decoration: underline; }\
        </style></head><body>\
            <div class=\"gradient\">Gradient</div>\
            <div class=\"radius\">Shadow and radius</div>\
            <div class=\"clipped\">Clipped</div>\
            <p>Links and underlined text that wraps.</p>\
        </body></html>";
        let mut common = renderer(common);
        inventory("css-common html", &mut common);
    }
}
