use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, BoxShadow, ClickEvent, ContentMask, Context, Corners, CursorStyle,
    ElementId, ExternalPaths, FocusHandle, Focusable, FontWeight, ImageSource, InteractiveElement,
    IntoElement, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, QuitMode, Render, RenderImage, ScrollEvent, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TaskExt, Window, WindowAppearance,
    WindowBounds, WindowOptions, actions, canvas, div, img, point, px, rgba, size,
};
use gpui_platform::application;
use url::Url;

use crate::book::{Book, BOOK_HOST};
use crate::reader::{LayoutStep, PaintedSlice, ReaderLayout, ReaderLayoutJob};
use crate::reader_css::reader_css;
use crate::state::{
    AppState, ReadingPosition, SavedTab, Settings, ThemeMode, WindowGeometry, load_settings,
    new_instance_id, save_session, save_settings_merged, save_state_merged, SIDEBAR_WIDTH_DEFAULT,
    SIDEBAR_WIDTH_MAX, SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_STEP,
};
use crate::theme::Palette;

actions!(
    ebla,
    [
        OpenBook,
        CloseTab,
        NextTab,
        PrevTab,
        ToggleSettings,
        CloseSettings,
        ScrollPageDown,
        ScrollPageUp,
        ScrollTop,
        ScrollBottom,
        MoveTabLeft,
        MoveTabRight,
        ToggleSidebar,
        FocusNext,
        FocusPrev,
        ActivateFocused,
        SpacePressed,
        NavigateUp,
        NavigateDown,
        NavigateLeft,
        NavigateRight,
        OpenSearch,
        CloseSearch,
        SearchNext,
        SearchPrev,
        SearchBackspace,
        GoBack,
        GoForward,
    ]
);

const TAB_HEIGHT: f32 = 40.0;
const READING_PADDING: f32 = 32.0;
const SETTINGS_WIDTH: f32 = 320.0;
const SIDEBAR_READING_MIN_WIDTH: f32 = 360.0;
const FOCUS_RING_WIDTH: f32 = 2.0;

struct OpenTab {
    book: Arc<Book>,
    path_key: String,
    layout: Option<ReaderLayout>,
    layout_key: Option<LayoutKey>,
    position: ReadingPosition,
    render_error: Option<String>,
    /// Checked state of every rendered task-list checkbox, in document order
    /// (single chapter for Markdown), as last rendered.
    checkbox_states: Vec<bool>,
    /// Pending checked-state overrides that have not yet been written to the
    /// source file, keyed by checkbox ordinal. Reapplied after re-renders so
    /// a failed write never silently reverts the view.
    pending_checkboxes: std::collections::BTreeMap<usize, bool>,
}

#[derive(Clone, PartialEq)]
struct LayoutKey {
    width_bits: u32,
    height_bits: u32,
    scale_bits: u32,
    dark: bool,
    css: String,
}

struct ActiveLayoutJob {
    tab_id: u64,
    key: LayoutKey,
    generation: u64,
    job: ReaderLayoutJob,
}

#[derive(Clone)]
struct PendingScroll {
    tab_id: u64,
    chapter: usize,
    anchor: Option<String>,
}

/// A search-hit rectangle painted over the reader, in chapter/document
/// coordinates (CSS px, unscrolled).
#[derive(Clone, Copy)]
struct SearchHighlight {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    current: bool,
}

#[derive(Clone, Copy)]
struct SidebarDrag {
    start_x: f32,
    start_width: f32,
    preview_width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusTarget {
    OpenBook,
    Appearance,
    ShowContents,
    HideSidebar,
    ResizeHandle,
    Toc,
    Tab(usize),
    TabClose(usize),
    Theme(ThemeMode),
    FontPicker,
    FontList,
    FontSizeDown,
    FontSizeUp,
    LineHeightDown,
    LineHeightUp,
    ColumnWidthDown,
    ColumnWidthUp,
    SidebarWidthDown,
    SidebarWidthUp,
    ResetSidebar,
    ResetAppearance,
    CloseSettings,
    WelcomeOpen,
    Recent(usize),
    DismissError,
}

impl FocusTarget {
    fn is_settings_control(self) -> bool {
        matches!(
            self,
            FocusTarget::Theme(_)
                | FocusTarget::FontPicker
                | FocusTarget::FontList
                | FocusTarget::FontSizeDown
                | FocusTarget::FontSizeUp
                | FocusTarget::LineHeightDown
                | FocusTarget::LineHeightUp
                | FocusTarget::ColumnWidthDown
                | FocusTarget::ColumnWidthUp
                | FocusTarget::SidebarWidthDown
                | FocusTarget::SidebarWidthUp
                | FocusTarget::ResetSidebar
                | FocusTarget::ResetAppearance
                | FocusTarget::CloseSettings
        )
    }
}

struct TabDrag {
    from: usize,
    title: String,
}

struct TabDragPreview {
    title: String,
    palette: Palette,
    cursor_offset: gpui::Point<Pixels>,
}

impl Render for TabDragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .pl(self.cursor_offset.x - px(70.0))
            .pt(self.cursor_offset.y - px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(140.0))
                    .h(px(32.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(self.palette.outline)
                    .bg(self.palette.surface_container)
                    .text_color(self.palette.on_surface)
                    .text_size(px(13.0))
                    .child(shorten(&self.title, 22)),
            )
    }
}

pub struct EblaApp {
    settings: Settings,
    settings_baseline: Settings,
    instance_id: String,
    state: AppState,
    tabs: Vec<OpenTab>,
    active: Option<usize>,
    next_id: u64,
    scroll_y: f32,
    fonts: Vec<String>,
    ui_font: SharedString,
    settings_open: bool,
    font_list_open: bool,
    error: Option<String>,
    column_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    last_persist: Instant,
    focus_handle: FocusHandle,
    persist: bool,
    window_subscriptions: Vec<Subscription>,
    brand_image: Option<Arc<RenderImage>>,
    sidebar_drag: Option<SidebarDrag>,
    focus_target: Option<FocusTarget>,
    toc_focus: usize,
    font_focus: usize,
    toc_scroll: ScrollHandle,
    font_scroll: ScrollHandle,
    settings_scroll: ScrollHandle,
    layout_job: Option<ActiveLayoutJob>,
    layout_generation: u64,
    layout_task_generation: Option<u64>,
    pending_scroll: Option<PendingScroll>,
    search_open: bool,
    search_query: String,
    search_matches: Vec<crate::reader::SearchHit>,
    search_index: usize,
    /// Layout identity the current `search_matches` were computed against, so
    /// results are refreshed when the layout or active tab changes.
    search_layout_key: Option<(u64, Option<LayoutKey>, usize)>,
    /// Back/forward navigation trail (visit order), persisted in the `~/.ebla`
    /// dot file together with the last opened document.
    nav_history: Vec<NavEntry>,
    /// Index into `nav_history` of the entry representing the current
    /// location, if the current location is on the trail.
    nav_index: Option<usize>,
    /// Where the dot file lives (`~/.ebla`); `None` disables persistence.
    history_file_path: Option<PathBuf>,
    /// Last TOC entry the sidebar auto-scrolled to, to avoid redundant
    /// follow-scrolls while the reader stays inside one entry.
    toc_followed: Option<usize>,
    /// True between `begin_navigation` and `finish_navigation` so position
    /// syncs do not overwrite the slot being left.
    nav_in_flight: bool,
    /// The most recently opened document (kept even after its tab is closed)
    /// so the dot file can remember it and reopen it on the next launch.
    last_document: Option<NavEntry>,
}

/// One stop on the back/forward trail: a document and the reading position
/// inside it.
#[derive(Clone, Debug, PartialEq)]
struct NavEntry {
    path: String,
    position: ReadingPosition,
}

impl EblaApp {
    fn new(cli_paths: Vec<PathBuf>, state: AppState, cx: &mut Context<Self>) -> Self {
        let settings = load_settings();
        let settings_baseline = settings.clone();
        let mut fonts = cx.text_system().all_font_names();
        fonts.sort_unstable();
        fonts.dedup();
        let ui_font = pick_ui_font(&fonts);
        let mut app = Self {
            settings,
            settings_baseline,
            instance_id: new_instance_id(),
            state,
            tabs: Vec::new(),
            active: None,
            next_id: 1,
            scroll_y: 0.0,
            fonts,
            ui_font,
            settings_open: false,
            font_list_open: false,
            error: None,
            column_bounds: Rc::new(RefCell::new(None)),
            last_persist: Instant::now() - Duration::from_secs(10),
            focus_handle: cx.focus_handle(),
            persist: true,
            window_subscriptions: Vec::new(),
            brand_image: crate::icon::brand_mark(),
            sidebar_drag: None,
            focus_target: None,
            toc_focus: 0,
            font_focus: 0,
            toc_scroll: ScrollHandle::new(),
            font_scroll: ScrollHandle::new(),
            settings_scroll: ScrollHandle::new(),
            layout_job: None,
            layout_generation: 0,
            layout_task_generation: None,
            pending_scroll: None,
            search_open: false,
            search_query: String::new(),
            search_matches: Vec::new(),
            search_index: 0,
            search_layout_key: None,
            nav_history: Vec::new(),
            nav_index: None,
            history_file_path: crate::state::dotfile_path(),
            toc_followed: None,
            nav_in_flight: false,
            last_document: None,
        };

        let saved_tabs = std::mem::take(&mut app.state.tabs);
        let saved_active = app.state.active_tab;
        let mut restored_active = None;
        for (saved_index, saved) in saved_tabs.into_iter().enumerate() {
            let path = PathBuf::from(&saved.path);
            let path = path.canonicalize().unwrap_or(path);
            let path_key = path.to_string_lossy().into_owned();
            let id = app.next_id;
            let Ok(book) = Book::load(&path, id) else {
                continue;
            };
            app.next_id += 1;
            let position = app
                .state
                .positions
                .get(&path_key)
                .copied()
                .or(saved.position)
                .unwrap_or_default();
            app.state.positions.insert(path_key.clone(), position);
            app.tabs.push(OpenTab {
                book: Arc::new(book),
                path_key,
                layout: None,
                layout_key: None,
                position,
                render_error: None,
                checkbox_states: Vec::new(),
                pending_checkboxes: std::collections::BTreeMap::new(),
            });
            if saved_active == Some(saved_index) {
                restored_active = Some(app.tabs.len() - 1);
            }
        }
        app.active = restored_active.or_else(|| (!app.tabs.is_empty()).then_some(0));
        if let Some(index) = app.active {
            app.scroll_y = Self::scroll_y_for_position(
                app.tabs[index].layout.as_ref(),
                &app.tabs[index].position,
            );
        }

        // Load the dot file (`~/.ebla`): the back/forward trail and the last
        // opened document.
        let history = app
            .history_file_path
            .as_deref()
            .map(crate::state::load_history_file_at)
            .unwrap_or_default();
        app.load_history_dotfile(&history, cx);

        for path in cli_paths {
            app.open_path(path, true, cx);
        }
        app
    }

    /// Restore the navigation trail from the dot file and, when no document
    /// was restored from the session state, reopen the last opened document
    /// recorded there at its saved reading position.
    fn load_history_dotfile(&mut self, history: &crate::state::HistoryFile, cx: &mut Context<Self>) {
        self.last_document = history
            .last
            .as_ref()
            .filter(|last| !last.path.is_empty())
            .map(|last| NavEntry {
                path: last.path.clone(),
                position: last.position.unwrap_or_default(),
            });
        self.nav_history = history
            .entries
            .iter()
            .filter(|entry| !entry.path.is_empty())
            .map(|entry| NavEntry {
                path: entry.path.clone(),
                position: entry.position.unwrap_or_default(),
            })
            .collect();
        self.nav_index = history
            .index
            .map(|index| index.min(self.nav_history.len().saturating_sub(1)));
        if self.nav_history.is_empty() {
            self.nav_index = None;
        }

        // Remember the last opened document: when nothing was restored from
        // the session state and no CLI paths were given, reopen the last
        // document recorded in the dot file.
        if self.tabs.is_empty()
            && let Some(last) = history.last.as_ref()
            && !last.path.is_empty()
        {
            let path = PathBuf::from(&last.path);
            if path.is_file() {
                let saved_position = last
                    .position
                    .or_else(|| self.state.positions.get(&last.path).copied());
                self.open_path(path, true, cx);
                if let Some(index) = self.active
                    && self
                        .tabs
                        .get(index)
                        .is_some_and(|tab| tab.path_key == last.path)
                    && let Some(position) = saved_position
                {
                    self.state.positions.insert(last.path.clone(), position);
                    if let Some(tab) = self.tabs.get_mut(index) {
                        tab.position = position;
                    }
                    self.scroll_y =
                        Self::scroll_y_for_position(self.tabs[index].layout.as_ref(), &position);
                }
            }
        }
        // Seed the trail with the restored active document if the dot file
        // did not carry one (first launch / pre-history state).
        if self.nav_history.is_empty()
            && let Some(location) = self.current_location()
        {
            self.nav_history.push(location);
            self.nav_index = Some(0);
        }
        // When the restored active document is on the trail, make its entry
        // the current one so Back/Forward start from the right place.
        if let Some(location) = self.current_location() {
            let on_trail = self
                .nav_index
                .and_then(|index| self.nav_history.get(index))
                .is_some_and(|entry| entry.path == location.path);
            if !on_trail
                && let Some(index) = self
                    .nav_history
                    .iter()
                    .position(|entry| entry.path == location.path)
            {
                self.nav_index = Some(index);
            }
        }
    }

    fn open_book_dialog(&mut self, cx: &mut Context<Self>) {
        let picked = rfd::FileDialog::new()
            .set_title("Open book")
            .add_filter("Books", &["md", "markdown", "epub"])
            .pick_file();
        if let Some(path) = picked {
            self.open_path(path, true, cx);
        }
    }

    fn open_path(&mut self, path: PathBuf, activate: bool, cx: &mut Context<Self>) {
        let path = path.canonicalize().unwrap_or(path);
        let path_key = path.to_string_lossy().into_owned();
        if let Some(index) = self.tabs.iter().position(|tab| tab.book.path == path) {
            if activate {
                self.activate_tab(index, cx);
            }
            return;
        }
        if activate {
            self.begin_navigation();
        }
        self.sync_active_position();
        let id = self.next_id;
        match Book::load(&path, id) {
            Ok(book) => {
                self.next_id += 1;
                let position = self
                    .state
                    .positions
                    .get(&path_key)
                    .copied()
                    .unwrap_or_default();
                self.state.positions.insert(path_key.clone(), position);
                self.state.note_recent(&path_key);
                let index = self.tabs.len();
                self.tabs.push(OpenTab {
                    book: Arc::new(book),
                    path_key,
                    layout: None,
                    layout_key: None,
                    position,
                    render_error: None,
                    checkbox_states: Vec::new(),
                    pending_checkboxes: std::collections::BTreeMap::new(),
                });
                if activate {
                    if self.active != Some(index) {
                        self.pending_scroll = None;
                    }
                    self.active = Some(index);
                    self.scroll_y = 0.0;
                    self.finish_navigation();
                    self.last_document = self.current_location();
                }
                self.error = None;
                self.save_state_now();
                cx.notify();
            }
            Err(err) => {
                self.error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    // ---- Back/forward navigation trail and dot file -----------------------

    fn current_location(&self) -> Option<NavEntry> {
        let index = self.active?;
        let tab = self.tabs.get(index)?;
        Some(NavEntry {
            path: tab.path_key.clone(),
            position: tab.position,
        })
    }

    /// Snapshot the current location into the history before navigating away
    /// from it, dropping any forward entries and updating the current slot's
    /// position so Back returns to the exact spot the reader left.
    fn begin_navigation(&mut self) {
        self.nav_in_flight = true;
        self.sync_active_position();
        let Some(location) = self.current_location() else {
            return;
        };
        if let Some(index) = self.nav_index
            && let Some(entry) = self.nav_history.get_mut(index)
            && entry.path == location.path
        {
            entry.position = location.position;
            return;
        }
        let keep = self.nav_index.map(|index| index + 1).unwrap_or(0);
        self.nav_history.truncate(keep);
        if self.nav_history.last().is_some_and(|entry| entry.path == location.path) {
            if let Some(entry) = self.nav_history.last_mut() {
                entry.position = location.position;
            }
            self.nav_index = Some(self.nav_history.len() - 1);
        } else {
            self.nav_history.push(location);
            self.nav_index = Some(self.nav_history.len() - 1);
        }
    }

    /// Record the location just landed on as a new history entry (unless it
    /// is the same as the current slot).
    fn finish_navigation(&mut self) {
        self.sync_active_position();
        self.nav_in_flight = false;
        let Some(location) = self.current_location() else {
            return;
        };
        if let Some(index) = self.nav_index
            && self.nav_history.get(index) == Some(&location)
        {
            self.persist_history_file();
            return;
        }
        let keep = self.nav_index.map(|index| index + 1).unwrap_or(0);
        self.nav_history.truncate(keep);
        // In-document jumps (e.g. TOC entries of the same file) are distinct
        // trail stops, so the entry is pushed even when the path matches.
        self.nav_history.push(location);
        self.nav_index = Some(self.nav_history.len() - 1);
        self.persist_history_file();
    }

    /// Keep the current history slot in sync with the reading position so the
    /// dot file always remembers where the reader actually is. Skipped while
    /// a navigation is in flight, when the reader temporarily stands on the
    /// way out of the slot being left.
    fn sync_history_position(&mut self) {
        if self.nav_in_flight {
            return;
        }
        let Some(location) = self.current_location() else {
            return;
        };
        if let Some(index) = self.nav_index
            && let Some(entry) = self.nav_history.get_mut(index)
            && entry.path == location.path
        {
            entry.position = location.position;
        }
    }

    fn history_file_contents(&self) -> crate::state::HistoryFile {
        let last = self
            .current_location()
            .or_else(|| self.last_document.clone())
            .map(|location| SavedTab {
                path: location.path,
                position: Some(location.position),
            });
        crate::state::HistoryFile {
            last,
            entries: self
                .nav_history
                .iter()
                .map(|entry| SavedTab {
                    path: entry.path.clone(),
                    position: Some(entry.position),
                })
                .collect(),
            index: self.nav_index,
        }
    }

    fn persist_history_file(&mut self) {
        let Some(path) = self.history_file_path.as_ref() else {
            return;
        };
        let mut contents = self.history_file_contents();
        contents.sanitize();
        let _ = crate::state::save_history_file_at(path, &contents);
    }

    fn can_go_back(&self) -> bool {
        self.nav_index.is_some_and(|index| index > 0)
    }

    fn can_go_forward(&self) -> bool {
        self.nav_index
            .is_some_and(|index| index + 1 < self.nav_history.len())
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.nav_index else {
            return;
        };
        if index == 0 {
            return;
        }
        self.navigate_to_history(index - 1, cx);
    }

    fn go_forward(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.nav_index else {
            return;
        };
        if index + 1 >= self.nav_history.len() {
            return;
        }
        self.navigate_to_history(index + 1, cx);
    }

    /// Move to the history entry at `index`, reopening its document if the
    /// tab was closed and restoring the saved reading position.
    fn navigate_to_history(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.nav_history.get(index).cloned() else {
            return;
        };
        self.sync_active_position();
        self.sync_history_position();
        let path = PathBuf::from(&entry.path);
        let existing = self.tabs.iter().position(|tab| tab.path_key == entry.path);
        if let Some(tab_index) = existing {
            if let Some(tab) = self.tabs.get_mut(tab_index) {
                tab.position = entry.position;
            }
            self.state.positions.insert(entry.path.clone(), entry.position);
            self.pending_scroll = None;
            self.active = Some(tab_index);
            // If the layout is not built yet the position is applied once it
            // installs (step_layout_job scrolls to `tab.position`).
            self.scroll_y = Self::scroll_y_for_position(
                self.tabs.get(tab_index).and_then(|tab| tab.layout.as_ref()),
                &entry.position,
            );
            self.nav_index = Some(index);
            self.last_document = self.current_location();
            self.error = None;
            self.persist_history_file();
            self.save_state_now();
            cx.notify();
            return;
        }
        // The tab was closed: reopen it, then land on the saved position.
        let id = self.next_id;
        match Book::load(&path, id) {
            Ok(book) => {
                self.next_id += 1;
                let path_key = path.to_string_lossy().into_owned();
                self.state.positions.insert(path_key.clone(), entry.position);
                self.state.note_recent(&path_key);
                let tab_index = self.tabs.len();
                self.tabs.push(OpenTab {
                    book: Arc::new(book),
                    path_key,
                    layout: None,
                    layout_key: None,
                    position: entry.position,
                    render_error: None,
                    checkbox_states: Vec::new(),
                    pending_checkboxes: std::collections::BTreeMap::new(),
                });
                self.pending_scroll = None;
                self.active = Some(tab_index);
                self.scroll_y = 0.0;
                self.nav_index = Some(index);
                self.last_document = self.current_location();
                self.error = None;
                self.persist_history_file();
                self.save_state_now();
                cx.notify();
            }
            Err(err) => {
                self.error = Some(err.to_string());
                cx.notify();
            }
        }
    }

    fn activate_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        if self.active == Some(index) {
            return;
        }
        self.begin_navigation();
        if self.active != Some(index) {
            self.pending_scroll = None;
        }
        self.sync_active_position();
        self.active = Some(index);
        self.toc_followed = None;
        self.scroll_y = Self::scroll_y_for_position(
            self.tabs.get(index).and_then(|tab| tab.layout.as_ref()),
            &self.tabs[index].position,
        );
        self.finish_navigation();
        self.error = None;
        self.save_state_now();
        cx.notify();
    }

    fn close_tab_at(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        let focused_tab = matches!(
            self.focus_target,
            Some(FocusTarget::Tab(_) | FocusTarget::TabClose(_))
        );
        let closing_tab_id = self.tabs.get(index).map(|tab| tab.book.id);
        self.sync_active_position();
        self.tabs.remove(index);
        if closing_tab_id.is_some()
            && self
                .pending_scroll
                .as_ref()
                .is_some_and(|pending| Some(pending.tab_id) == closing_tab_id)
        {
            self.pending_scroll = None;
        }
        match self.active {
            Some(active) if active == index => {
                if self.tabs.is_empty() {
                    self.active = None;
                    self.scroll_y = 0.0;
                } else {
                    let next = index.min(self.tabs.len() - 1);
                    self.active = Some(next);
                    self.scroll_y = Self::scroll_y_for_position(
                        self.tabs.get(next).and_then(|tab| tab.layout.as_ref()),
                        &self.tabs[next].position,
                    );
                }
            }
            Some(active) if active > index => {
                self.active = Some(active - 1);
            }
            _ => {}
        }
        self.error = None;
        if focused_tab {
            self.focus_target = self.active.map(FocusTarget::Tab);
        }
        self.normalize_focus();
        self.save_state_now();
        cx.notify();
    }

    fn next_tab(&mut self, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        let current = self.active.unwrap_or(0);
        self.activate_tab((current + 1) % self.tabs.len(), cx);
    }

    fn prev_tab(&mut self, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        let current = self.active.unwrap_or(0);
        let next = if current == 0 {
            self.tabs.len() - 1
        } else {
            current - 1
        };
        self.activate_tab(next, cx);
    }

    fn sync_active_position(&mut self) {
        let Some(index) = self.active else {
            return;
        };
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let Some(layout) = tab.layout.as_ref() else {
            return;
        };
        let position = layout.position_at(self.scroll_y);
        let path_key = tab.path_key.clone();
        if let Some(job) = self.layout_job.as_mut() {
            job.job.raise_target(position.chapter);
        }
        self.state.positions.insert(path_key, position);
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.position = position;
        }
        self.sync_history_position();
    }

    fn touch_active_position(&mut self) {
        let Some(index) = self.active else {
            return;
        };
        let Some(path) = self.tabs.get(index).map(|tab| tab.path_key.clone()) else {
            return;
        };
        self.state.touch_position(&path);
    }

    fn sidebar_width_ceiling(window_width: f32) -> f32 {
        (window_width - SIDEBAR_READING_MIN_WIDTH)
            .clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
    }

    fn effective_sidebar_width(&self, window_width: f32) -> f32 {
        self.settings
            .sidebar_width
            .clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
            .min(Self::sidebar_width_ceiling(window_width))
    }

    fn visible_sidebar_width(&self, window_width: f32, has_tab: bool) -> f32 {
        if has_tab && self.settings.sidebar_visible {
            self.effective_sidebar_width(window_width)
        } else {
            0.0
        }
    }

    fn toc_len(&self) -> usize {
        self.active
            .and_then(|index| self.tabs.get(index))
            .map(|tab| tab.book.toc.len())
            .unwrap_or(0)
    }

    fn selected_font_row_index(&self) -> usize {
        self.settings
            .font_family
            .as_deref()
            .and_then(|family| self.fonts.iter().position(|font| font == family))
            .map(|index| index + 1)
            .unwrap_or(0)
    }

    fn settings_scroll_index(target: FocusTarget) -> Option<usize> {
        match target {
            FocusTarget::Theme(_) => Some(0),
            FocusTarget::FontPicker | FocusTarget::FontList => Some(1),
            FocusTarget::FontSizeDown | FocusTarget::FontSizeUp => Some(2),
            FocusTarget::LineHeightDown | FocusTarget::LineHeightUp => Some(3),
            FocusTarget::ColumnWidthDown | FocusTarget::ColumnWidthUp => Some(4),
            FocusTarget::SidebarWidthDown
            | FocusTarget::SidebarWidthUp
            | FocusTarget::ResetSidebar => Some(5),
            FocusTarget::ResetAppearance => Some(6),
            _ => None,
        }
    }

    fn focus_targets(&self) -> Vec<FocusTarget> {
        let mut targets = Vec::new();
        let has_tab = self.active.is_some();
        if has_tab {
            for index in 0..self.tabs.len() {
                targets.push(FocusTarget::Tab(index));
                targets.push(FocusTarget::TabClose(index));
            }
            if !self.settings.sidebar_visible {
                targets.push(FocusTarget::ShowContents);
            }
        }
        targets.push(FocusTarget::OpenBook);
        targets.push(FocusTarget::Appearance);
        if self.settings_open {
            targets.push(FocusTarget::Theme(ThemeMode::Light));
            targets.push(FocusTarget::Theme(ThemeMode::Dark));
            targets.push(FocusTarget::Theme(ThemeMode::System));
            targets.push(FocusTarget::FontPicker);
            if self.font_list_open {
                targets.push(FocusTarget::FontList);
            }
            targets.push(FocusTarget::FontSizeDown);
            targets.push(FocusTarget::FontSizeUp);
            targets.push(FocusTarget::LineHeightDown);
            targets.push(FocusTarget::LineHeightUp);
            targets.push(FocusTarget::ColumnWidthDown);
            targets.push(FocusTarget::ColumnWidthUp);
            targets.push(FocusTarget::SidebarWidthDown);
            targets.push(FocusTarget::SidebarWidthUp);
            targets.push(FocusTarget::ResetSidebar);
            targets.push(FocusTarget::ResetAppearance);
            targets.push(FocusTarget::CloseSettings);
        }
        if has_tab && self.settings.sidebar_visible {
            targets.push(FocusTarget::HideSidebar);
            targets.push(FocusTarget::ResizeHandle);
            if self.toc_len() > 0 {
                targets.push(FocusTarget::Toc);
            }
        }
        if !has_tab {
            targets.push(FocusTarget::WelcomeOpen);
            for index in 0..self.state.recent.len() {
                targets.push(FocusTarget::Recent(index));
            }
        }
        if self.error.is_some() {
            targets.push(FocusTarget::DismissError);
        }
        targets
    }

    fn normalize_focus(&mut self) {
        let Some(target) = self.focus_target else {
            return;
        };
        if !self.focus_targets().contains(&target) {
            self.focus_target = None;
            return;
        }
        if target == FocusTarget::Toc {
            let len = self.toc_len();
            if len == 0 {
                self.focus_target = None;
            } else {
                self.toc_focus = self.toc_focus.min(len - 1);
            }
        } else if target == FocusTarget::FontList {
            let len = self.fonts.len() + 1;
            self.font_focus = self.font_focus.min(len.saturating_sub(1));
        }
    }

    fn set_focus(&mut self, target: Option<FocusTarget>, cx: &mut Context<Self>) {
        let previous = self.focus_target;
        self.focus_target = target;
        if let Some(target) = target {
            match target {
                FocusTarget::Toc => {
                    let len = self.toc_len();
                    if len == 0 {
                        self.focus_target = None;
                    } else {
                        if previous != Some(FocusTarget::Toc) {
                            self.toc_focus = self
                                .current_toc_entry()
                                .unwrap_or(0)
                                .min(len.saturating_sub(1));
                        } else {
                            self.toc_focus = self.toc_focus.min(len.saturating_sub(1));
                        }
                        self.toc_scroll.scroll_to_item(self.toc_focus);
                    }
                }
                FocusTarget::FontList => {
                    if !self.font_list_open {
                        self.focus_target = None;
                    } else {
                        let len = self.fonts.len() + 1;
                        if previous != Some(FocusTarget::FontList) {
                            self.font_focus = self.selected_font_row_index().min(len - 1);
                        } else {
                            self.font_focus = self.font_focus.min(len - 1);
                        }
                        self.font_scroll.scroll_to_item(self.font_focus);
                    }
                }
                _ => {}
            }
            if let Some(index) = Self::settings_scroll_index(target) {
                self.settings_scroll.scroll_to_item(index);
            }
        }
        cx.notify();
    }

    fn focus_next(&mut self, reverse: bool, cx: &mut Context<Self>) {
        let targets = self.focus_targets();
        if targets.is_empty() {
            self.focus_target = None;
            cx.notify();
            return;
        }
        let current = self
            .focus_target
            .and_then(|target| targets.iter().position(|candidate| *candidate == target));
        let next = match current {
            Some(index) if reverse => (index + targets.len() - 1) % targets.len(),
            Some(index) => (index + 1) % targets.len(),
            None if reverse => targets.len() - 1,
            None => 0,
        };
        self.set_focus(Some(targets[next]), cx);
    }

    fn toggle_settings_panel(&mut self, keyboard: bool, cx: &mut Context<Self>) {
        if self.settings_open {
            self.close_panel(cx);
        } else {
            self.settings_open = true;
            self.font_list_open = false;
            if keyboard {
                self.set_focus(Some(FocusTarget::Theme(self.settings.theme)), cx);
            } else {
                cx.notify();
            }
        }
    }

    fn activate_focus(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.focus_target else {
            return;
        };
        match target {
            FocusTarget::OpenBook => self.open_book_dialog(cx),
            FocusTarget::WelcomeOpen => self.open_book_dialog(cx),
            FocusTarget::Appearance => self.toggle_settings_panel(true, cx),
            FocusTarget::ShowContents => self.set_sidebar_visible(true, cx),
            FocusTarget::HideSidebar => self.set_sidebar_visible(false, cx),
            FocusTarget::ResizeHandle => {}
            FocusTarget::Toc => self.jump_to_toc(self.toc_focus, cx),
            FocusTarget::Tab(index) => self.activate_tab(index, cx),
            FocusTarget::TabClose(index) => self.close_tab_at(index, cx),
            FocusTarget::Theme(theme) => self.choose_theme(theme, cx),
            FocusTarget::FontPicker => {
                let opening = !self.font_list_open;
                self.font_list_open = opening;
                if opening {
                    self.font_focus = self.selected_font_row_index();
                    self.focus_target = Some(FocusTarget::FontList);
                    self.font_scroll.scroll_to_item(self.font_focus);
                }
                cx.notify();
            }
            FocusTarget::FontList => {
                let family = if self.font_focus == 0 {
                    None
                } else {
                    self.fonts.get(self.font_focus - 1).cloned()
                };
                self.choose_font(family, cx);
                self.focus_target = Some(FocusTarget::FontPicker);
                cx.notify();
            }
            FocusTarget::FontSizeDown => self.adjust_font_size(-1.0, cx),
            FocusTarget::FontSizeUp => self.adjust_font_size(1.0, cx),
            FocusTarget::LineHeightDown => self.adjust_line_height(-0.05, cx),
            FocusTarget::LineHeightUp => self.adjust_line_height(0.05, cx),
            FocusTarget::ColumnWidthDown => self.adjust_column_width(-40.0, cx),
            FocusTarget::ColumnWidthUp => self.adjust_column_width(40.0, cx),
            FocusTarget::SidebarWidthDown => {
                self.adjust_sidebar_width(-SIDEBAR_WIDTH_STEP, cx);
            }
            FocusTarget::SidebarWidthUp => {
                self.adjust_sidebar_width(SIDEBAR_WIDTH_STEP, cx);
            }
            FocusTarget::ResetSidebar => self.reset_sidebar(cx),
            FocusTarget::ResetAppearance => self.reset_appearance(cx),
            FocusTarget::CloseSettings => self.close_panel(cx),
            FocusTarget::Recent(index) => {
                if let Some(path) = self.state.recent.get(index).cloned() {
                    self.focus_target = None;
                    self.open_path(PathBuf::from(path), true, cx);
                }
            }
            FocusTarget::DismissError => {
                self.error = None;
                self.focus_target = None;
                cx.notify();
            }
        }
    }

    fn adjust_focused_value(&mut self, direction: f32, cx: &mut Context<Self>) {
        let Some(target) = self.focus_target else {
            return;
        };
        match target {
            FocusTarget::FontSizeDown | FocusTarget::FontSizeUp => {
                self.adjust_font_size(direction, cx)
            }
            FocusTarget::LineHeightDown | FocusTarget::LineHeightUp => {
                self.adjust_line_height(direction * 0.05, cx)
            }
            FocusTarget::ColumnWidthDown | FocusTarget::ColumnWidthUp => {
                self.adjust_column_width(direction * 40.0, cx)
            }
            FocusTarget::SidebarWidthDown
            | FocusTarget::SidebarWidthUp
            | FocusTarget::ResizeHandle => {
                self.adjust_sidebar_width(direction * SIDEBAR_WIDTH_STEP, cx)
            }
            _ => {}
        }
    }

    fn move_list_focus(&mut self, delta: isize, cx: &mut Context<Self>) {
        match self.focus_target {
            Some(FocusTarget::Toc) => {
                let len = self.toc_len();
                if len == 0 {
                    return;
                }
                let next = (self.toc_focus as isize + delta).clamp(0, len as isize - 1) as usize;
                if next != self.toc_focus {
                    self.toc_focus = next;
                    self.toc_scroll.scroll_to_item(next);
                    cx.notify();
                }
            }
            Some(FocusTarget::FontList) => {
                let len = self.fonts.len() + 1;
                if len == 0 {
                    return;
                }
                let next =
                    (self.font_focus as isize + delta).clamp(0, len as isize - 1) as usize;
                if next != self.font_focus {
                    self.font_focus = next;
                    self.font_scroll.scroll_to_item(next);
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    fn ensure_active_layout(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        dark: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.active else {
            self.layout_job = None;
            self.layout_task_generation = None;
            return;
        };
        let Some(tab) = self.tabs.get(index) else {
            self.layout_job = None;
            self.layout_task_generation = None;
            return;
        };
        let css = reader_css(&self.settings, dark);
        let key = LayoutKey {
            width_bits: width.to_bits(),
            height_bits: height.to_bits(),
            scale_bits: scale.to_bits(),
            dark,
            css,
        };
        let tab_id = tab.book.id;
        let target_chapter = tab.position.chapter;
        let layout_key_matches = tab.layout_key.as_ref() == Some(&key);
        let has_layout = tab.layout.is_some();
        let layout_incomplete = tab
            .layout
            .as_ref()
            .is_some_and(|layout| !layout.is_complete());
        let start_chapter = tab
            .layout
            .as_ref()
            .map(|layout| layout.chapters.len())
            .unwrap_or(0);
        let book = tab.book.clone();

        let matching_job = self
            .layout_job
            .as_ref()
            .is_some_and(|job| job.tab_id == tab_id && job.key == key && !job.job.is_complete());
        if matching_job {
            if let Some(job) = self.layout_job.as_mut() {
                job.job.raise_target(target_chapter);
            }
            self.ensure_layout_task(cx);
            return;
        }
        self.layout_job = None;
        self.layout_task_generation = None;

        if layout_key_matches {
            if !has_layout || !layout_incomplete {
                return;
            }
            let job = ReaderLayoutJob::new_tail(
                book,
                &self.settings,
                dark,
                width,
                height,
                scale,
                start_chapter,
            );
            self.install_layout_job(job, tab_id, key, cx);
            return;
        }

        if let Some(tab) = self.tabs.get_mut(index) {
            tab.layout = None;
            tab.layout_key = None;
            tab.render_error = None;
        }
        let job = ReaderLayoutJob::new_prefix(
            book,
            &self.settings,
            dark,
            width,
            height,
            scale,
            target_chapter,
        );
        self.install_layout_job(job, tab_id, key, cx);
    }

    fn install_layout_job(
        &mut self,
        job: ReaderLayoutJob,
        tab_id: u64,
        key: LayoutKey,
        cx: &mut Context<Self>,
    ) {
        self.layout_generation = self.layout_generation.wrapping_add(1);
        let generation = self.layout_generation;
        self.layout_job = Some(ActiveLayoutJob {
            tab_id,
            key,
            generation,
            job,
        });
        self.ensure_layout_task(cx);
    }

    fn ensure_layout_task(&mut self, cx: &mut Context<Self>) {
        let Some(generation) = self.layout_job.as_ref().map(|job| job.generation) else {
            self.layout_task_generation = None;
            return;
        };
        if self.layout_task_generation == Some(generation) {
            return;
        }
        self.layout_task_generation = Some(generation);
        cx.spawn(async move |this, cx| {
            loop {
                // Yielding through the foreground executor lets the event loop
                // process input and paint between chapter layouts.
                cx.foreground_executor().spawn(async {}).await;
                let Ok(keep_going) = this.update(cx, |app, cx| {
                    if app.layout_task_generation != Some(generation) {
                        return false;
                    }
                    if !app
                        .layout_job
                        .as_ref()
                        .is_some_and(|job| job.generation == generation)
                    {
                        return false;
                    }
                    app.step_layout_job(cx);
                    app.layout_job
                        .as_ref()
                        .is_some_and(|job| job.generation == generation)
                }) else {
                    break;
                };
                if !keep_going {
                    break;
                }
            }
            let _ = this.update(cx, |app, _| {
                if app.layout_task_generation == Some(generation) {
                    app.layout_task_generation = None;
                }
            });
        })
        .detach();
    }

    fn step_layout_job(&mut self, cx: &mut Context<Self>) {
        let Some(mut active_job) = self.layout_job.take() else {
            return;
        };
        let Some(index) = self.active else {
            return;
        };
        let key = active_job.key.clone();
        let tab_id = active_job.tab_id;
        let mut install_scroll = None;
        let mut finished = false;
        let mut failed = false;
        {
            let Some(tab) = self.tabs.get_mut(index) else {
                return;
            };
            if tab.book.id != tab_id {
                return;
            }
            match active_job.job.advance(&mut tab.layout) {
                Ok(LayoutStep::Installed) => {
                    tab.layout_key = Some(key.clone());
                    tab.render_error = None;
                    // The freshly parsed book already carries the persisted
                    // checkbox states; the DOM toggle and the source write
                    // happen together, so the installed layout is authoritative.
                    tab.pending_checkboxes.clear();
                    tab.checkbox_states = tab
                        .layout
                        .as_ref()
                        .map(|layout| layout.checkbox_states())
                        .unwrap_or_default();
                    install_scroll = Some(Self::scroll_y_for_position(
                        tab.layout.as_ref(),
                        &tab.position,
                    ));
                }
                Ok(LayoutStep::Appended) | Ok(LayoutStep::Pending) | Ok(LayoutStep::Complete) => {
                }
                Err(err) => {
                    tab.layout = None;
                    tab.layout_key = Some(key.clone());
                    tab.render_error = Some(err.to_string());
                    finished = true;
                    failed = true;
                }
            }
            if !finished {
                finished = active_job.job.is_complete();
            }
        }
        if let Some(scroll) = install_scroll {
            self.scroll_y = scroll;
        }
        if !finished {
            self.layout_job = Some(active_job);
        }
        if failed {
            self.pending_scroll = None;
        }
        self.apply_pending_scroll(cx);
        cx.notify();
    }

    fn apply_pending_scroll(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_scroll.clone() else {
            return;
        };
        let Some(index) = self.active else {
            self.pending_scroll = None;
            return;
        };
        let Some(tab) = self.tabs.get(index) else {
            self.pending_scroll = None;
            return;
        };
        if tab.book.id != pending.tab_id {
            self.pending_scroll = None;
            return;
        }
        let target = {
            let Some(layout) = tab.layout.as_ref() else {
                return;
            };
            if pending.chapter >= tab.book.chapters.len() {
                self.pending_scroll = None;
                return;
            }
            if pending.chapter >= layout.chapters.len() {
                return;
            }
            let local = pending
                .anchor
                .as_deref()
                .and_then(|anchor| layout.anchor_offset(pending.chapter, anchor))
                .unwrap_or(0.0);
            layout.offsets[pending.chapter] + local
        };
        self.pending_scroll = None;
        self.set_scroll_y(target, cx);
        // A deferred TOC jump or in-book link completes its navigation once
        // the target chapter's layout has arrived.
        self.finish_navigation();
    }

    fn state_snapshot(&self) -> AppState {
        AppState {
            tabs: self
                .tabs
                .iter()
                .map(|tab| SavedTab {
                    path: tab.path_key.clone(),
                    position: Some(tab.position),
                })
                .collect(),
            active_tab: self.active,
            recent: self.state.recent.clone(),
            window: self.state.window,
            positions: self.state.positions.clone(),
            position_updated: self.state.position_updated.clone(),
            recent_updated: self.state.recent_updated.clone(),
        }
    }

    fn save_state_now(&mut self) {
        if !self.persist {
            return;
        }
        let snapshot = self.state_snapshot();
        let _ = save_state_merged(&snapshot);
        let _ = save_session(&self.instance_id, &snapshot);
        self.persist_history_file();
        self.last_persist = Instant::now();
    }

    fn maybe_save_state(&mut self) {
        if self.last_persist.elapsed() >= Duration::from_millis(350) {
            self.save_state_now();
        }
    }

    pub fn persist_now(&mut self) {
        self.sync_active_position();
        self.save_state_now();
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if !self.persist {
            return;
        }
        if save_settings_merged(&self.settings, &self.settings_baseline).is_ok() {
            self.settings_baseline = self.settings.clone();
        }
    }

    fn move_active_tab(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(index) = self.active else {
            return;
        };
        if self.tabs.len() < 2 {
            return;
        }
        let target = if delta < 0 {
            index.saturating_sub(1)
        } else {
            (index + 1).min(self.tabs.len() - 1)
        };
        self.move_tab(index, target, cx);
    }

    fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if self.tabs.len() < 2 || from >= self.tabs.len() {
            return;
        }
        let to = to.min(self.tabs.len() - 1);
        if from == to {
            return;
        }
        let active_id = self
            .active
            .and_then(|index| self.tabs.get(index))
            .map(|tab| tab.book.id);
        let focused_tab = match self.focus_target {
            Some(FocusTarget::Tab(index)) => {
                self.tabs.get(index).map(|tab| (tab.book.id, false))
            }
            Some(FocusTarget::TabClose(index)) => {
                self.tabs.get(index).map(|tab| (tab.book.id, true))
            }
            _ => None,
        };
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        if let Some(id) = active_id {
            self.active = self.tabs.iter().position(|tab| tab.book.id == id);
        }
        if let Some((id, close)) = focused_tab {
            if let Some(index) = self.tabs.iter().position(|tab| tab.book.id == id) {
                self.focus_target = Some(if close {
                    FocusTarget::TabClose(index)
                } else {
                    FocusTarget::Tab(index)
                });
            }
        }
        self.normalize_focus();
        self.save_state_now();
        cx.notify();
    }

    fn choose_theme(&mut self, theme: ThemeMode, cx: &mut Context<Self>) {
        if self.settings.theme == theme {
            return;
        }
        self.sync_active_position();
        self.settings.theme = theme;
        self.save_settings();
        cx.notify();
    }

    /// Screen scroll offset for a stored reading position. A missing layout
    /// (not built yet) yields 0.
    fn scroll_y_for_position(
        layout: Option<&ReaderLayout>,
        position: &ReadingPosition,
    ) -> f32 {
        layout
            .map(|layout| layout.scroll_for_position(position))
            .unwrap_or(0.0)
    }

    fn choose_font(&mut self, family: Option<String>, cx: &mut Context<Self>) {
        self.sync_active_position();
        self.settings.font_family = family;
        self.font_list_open = false;
        if self.focus_target == Some(FocusTarget::FontList) {
            self.focus_target = Some(FocusTarget::FontPicker);
        }
        self.save_settings();
        cx.notify();
    }

    fn adjust_font_size(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.sync_active_position();
        self.settings.font_size = (self.settings.font_size + delta).clamp(10.0, 48.0);
        self.settings.sanitize();
        self.save_settings();
        cx.notify();
    }

    fn adjust_line_height(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.sync_active_position();
        self.settings.line_height = (self.settings.line_height + delta).clamp(1.0, 3.0);
        self.settings.sanitize();
        self.save_settings();
        cx.notify();
    }

    fn adjust_column_width(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.sync_active_position();
        self.settings.column_width = (self.settings.column_width + delta).clamp(320.0, 1600.0);
        self.settings.sanitize();
        self.save_settings();
        cx.notify();
    }

    fn set_sidebar_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.settings.sidebar_visible == visible {
            return;
        }
        if self.active.is_some() {
            self.sync_active_position();
        }
        self.settings.sidebar_visible = visible;
        self.sidebar_drag = None;
        if !visible
            && matches!(
                self.focus_target,
                Some(FocusTarget::HideSidebar | FocusTarget::ResizeHandle | FocusTarget::Toc)
            )
        {
            self.focus_target = Some(FocusTarget::ShowContents);
        } else if visible && self.focus_target == Some(FocusTarget::ShowContents) {
            self.focus_target = Some(FocusTarget::HideSidebar);
        }
        self.save_settings();
        cx.notify();
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.active.is_none() {
            return;
        }
        self.set_sidebar_visible(!self.settings.sidebar_visible, cx);
    }

    fn adjust_sidebar_width(&mut self, delta: f32, cx: &mut Context<Self>) {
        if self.active.is_some() {
            self.sync_active_position();
        }
        self.settings.sidebar_width =
            (self.settings.sidebar_width + delta).clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX);
        self.settings.sanitize();
        self.save_settings();
        cx.notify();
    }

    fn reset_sidebar_width(&mut self, cx: &mut Context<Self>) {
        if self.settings.sidebar_width == SIDEBAR_WIDTH_DEFAULT {
            return;
        }
        if self.active.is_some() {
            self.sync_active_position();
        }
        self.settings.sidebar_width = SIDEBAR_WIDTH_DEFAULT;
        self.sidebar_drag = None;
        self.save_settings();
        cx.notify();
    }

    fn reset_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.settings.sidebar_visible
            && self.settings.sidebar_width == SIDEBAR_WIDTH_DEFAULT
        {
            return;
        }
        if self.active.is_some() {
            self.sync_active_position();
        }
        self.settings.sidebar_visible = true;
        self.settings.sidebar_width = SIDEBAR_WIDTH_DEFAULT;
        self.sidebar_drag = None;
        self.save_settings();
        cx.notify();
    }

    fn start_sidebar_drag(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left || !self.settings.sidebar_visible {
            return;
        }
        if event.click_count >= 2 {
            self.reset_sidebar_width(cx);
            return;
        }
        let window_width = window.viewport_size().width.as_f32();
        let width = self.effective_sidebar_width(window_width);
        self.focus_target = Some(FocusTarget::ResizeHandle);
        self.sidebar_drag = Some(SidebarDrag {
            start_x: event.position.x.as_f32(),
            start_width: width,
            preview_width: width,
        });
        cx.notify();
    }

    fn sidebar_drag_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !event.dragging() {
            self.finish_sidebar_drag(cx);
            return;
        }
        let Some(mut drag) = self.sidebar_drag else {
            return;
        };
        let window_width = window.viewport_size().width.as_f32();
        let ceiling = Self::sidebar_width_ceiling(window_width);
        let width = (drag.start_width + (event.position.x.as_f32() - drag.start_x))
            .clamp(SIDEBAR_WIDTH_MIN, ceiling);
        if (width - drag.preview_width).abs() > 0.05 {
            drag.preview_width = width;
            self.sidebar_drag = Some(drag);
            cx.notify();
        }
    }

    fn finish_sidebar_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.sidebar_drag.take() else {
            return;
        };
        if (drag.preview_width - drag.start_width).abs() >= 0.5 {
            self.sync_active_position();
            self.settings.sidebar_width = drag
                .preview_width
                .clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX);
            self.settings.sanitize();
            self.save_settings();
        }
        cx.notify();
    }

    fn reset_appearance(&mut self, cx: &mut Context<Self>) {
        self.sync_active_position();
        let sidebar_visible = self.settings.sidebar_visible;
        let sidebar_width = self.settings.sidebar_width;
        self.settings = Settings::default();
        self.settings.sidebar_visible = sidebar_visible;
        self.settings.sidebar_width = sidebar_width;
        self.font_list_open = false;
        self.save_settings();
        cx.notify();
    }

    fn close_panel(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        let had_settings = self.settings_open;
        let had_error = self.error.is_some();
        if had_settings {
            self.settings_open = false;
            changed = true;
        }
        if self.font_list_open {
            self.font_list_open = false;
            changed = true;
        }
        if self.error.is_some() {
            self.error = None;
            changed = true;
        }
        if had_settings {
            if self
                .focus_target
                .is_some_and(FocusTarget::is_settings_control)
            {
                self.focus_target = Some(FocusTarget::Appearance);
                changed = true;
            }
        } else if had_error {
            if self.focus_target == Some(FocusTarget::DismissError) {
                self.focus_target = None;
                changed = true;
            }
        } else if self.focus_target.is_some() {
            self.focus_target = None;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn install_window_observers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window_subscriptions
            .push(cx.observe_window_bounds(window, |_this, _window, cx| cx.notify()));
        self.window_subscriptions
            .push(cx.observe_window_appearance(window, |_this, _window, cx| cx.notify()));
    }

    // ---- Find in document ------------------------------------------------

    fn search_layout_id(&self) -> Option<(u64, Option<LayoutKey>, usize)> {
        let index = self.active?;
        let tab = self.tabs.get(index)?;
        Some((tab.book.id, tab.layout_key.clone(), index))
    }

    fn open_search(&mut self, cx: &mut Context<Self>) {
        if self.active.is_none() {
            return;
        }
        self.search_open = true;
        self.focus_target = None;
        // Recompute immediately so the count reflects the existing query.
        self.recompute_search(cx);
        cx.notify();
    }

    fn close_search(&mut self, cx: &mut Context<Self>) {
        if !self.search_open {
            return;
        }
        self.search_open = false;
        self.search_matches.clear();
        self.search_layout_key = None;
        cx.notify();
    }

    /// Recompute matches for the active tab when the query or the laid-out
    /// document changed. Matches are searched only once the layout is
    /// complete so the whole document is covered; until then the list stays
    /// empty and no hit is highlighted.
    fn recompute_search(&mut self, _cx: &mut Context<Self>) {
        if !self.search_open {
            return;
        }
        let Some(index) = self.active else {
            self.search_matches.clear();
            self.search_layout_key = None;
            return;
        };
        let Some(tab) = self.tabs.get(index) else {
            self.search_matches.clear();
            self.search_layout_key = None;
            return;
        };
        let query = self.search_query.clone();
        let layout = tab.layout.as_ref();
        let complete = layout.is_some_and(|layout| layout.is_complete());
        if !complete {
            self.search_matches.clear();
            return;
        }
        let key = self.search_layout_id();
        if self.search_layout_key == key {
            return;
        }
        self.search_layout_key = key;
        self.search_matches = layout.map(|layout| layout.search(&query)).unwrap_or_default();
        if self.search_index >= self.search_matches.len() {
            self.search_index = 0;
        }
    }

    fn set_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.search_query == query {
            return;
        }
        self.search_query = query;
        self.search_index = 0;
        self.search_layout_key = None;
        self.recompute_search(cx);
        self.scroll_to_search_match(self.search_index, cx);
        cx.notify();
    }

    fn search_insert(&mut self, text: &str, cx: &mut Context<Self>) {
        if !self.search_open {
            return;
        }
        let mut query = self.search_query.clone();
        query.push_str(text);
        self.set_search_query(query, cx);
    }

    fn search_backspace(&mut self, cx: &mut Context<Self>) {
        if !self.search_open {
            return;
        }
        let mut query = self.search_query.clone();
        query.pop();
        self.set_search_query(query, cx);
    }

    fn search_next(&mut self, cx: &mut Context<Self>) {
        if !self.search_open || self.search_matches.is_empty() {
            return;
        }
        self.search_index = (self.search_index + 1) % self.search_matches.len();
        self.scroll_to_search_match(self.search_index, cx);
        cx.notify();
    }

    fn search_prev(&mut self, cx: &mut Context<Self>) {
        if !self.search_open || self.search_matches.is_empty() {
            return;
        }
        self.search_index = (self.search_index
            + self.search_matches.len()
            - 1)
            % self.search_matches.len();
        self.scroll_to_search_match(self.search_index, cx);
        cx.notify();
    }

    /// Bring the match at `index` into view (about a quarter down the
    /// viewport) and record the reading position.
    fn scroll_to_search_match(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(hit) = self.search_matches.get(index).copied() else {
            return;
        };
        let viewport_height = self
            .active
            .and_then(|i| self.tabs.get(i))
            .and_then(|tab| tab.layout.as_ref())
            .map(|layout| layout.viewport_height)
            .unwrap_or(0.0);
        let target = (hit.y - viewport_height * 0.25).max(0.0);
        self.set_scroll_y(target, cx);
    }

    fn open_search_action(&mut self, _: &OpenSearch, _window: &mut Window, cx: &mut Context<Self>) {
        self.open_search(cx);
    }

    fn go_back_action(&mut self, _: &GoBack, _window: &mut Window, cx: &mut Context<Self>) {
        self.go_back(cx);
    }

    fn go_forward_action(&mut self, _: &GoForward, _window: &mut Window, cx: &mut Context<Self>) {
        self.go_forward(cx);
    }

    fn close_search_action(&mut self, _: &CloseSearch, _window: &mut Window, cx: &mut Context<Self>) {
        self.close_search(cx);
    }

    fn search_next_action(&mut self, _: &SearchNext, _window: &mut Window, cx: &mut Context<Self>) {
        self.search_next(cx);
    }

    fn search_prev_action(&mut self, _: &SearchPrev, _window: &mut Window, cx: &mut Context<Self>) {
        self.search_prev(cx);
    }

    fn search_backspace_action(
        &mut self,
        _: &SearchBackspace,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_open {
            self.search_backspace(cx);
            cx.stop_propagation();
        }
    }

    fn set_scroll_y(&mut self, target: f32, cx: &mut Context<Self>) {
        let Some(index) = self.active else {
            return;
        };
        let Some(layout) = self.tabs.get(index).and_then(|tab| tab.layout.as_ref()) else {
            return;
        };
        let target = target.clamp(0.0, layout.max_scroll());
        if (target - self.scroll_y).abs() > 0.01 {
            self.scroll_y = target;
            self.sync_active_position();
            self.touch_active_position();
            self.maybe_save_state();
            cx.notify();
        }
    }

    fn scroll_by(&mut self, delta: f32) -> bool {
        let Some(index) = self.active else {
            return false;
        };
        let Some(layout) = self.tabs.get(index).and_then(|tab| tab.layout.as_ref()) else {
            return false;
        };
        let new_y = (self.scroll_y + delta).clamp(0.0, layout.max_scroll());
        if (new_y - self.scroll_y).abs() > 0.001 {
            self.scroll_y = new_y;
            true
        } else {
            false
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let raw = event.delta.pixel_delta(window.line_height()).y.as_f32();
        // Natural scrolling is enforced everywhere, matching the sidebar
        // overlay's inversion: the platform delta is applied directly to the
        // reader's scroll position (wheel-away pushes the page up to reveal
        // content lower down).
        self.scroll_reader_by(raw, cx);
    }

    /// Scroll the reader column by `delta` pixels (positive = further down
    /// the document) and persist the reading position.
    fn scroll_reader_by(&mut self, delta: f32, cx: &mut Context<Self>) -> bool {
        if self.scroll_by(delta) {
            self.sync_active_position();
            self.touch_active_position();
            self.maybe_save_state();
            cx.notify();
            true
        } else {
            false
        }
    }

    /// Overlay element for a GPUI `overflow_scroll` container that enforces
    /// natural wheel scrolling. GPUI's built-in handler applies the raw delta
    /// in the bubble phase; this element registers a capture-phase
    /// `ScrollEvent` listener over the container bounds, negates the delta,
    /// moves the handle's offset, and stops propagation so the default
    /// (wrong-direction) handler never runs.
    ///
    /// `on_overflow` receives the portion of the wheel delta the container
    /// could not absorb because it is already at the start/end of its range
    /// (scroll chaining): the Contents sidebar forwards it to the reader so
    /// the wheel keeps working when the TOC cannot scroll any further.
    fn natural_scroll_overlay(
        handle: ScrollHandle,
        on_overflow: Option<
            Box<dyn Fn(f32, &mut Window, &mut App) + 'static>,
        >,
    ) -> AnyElement {
        canvas(
            move |bounds, window, _cx| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |_bounds, hitbox, window, _cx| {
                let view_id = window.current_view();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase != gpui::DispatchPhase::Capture
                        || !hitbox.should_handle_scroll(window)
                    {
                        return;
                    }
                    let delta = event.delta.pixel_delta(window.line_height());
                    let offset = handle.offset();
                    let max = handle.max_offset();
                    let desired = offset.y - delta.y;
                    let next_y = desired.clamp(-max.y, px(0.0));
                    let next = point(offset.x, next_y);
                    if next != offset {
                        handle.set_offset(next);
                        cx.notify(view_id);
                    }
                    // Portion that could not be applied (clamped away) flows
                    // on to the next scroll target.
                    let remainder = (desired - next_y).as_f32();
                    if let Some(on_overflow) = on_overflow.as_ref()
                        && remainder.abs() > 0.01
                    {
                        on_overflow(remainder, window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                });
            },
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .into_any_element()
    }

    fn on_reader_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        let Some(bounds) = self.column_bounds.borrow().clone() else {
            return;
        };
        let local_x = (event.position.x - bounds.left()).as_f32();
        let local_y = (event.position.y - bounds.top()).as_f32();
        if local_x < 0.0
            || local_y < 0.0
            || local_x > bounds.size.width.as_f32()
            || local_y > bounds.size.height.as_f32()
        {
            return;
        }
        let checkbox = self.active.and_then(|index| {
            let tab = self.tabs.get_mut(index)?;
            let layout = tab.layout.as_mut()?;
            let toggled = layout.toggle_checkbox_at(self.scroll_y, local_x, local_y);
            if let Some((_, _, _, states)) = &toggled {
                tab.checkbox_states = states.clone();
            }
            toggled.map(|(_, checked, ordinal, _)| (index, ordinal, checked))
        });
        if let Some((index, ordinal, checked)) = checkbox {
            self.write_checkbox_toggle(index, ordinal, checked, cx);
            return;
        }
        let link = {
            let Some(index) = self.active else {
                return;
            };
            let Some(tab) = self.tabs.get(index) else {
                return;
            };
            let Some(layout) = tab.layout.as_ref() else {
                return;
            };
            layout.link_at(self.scroll_y, local_x, local_y)
        };
        if let Some(link) = link {
            self.follow_link(&link, cx);
        }
    }

    /// Persist a checkbox toggle to the Markdown source. The in-memory view
    /// already reflects the new state; on write or mapping failure the state
    /// is reverted and the error is shown. On success the book is reloaded so
    /// the rendered HTML (checked attributes, TOC) matches the file again.
    fn write_checkbox_toggle(
        &mut self,
        index: usize,
        ordinal: usize,
        checked: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if !tab.book.is_markdown() {
            return;
        }
        let path = tab.book.path.clone();
        let updated = match tab.book.toggle_task_checkbox(ordinal, checked) {
            Some(Ok(source)) => source,
            Some(Err(err)) => {
                self.revert_checkbox(index, ordinal, !checked);
                self.error = Some(err.to_string());
                cx.notify();
                return;
            }
            None => {
                self.revert_checkbox(index, ordinal, !checked);
                return;
            }
        };
        if let Err(err) = crate::state::write_atomic(&path, updated.as_bytes()) {
            self.revert_checkbox(index, ordinal, !checked);
            self.error = Some(format!("could not save {}: {err}", path.display()));
            cx.notify();
            return;
        }
        self.sync_active_position();
        let reloaded = match self.tabs.get(index) {
            Some(tab) => match Book::load(&path, tab.book.id) {
                Ok(book) => Some(Arc::new(book)),
                Err(err) => {
                    self.error = Some(err.to_string());
                    None
                }
            },
            None => None,
        };
        let Some(book) = reloaded else {
            // Keep the old book and rendered state; the error explains why.
            cx.notify();
            return;
        };
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.book = book;
            tab.layout = None;
            tab.layout_key = None;
            tab.render_error = None;
            tab.pending_checkboxes.clear();
            tab.checkbox_states = Vec::new();
        }
        cx.notify();
    }

    fn revert_checkbox(&mut self, index: usize, ordinal: usize, checked: bool) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        if let Some(layout) = tab.layout.as_mut()
            && let Some(states) = layout.apply_checkbox_state(ordinal, checked)
        {
            tab.checkbox_states = states;
        }
    }

    fn follow_link(&mut self, link: &str, cx: &mut Context<Self>) {
        let Ok(url) = Url::parse(link) else {
            return;
        };
        match url.scheme() {
            "http" | "https" => {
                if url.host_str() != Some(BOOK_HOST) {
                    cx.open_url(url.as_str());
                    return;
                }
                let (tab_id, chapter, anchor, target) = {
                    let Some(index) = self.active else {
                        return;
                    };
                    let Some(tab) = self.tabs.get(index) else {
                        return;
                    };
                    let prefix = format!("/{}/", tab.book.id);
                    let Some(relative) = url.path().strip_prefix(&prefix) else {
                        return;
                    };
                    let decoded = percent_encoding::percent_decode_str(relative)
                        .decode_utf8_lossy()
                        .into_owned();
                    let Some(chapter) = tab.book.chapters.iter().position(|chapter| {
                        chapter.href.trim_start_matches('/') == relative
                            || chapter.href.trim_start_matches('/') == decoded
                    }) else {
                        return;
                    };
                    let anchor = url.fragment().map(str::to_string);
                    let target = tab
                        .layout
                        .as_ref()
                        .filter(|layout| chapter < layout.chapters.len())
                        .map(|layout| {
                            let local = anchor
                                .as_deref()
                                .and_then(|fragment| layout.anchor_offset(chapter, fragment))
                                .unwrap_or(0.0);
                            layout.offsets[chapter] + local
                        });
                    (tab.book.id, chapter, anchor, target)
                };
                self.begin_navigation();
                if let Some(target) = target {
                    self.set_scroll_y(target, cx);
                    self.finish_navigation();
                } else {
                    self.pending_scroll = Some(PendingScroll {
                        tab_id,
                        chapter,
                        anchor,
                    });
                    cx.notify();
                }
            }
            "mailto" => cx.open_url(url.as_str()),
            _ => {}
        }
    }

    fn jump_to_toc(&mut self, entry_index: usize, cx: &mut Context<Self>) {
        let (tab_id, chapter, anchor, target) = {
            let Some(index) = self.active else {
                return;
            };
            let Some(tab) = self.tabs.get(index) else {
                return;
            };
            let Some(entry) = tab.book.toc.get(entry_index) else {
                return;
            };
            if entry.chapter >= tab.book.chapters.len() {
                return;
            }
            let anchor = entry.anchor.clone();
            let target = tab
                .layout
                .as_ref()
                .filter(|layout| entry.chapter < layout.chapters.len())
                .map(|layout| {
                    let local = anchor
                        .as_deref()
                        .and_then(|fragment| layout.anchor_offset(entry.chapter, fragment))
                        .unwrap_or(0.0);
                    layout.offsets[entry.chapter] + local
                });
            (tab.book.id, entry.chapter, anchor, target)
        };
        self.begin_navigation();
        if let Some(target) = target {
            self.set_scroll_y(target, cx);
            self.finish_navigation();
        } else {
            self.pending_scroll = Some(PendingScroll {
                tab_id,
                chapter,
                anchor,
            });
            cx.notify();
        }
    }

    /// Keep the Contents sidebar following the reader: when the active TOC
    /// entry changes, scroll the sidebar so that entry stays in view.
    fn follow_toc_entry(&mut self) {
        let current = self.current_toc_entry();
        if current == self.toc_followed {
            return;
        }
        self.toc_followed = current;
        if let Some(entry) = current {
            self.toc_scroll.scroll_to_item(entry);
        }
    }

    fn current_toc_entry(&self) -> Option<usize> {
        let index = self.active?;
        let tab = self.tabs.get(index)?;
        let layout = tab.layout.as_ref()?;
        let chapter = tab.position.chapter.min(tab.book.chapters.len().saturating_sub(1));
        if chapter >= layout.offsets.len() {
            return None;
        }
        let local = (layout.scroll_for_position(&tab.position) - layout.offsets[chapter]).max(0.0);
        let mut best: Option<(usize, f32)> = None;
        for (entry_index, entry) in tab.book.toc.iter().enumerate() {
            if entry.chapter != chapter {
                continue;
            }
            let offset = entry
                .anchor
                .as_deref()
                .and_then(|anchor| layout.anchor_offset(chapter, anchor))
                .unwrap_or(0.0);
            if offset <= local + 1.0 && best.is_none_or(|(_, best_offset)| offset > best_offset) {
                best = Some((entry_index, offset));
            }
        }
        best.map(|(entry, _)| entry)
    }

    fn on_file_drop(
        &mut self,
        paths: &ExternalPaths,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in paths.paths() {
            self.open_path(path.clone(), true, cx);
        }
    }

    fn open_book_action(&mut self, _: &OpenBook, _window: &mut Window, cx: &mut Context<Self>) {
        self.open_book_dialog(cx);
    }

    fn close_tab_action(&mut self, _: &CloseTab, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.active {
            self.close_tab_at(index, cx);
        }
    }

    fn next_tab_action(&mut self, _: &NextTab, _window: &mut Window, cx: &mut Context<Self>) {
        self.next_tab(cx);
    }

    fn prev_tab_action(&mut self, _: &PrevTab, _window: &mut Window, cx: &mut Context<Self>) {
        self.prev_tab(cx);
    }

    fn move_tab_left_action(
        &mut self,
        _: &MoveTabLeft,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_active_tab(-1, cx);
    }

    fn move_tab_right_action(
        &mut self,
        _: &MoveTabRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_active_tab(1, cx);
    }

    fn toggle_settings_action(
        &mut self,
        _: &ToggleSettings,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_settings_panel(true, cx);
    }

    fn close_settings_action(
        &mut self,
        _: &CloseSettings,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_open {
            self.close_search(cx);
            cx.stop_propagation();
            return;
        }
        self.close_panel(cx);
    }

    fn toggle_sidebar_action(
        &mut self,
        _: &ToggleSidebar,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_sidebar(cx);
    }

    fn focus_next_action(
        &mut self,
        _: &FocusNext,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_open {
            cx.stop_propagation();
            return;
        }
        self.focus_next(false, cx);
    }

    fn focus_prev_action(
        &mut self,
        _: &FocusPrev,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_open {
            cx.stop_propagation();
            return;
        }
        self.focus_next(true, cx);
    }

    fn activate_focused_action(
        &mut self,
        _: &ActivateFocused,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_open {
            self.search_next(cx);
            cx.stop_propagation();
            return;
        }
        self.activate_focus(cx);
    }

    fn space_pressed_action(
        &mut self,
        _: &SpacePressed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_open {
            self.search_insert(" ", cx);
            cx.stop_propagation();
            return;
        }
        if self.focus_target.is_some() {
            self.activate_focus(cx);
        } else {
            self.page_down_action(&ScrollPageDown, window, cx);
        }
    }

    fn navigate_up_action(
        &mut self,
        _: &NavigateUp,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_list_focus(-1, cx);
    }

    fn navigate_down_action(
        &mut self,
        _: &NavigateDown,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_list_focus(1, cx);
    }

    fn navigate_left_action(
        &mut self,
        _: &NavigateLeft,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.adjust_focused_value(-1.0, cx);
    }

    fn navigate_right_action(
        &mut self,
        _: &NavigateRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.adjust_focused_value(1.0, cx);
    }

    fn page_down_action(
        &mut self,
        _: &ScrollPageDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let height = (window.viewport_size().height.as_f32() - TAB_HEIGHT).max(1.0);
        if self.scroll_by(height * 0.85) {
            self.sync_active_position();
            self.touch_active_position();
            self.maybe_save_state();
            cx.notify();
        }
    }

    fn page_up_action(&mut self, _: &ScrollPageUp, window: &mut Window, cx: &mut Context<Self>) {
        let height = (window.viewport_size().height.as_f32() - TAB_HEIGHT).max(1.0);
        if self.scroll_by(-height * 0.85) {
            self.sync_active_position();
            self.touch_active_position();
            self.maybe_save_state();
            cx.notify();
        }
    }

    fn scroll_top_action(&mut self, _: &ScrollTop, _window: &mut Window, cx: &mut Context<Self>) {
        self.set_scroll_y(0.0, cx);
    }

    fn scroll_bottom_action(
        &mut self,
        _: &ScrollBottom,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self
            .active
            .and_then(|index| self.tabs.get(index))
            .and_then(|tab| tab.layout.as_ref())
            .map(ReaderLayout::max_scroll)
            .unwrap_or(0.0);
        self.set_scroll_y(target, cx);
    }

    fn brand_icon(&self, size: f32) -> AnyElement {
        match &self.brand_image {
            Some(image) => img(ImageSource::Render(image.clone()))
                .w(px(size))
                .h(px(size))
                .flex_shrink_0()
                .into_any_element(),
            None => div()
                .w(px(size))
                .h(px(size))
                .flex_shrink_0()
                .into_any_element(),
        }
    }

    fn render_top_bar(&self, palette: Palette, progress: Option<i32>, cx: &mut Context<Self>) -> AnyElement {
        let has_tab = self.active.is_some();
        let progress_label = progress
            .map(|value| format!("{value}%"))
            .unwrap_or_else(|| "Loading…".to_string());
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let active = self.active == Some(index);
                let bg = if active {
                    palette.surface_container
                } else {
                    palette.surface
                };
                let fg = if active {
                    palette.on_surface
                } else {
                    palette.on_surface_variant
                };
                let focused = self.focus_target == Some(FocusTarget::Tab(index));
                let close_focused = self.focus_target == Some(FocusTarget::TabClose(index));
                div()
                    .id(("tab", index))
                    .debug_selector(move || format!("tab-{index}"))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .h(px(32.0))
                    .pl(px(10.0))
                    .pr(px(4.0))
                    .rounded(px(6.0))
                    .bg(bg)
                    .when(focused, |style| style.shadow(focus_shadow(palette)))
                    .text_color(fg)
                    .text_size(px(13.0))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.surface_container))
                    .on_drag(
                        TabDrag {
                            from: index,
                            title: tab.book.title.clone(),
                        },
                        move |info: &TabDrag, cursor_offset, _, cx| {
                            let title = info.title.clone();
                            cx.new(|_| TabDragPreview {
                                title,
                                palette,
                                cursor_offset,
                            })
                        },
                    )
                    .on_drop(cx.listener(move |this, drag: &TabDrag, _window, cx| {
                        this.move_tab(drag.from, index, cx);
                    }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.activate_tab(index, cx);
                    }))
                    .child(shorten(&tab.book.title, 28))
                    .child(
                        div()
                            .id(("tab-close", index))
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(22.0))
                            .h(px(22.0))
                            .rounded(px(4.0))
                            .when(close_focused, |style| {
                                style.shadow(focus_shadow(palette))
                            })
                            .text_size(px(14.0))
                            .cursor_pointer()
                            .hover(|style| {
                                style
                                    .bg(palette.error_container)
                                    .text_color(palette.on_error_container)
                            })
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _window, cx| {
                                    cx.stop_propagation();
                                    this.close_tab_at(index, cx);
                                },
                            ))
                            .child("×"),
                    )
            })
            .collect::<Vec<_>>();

        let open_button = button(
            "open-book-button",
            "Open book",
            palette,
            !has_tab,
            self.focus_target == Some(FocusTarget::OpenBook),
            cx.listener(|this, _: &ClickEvent, _window, cx| this.open_book_dialog(cx)),
        );
        let find_button = button(
            "find-button",
            "Find",
            palette,
            self.search_open,
            false,
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.open_search(cx);
            }),
        );
        let back_enabled = self.can_go_back();
        let forward_enabled = self.can_go_forward();
        let back_button = nav_button(
            "back-button",
            "Back",
            palette,
            back_enabled,
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.go_back(cx);
            }),
        );
        let forward_button = nav_button(
            "forward-button",
            "Forward",
            palette,
            forward_enabled,
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.go_forward(cx);
            }),
        );
        let appearance_button = button(
            "appearance-button",
            "Appearance",
            palette,
            false,
            self.focus_target == Some(FocusTarget::Appearance),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.toggle_settings_panel(false, cx);
            }),
        );
        let show_contents_button = button(
            "show-contents-button",
            "Show contents",
            palette,
            false,
            self.focus_target == Some(FocusTarget::ShowContents),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.set_sidebar_visible(true, cx);
            }),
        );

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(TAB_HEIGHT))
            .flex_shrink_0()
            .px(px(12.0))
            .gap(px(12.0))
            .bg(palette.surface)
            .border_b_1()
            .border_color(palette.outline)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(32.0))
                            .h(px(32.0))
                            .flex_shrink_0()
                            .child(self.brand_icon(24.0)),
                    )
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("ebla"),
                    )
                    .children(tabs),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .flex_shrink_0()
                    .when(has_tab, |this| {
                        this.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(palette.on_surface_variant)
                                .child(progress_label),
                        )
                    })
                    .when(has_tab && !self.settings.sidebar_visible, |this| {
                        this.child(show_contents_button)
                    })
                    .when(has_tab, |this| {
                        this.child(back_button)
                            .child(forward_button)
                            .child(find_button)
                    })
                    .child(open_button)
                    .child(appearance_button),
            )
            .into_any_element()
    }

    fn render_sidebar(
        &self,
        palette: Palette,
        progress: Option<i32>,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(index) = self.active else {
            return div().into_any_element();
        };
        let Some(tab) = self.tabs.get(index) else {
            return div().into_any_element();
        };
        let progress_label = progress
            .map(|value| format!("{value}% read"))
            .unwrap_or_else(|| "Loading…".to_string());
        let current_toc = self.current_toc_entry();
        let entries = tab
            .book
            .toc
            .iter()
            .enumerate()
            .map(|(entry_index, entry)| {
                let selected = current_toc == Some(entry_index);
                let bg = if selected {
                    palette.primary_container
                } else {
                    palette.surface_container
                };
                let fg = if selected {
                    palette.on_primary_container
                } else {
                    palette.on_surface
                };
                let focused =
                    self.focus_target == Some(FocusTarget::Toc) && self.toc_focus == entry_index;
                div()
                    .id(("toc-entry", entry_index))
                    .debug_selector(move || format!("toc-entry-{entry_index}"))
                    .w_full()
                    .flex()
                    .items_center()
                    .rounded(px(4.0))
                    .bg(bg)
                    .when(focused, |style| style.shadow(focus_shadow(palette)))
                    .text_color(fg)
                    .text_size(px(13.0))
                    .pl(px(10.0 + entry.depth as f32 * 12.0))
                    .pr(px(10.0))
                    .py(px(6.0))
                    .cursor_pointer()
                    .hover(|style| {
                        style
                            .bg(palette.primary_container)
                            .text_color(palette.on_primary_container)
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.jump_to_toc(entry_index, cx);
                    }))
                    .child(entry.title.clone())
            })
            .collect::<Vec<_>>();
        let entity = cx.entity();
        let dragging = self.sidebar_drag.is_some();
        let handle = div()
            .id("sidebar-resize-handle")
            .debug_selector(|| "sidebar-resize-handle".into())
            .absolute()
            .top(px(0.0))
            .right(px(-4.0))
            .w(px(8.0))
            .h_full()
            .cursor(CursorStyle::ResizeColumn)
            .hover(|style| style.bg(palette.outline))
            .when(dragging, |style| style.bg(palette.primary_container))
            .when(
                self.focus_target == Some(FocusTarget::ResizeHandle),
                |style| style.shadow(focus_shadow(palette)),
            )
            .on_mouse_down(MouseButton::Left, cx.listener(Self::start_sidebar_drag))
            .child(
                canvas(
                    |_, _, _| (),
                    move |_bounds, _, window, _| {
                        window.on_mouse_event({
                            let entity = entity.clone();
                            move |event: &MouseMoveEvent, _phase, window, cx| {
                                entity.update(cx, |this, cx| {
                                    this.sidebar_drag_move(event, window, cx);
                                });
                            }
                        });
                        window.on_mouse_event({
                            let entity = entity.clone();
                            move |_event: &MouseUpEvent, _phase, _window, cx| {
                                entity.update(cx, |this, cx| this.finish_sidebar_drag(cx));
                            }
                        });
                    },
                )
                .size_full(),
            );
        div()
            .id("sidebar-root")
            .debug_selector(|| "sidebar".into())
            .relative()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .h_full()
                    .bg(palette.surface_container)
                    .border_r_1()
                    .border_color(palette.outline)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .px(px(16.0))
                            .py(px(8.0))
                            .text_size(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Contents")
                            .child(
                                div()
                                    .id("hide-sidebar")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(palette.outline)
                                    .bg(palette.surface)
                                    .when(
                                        self.focus_target == Some(FocusTarget::HideSidebar),
                                        |style| style.shadow(focus_shadow(palette)),
                                    )
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .hover(|style| {
                                        style
                                            .bg(palette.primary_container)
                                            .text_color(palette.on_primary_container)
                                    })
                                    .on_click(cx.listener(
                                        |this, _: &ClickEvent, _window, cx| {
                                            this.set_sidebar_visible(false, cx);
                                        },
                                    ))
                                    .child("Hide"),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h(px(0.0))
                            .child(
                                div()
                                    .id("toc-list")
                                    .absolute()
                                    .top(px(0.0))
                                    .left(px(0.0))
                                    .size_full()
                                    .overflow_scroll()
                                    .track_scroll(&self.toc_scroll)
                                    .px(px(8.0))
                                    .py(px(8.0))
                                    .when(entries.is_empty(), |this| {
                                        this.child(
                                            div()
                                                .p(px(12.0))
                                                .text_size(px(13.0))
                                                .text_color(palette.on_surface_variant)
                                                .child("No contents"),
                                        )
                                    })
                                    .children(entries),
                            ),
                    )
                    .child(
                        div()
                            .px(px(16.0))
                            .py(px(10.0))
                            .border_t_1()
                            .border_color(palette.outline)
                            .text_size(px(12.0))
                            .text_color(palette.on_surface_variant)
                            .child(progress_label),
                    ),
            )
            .child(handle)
            .child(Self::natural_scroll_overlay(
                self.toc_scroll.clone(),
                Some(Box::new({
                    let entity = cx.entity();
                    move |remainder, _window, cx| {
                        entity.update(cx, |this, cx| {
                            // `remainder` is in scroll-offset space (negative
                            // offset = further down), the opposite sign of the
                            // reader's scroll_y.
                            this.scroll_reader_by(-remainder, cx);
                            // This reader movement came from a wheel over the
                            // sidebar; the TOC must not chase the now-current
                            // entry and undo the manual sidebar scroll.
                            this.toc_followed = this.current_toc_entry();
                        });
                    }
                })),
            ))
            .into_any_element()
    }

    /// The floating find bar shown at the top of the reading area while the
    /// search is open: query field, match counter, prev/next and close.
    fn render_search_bar(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let query = self.search_query.clone();
        let (count_label, current_label) = if self.search_query.trim().is_empty() {
            (String::new(), String::new())
        } else if self.search_matches.is_empty() {
            ("No matches".to_string(), String::new())
        } else {
            let index = self.search_index.min(self.search_matches.len().saturating_sub(1));
            (
                format!("{} of {}", index + 1, self.search_matches.len()),
                String::new(),
            )
        };
        let _ = current_label;
        let entity = cx.entity();
        let focus_handle = self.focus_handle.clone();
        let input_field = div()
            .id("search-input")
            .debug_selector(|| "search-input".into())
            .relative()
            .flex_1()
            .min_w(px(140.0))
            .h(px(32.0))
            .px(px(8.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(palette.primary)
            .bg(palette.surface)
            .text_size(px(13.0))
            .text_color(palette.on_surface)
            .flex()
            .items_center()
            .child(if query.is_empty() {
                div()
                    .text_color(palette.on_surface_variant)
                    .child("Find in document")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(query.clone())
                    .child(
                        div()
                            .w(px(1.0))
                            .h(px(16.0))
                            .ml(px(1.0))
                            .bg(palette.primary),
                    )
                    .into_any_element()
            })
            .child(
                canvas(
                    |_bounds, _window, _cx| {},
                    move |bounds, _, window, cx| {
                        window.handle_input(
                            &focus_handle,
                            gpui::ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                    },
                )
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                }),
            );
        let count = if count_label.is_empty() {
            div().w(px(0.0)).into_any_element()
        } else {
            div()
                .debug_selector(|| "search-count".into())
                .text_size(px(12.0))
                .text_color(palette.on_surface_variant)
                .child(count_label)
                .into_any_element()
        };
        let icon_button = |id: &'static str,
                           label: &'static str,
                           on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>| {
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.0))
                .h(px(28.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .text_size(px(14.0))
                .text_color(palette.on_surface)
                .hover(|style| style.bg(palette.primary_container))
                .on_click(on_click)
                .child(label)
        };
        let prev = icon_button(
            "search-prev",
            "‹",
            Box::new(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.search_prev(cx);
            })),
        );
        let next = icon_button(
            "search-next",
            "›",
            Box::new(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.search_next(cx);
            })),
        );
        let close = icon_button(
            "search-close",
            "×",
            Box::new(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.close_search(cx);
            })),
        );
        div()
            .id("search-bar")
            .debug_selector(|| "search-bar".into())
            .absolute()
            .top(px(12.0))
            .right(px(16.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .h(px(44.0))
            .px(px(8.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(palette.outline)
            .bg(palette.surface_container)
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.on_surface_variant)
                    .child("Find"),
            )
            .child(input_field)
            .child(count)
            .child(prev)
            .child(next)
            .child(close)
            .into_any_element()
    }

    fn render_reading_area(
        &self,
        palette: Palette,
        column_width: f32,
        reading_width: f32,
        reading_height: f32,
        slices: Vec<PaintedSlice>,
        render_error: Option<String>,
        layout_loading: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(error) = render_error {
            return div()
                .flex()
                .justify_center()
                .items_center()
                .w(px(reading_width))
                .h(px(reading_height))
                .bg(palette.surface)
                .text_color(palette.on_surface_variant)
                .text_size(px(14.0))
                .child(error)
                .into_any_element();
        }
        if layout_loading {
            return div()
                .flex()
                .justify_center()
                .items_center()
                .w(px(reading_width))
                .h(px(reading_height))
                .bg(palette.surface)
                .text_color(palette.on_surface_variant)
                .text_size(px(14.0))
                .child("Preparing book…")
                .into_any_element();
        }
        let scroll_y = self.scroll_y;
        let column_bounds = self.column_bounds.clone();
        let highlights: Vec<SearchHighlight> = if self.search_open {
            self.search_matches
                .iter()
                .enumerate()
                .map(|(index, hit)| SearchHighlight {
                    x: hit.x,
                    y: hit.y,
                    width: hit.width,
                    height: hit.height,
                    current: index == self.search_index,
                })
                .collect()
        } else {
            Vec::new()
        };
        let highlight_color = rgba(0xE9B49A66);
        let current_color = rgba(0xE9B49ACC);
        let canvas_element = canvas(
            move |bounds, _window, _cx| {
                *column_bounds.borrow_mut() = Some(bounds);
            },
            move |bounds, _, window, _cx| {
                let mask = ContentMask { bounds };
                window.with_content_mask(Some(mask), |window| {
                    for slice in &slices {
                        // `slice.y` is the mirrored screen offset: in normal
                        // mode it is the document position, in reverse mode
                        // the distance from the document's end.
                        let top = slice.y - scroll_y;
                        let image_bounds = Bounds::new(
                            point(bounds.left() + px(slice.x), bounds.top() + px(top)),
                            size(px(slice.width), px(slice.height)),
                        );
                        let _ = window.paint_image(
                            image_bounds,
                            image_bounds,
                            Corners::default(),
                            slice.image.clone(),
                            0,
                            false,
                        );
                    }
                    for highlight in &highlights {
                        let top = highlight.y - scroll_y;
                        if top + highlight.height < 0.0 || top > reading_height {
                            continue;
                        }
                        let rect = Bounds::new(
                            point(
                                bounds.left() + px(highlight.x),
                                bounds.top() + px(top),
                            ),
                            size(px(highlight.width), px(highlight.height)),
                        );
                        let color = if highlight.current {
                            current_color
                        } else {
                            highlight_color
                        };
                        window.paint_quad(gpui::fill(rect, color));
                    }
                });
            },
        )
        .w(px(column_width))
        .h(px(reading_height));

        div()
            .id("reading-area")
            .w(px(reading_width))
            .h(px(reading_height))
            .flex()
            .justify_center()
            .items_start()
            .overflow_hidden()
            .bg(palette.surface)
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_reader_mouse_down))
            .child(canvas_element)
            .into_any_element()
    }

    fn render_welcome(
        &self,
        palette: Palette,
        window_width: f32,
        reading_height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let recents = self
            .state
            .recent
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let path_buf = PathBuf::from(path);
                let name = path_buf
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(path)
                    .to_string();
                let parent = path_buf
                    .parent()
                    .map(|parent| parent.to_string_lossy().into_owned())
                    .unwrap_or_default();
                div()
                    .id(("recent", index))
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_start()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .when(
                        self.focus_target == Some(FocusTarget::Recent(index)),
                        |style| style.shadow(focus_shadow(palette)),
                    )
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.primary_container))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.open_path(path_buf.clone(), true, cx);
                    }))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(palette.on_surface)
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(palette.on_surface_variant)
                            .child(parent),
                    )
            })
            .collect::<Vec<_>>();

        let mut content = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .when(self.brand_image.is_some(), |this| {
                this.child(self.brand_icon(64.0))
            })
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Open a book to start reading"),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(palette.on_surface_variant)
                    .child("Markdown (.md, .markdown) and reflowable EPUB (.epub)"),
            )
            .child(button(
                "welcome-open-book",
                "Open book",
                palette,
                true,
                self.focus_target == Some(FocusTarget::WelcomeOpen),
                cx.listener(|this, _: &ClickEvent, _window, cx| this.open_book_dialog(cx)),
            ));
        if !recents.is_empty() {
            content = content.child(
                div()
                    .mt(px(16.0))
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(px(460.0))
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.on_surface_variant)
                            .child("Recent"),
                    )
                    .children(recents),
            );
        }
        div()
            .flex()
            .justify_center()
            .items_center()
            .w(px(window_width))
            .h(px(reading_height))
            .bg(palette.surface)
            .px(px(24.0))
            .child(content)
            .into_any_element()
    }

    fn render_settings(
        &self,
        palette: Palette,
        reading_height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let section_label =
            |text: &'static str| {
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.on_surface_variant)
                    .child(text)
            };

        let theme_buttons = div()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .child(button(
                "theme-light",
                "Light",
                palette,
                self.settings.theme == ThemeMode::Light,
                self.focus_target == Some(FocusTarget::Theme(ThemeMode::Light)),
                cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.choose_theme(ThemeMode::Light, cx);
                }),
            ))
            .child(button(
                "theme-dark",
                "Dark",
                palette,
                self.settings.theme == ThemeMode::Dark,
                self.focus_target == Some(FocusTarget::Theme(ThemeMode::Dark)),
                cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.choose_theme(ThemeMode::Dark, cx);
                }),
            ))
            .child(button(
                "theme-system",
                "System",
                palette,
                self.settings.theme == ThemeMode::System,
                self.focus_target == Some(FocusTarget::Theme(ThemeMode::System)),
                cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.choose_theme(ThemeMode::System, cx);
                }),
            ));

        let current_font = self
            .settings
            .font_family
            .clone()
            .unwrap_or_else(|| "System serif".to_string());
        let mut font_controls = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.0))
                    .text_color(palette.on_surface)
                    .child(current_font),
            )
            .child(button(
                "font-toggle",
                if self.font_list_open { "Hide" } else { "Change" },
                palette,
                false,
                self.focus_target == Some(FocusTarget::FontPicker),
                cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.font_list_open = !this.font_list_open;
                    cx.notify();
                }),
            ));
        if self.font_list_open {
            let mut font_rows = Vec::with_capacity(self.fonts.len() + 1);
            font_rows.push(font_row(
                "font-system",
                "System serif".to_string(),
                self.settings.font_family.is_none(),
                self.focus_target == Some(FocusTarget::FontList) && self.font_focus == 0,
                palette,
                cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.choose_font(None, cx);
                }),
            ));
            for (index, family) in self.fonts.iter().enumerate() {
                let family = family.clone();
                font_rows.push(font_row(
                    ("font-option", index),
                    family.clone(),
                    self.settings.font_family.as_deref() == Some(family.as_str()),
                    self.focus_target == Some(FocusTarget::FontList)
                        && self.font_focus == index + 1,
                    palette,
                    cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.choose_font(Some(family.clone()), cx);
                    }),
                ));
            }
            font_controls = font_controls.child(
                div()
                    .relative()
                    .w_full()
                    .h(px(180.0))
                    .child(
                        div()
                            .id("font-list")
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0))
                            .size_full()
                            .overflow_scroll()
                            .track_scroll(&self.font_scroll)
                            .border_1()
                            .border_color(palette.outline)
                            .rounded(px(8.0))
                            .bg(palette.surface)
                            .children(font_rows),
                    )
                    .child(Self::natural_scroll_overlay(self.font_scroll.clone(), None)),
            );
        }

        let font_size_row = numeric_row(
            "Font size",
            format!("{:.0} px", self.settings.font_size),
            "font-size-down",
            "font-size-up",
            palette,
            self.focus_target == Some(FocusTarget::FontSizeDown),
            self.focus_target == Some(FocusTarget::FontSizeUp),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.adjust_font_size(-1.0, cx);
            }),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.adjust_font_size(1.0, cx);
            }),
        );
        let line_height_row = numeric_row(
            "Line height",
            format!("{:.2}", self.settings.line_height),
            "line-height-down",
            "line-height-up",
            palette,
            self.focus_target == Some(FocusTarget::LineHeightDown),
            self.focus_target == Some(FocusTarget::LineHeightUp),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.adjust_line_height(-0.05, cx);
            }),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.adjust_line_height(0.05, cx);
            }),
        );
        let column_width_row = numeric_row(
            "Column width",
            format!("{:.0} px", self.settings.column_width),
            "column-width-down",
            "column-width-up",
            palette,
            self.focus_target == Some(FocusTarget::ColumnWidthDown),
            self.focus_target == Some(FocusTarget::ColumnWidthUp),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.adjust_column_width(-40.0, cx);
            }),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.adjust_column_width(40.0, cx);
            }),
        );
        let sidebar_width_row = numeric_row(
            "Width",
            format!("{:.0} px", self.settings.sidebar_width),
            "sidebar-width-down",
            "sidebar-width-up",
            palette,
            self.focus_target == Some(FocusTarget::SidebarWidthDown),
            self.focus_target == Some(FocusTarget::SidebarWidthUp),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.adjust_sidebar_width(-SIDEBAR_WIDTH_STEP, cx);
            }),
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.adjust_sidebar_width(SIDEBAR_WIDTH_STEP, cx);
            }),
        );

        div()
            .id("settings")
            .relative()
            .absolute()
            .top(px(TAB_HEIGHT))
            .right(px(0.0))
            .w(px(SETTINGS_WIDTH))
            .h(px(reading_height))
            .flex()
            .flex_col()
            .bg(palette.surface_container)
            .border_l_1()
            .border_color(palette.outline)
            .text_color(palette.on_surface)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(48.0))
                    .px(px(16.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Appearance"),
                    )
                    .child(
                        div()
                            .id("settings-close")
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(6.0))
                            .when(
                                self.focus_target == Some(FocusTarget::CloseSettings),
                                |style| style.shadow(focus_shadow(palette)),
                            )
                            .cursor_pointer()
                            .hover(|style| style.bg(palette.surface))
                            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.close_panel(cx);
                            }))
                            .child("×"),
                    ),
            )
            .child(
                div()
                    .id("settings-scroll")
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_scroll()
                    .track_scroll(&self.settings_scroll)
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .p(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(section_label("Theme"))
                            .child(theme_buttons),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(section_label("Reading font"))
                            .child(font_controls),
                    )
                    .child(font_size_row)
                    .child(line_height_row)
                    .child(column_width_row)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(section_label("Sidebar"))
                            .child(sidebar_width_row)
                            .child(button(
                                "reset-sidebar",
                                "Reset sidebar",
                                palette,
                                false,
                                self.focus_target == Some(FocusTarget::ResetSidebar),
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.reset_sidebar(cx);
                                }),
                            )),
                    )
                    .child(button(
                        "reset-appearance",
                        "Reset appearance",
                        palette,
                        false,
                        self.focus_target == Some(FocusTarget::ResetAppearance),
                        cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.reset_appearance(cx);
                        }),
                    )),
            )
            .child(
                div()
                    .id("settings-scroll-overlay")
                    .absolute()
                    .top(px(48.0))
                    .left(px(0.0))
                    .w(px(SETTINGS_WIDTH))
                    .h(px((reading_height - 48.0).max(0.0)))
                    .child(Self::natural_scroll_overlay(self.settings_scroll.clone(), None)),
            )
            .into_any_element()
    }

    fn render_error(
        &self,
        palette: Palette,
        message: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .absolute()
            .top(px(TAB_HEIGHT + 12.0))
            .right(px(16.0))
            .w(px(380.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(12.0))
            .bg(palette.error_container)
            .text_color(palette.on_error_container)
            .text_size(px(13.0))
            .child(div().flex_1().child(message))
            .child(
                div()
                    .id("dismiss-error")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded(px(4.0))
                    .when(
                        self.focus_target == Some(FocusTarget::DismissError),
                        |style| style.shadow(focus_shadow(palette)),
                    )
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.error))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.error = None;
                        cx.notify();
                    }))
                    .child("×"),
            )
            .into_any_element()
    }
}

impl Render for EblaApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.normalize_focus();
        let system_dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let dark = self.settings.theme.is_dark(system_dark);
        let palette = Palette::resolve(dark);

        let viewport = window.viewport_size();
        let window_width = viewport.width.as_f32();
        let window_height = viewport.height.as_f32();
        let scale = window.scale_factor();
        let reading_height = (window_height - TAB_HEIGHT).max(1.0);
        let has_tab = self.active.is_some();
        let sidebar_visible = has_tab && self.settings.sidebar_visible;
        let sidebar_width = self.visible_sidebar_width(window_width, has_tab);
        let sidebar_drag = self.sidebar_drag;
        let reading_width = (window_width - sidebar_width).max(1.0);
        let max_column = (reading_width - 2.0 * READING_PADDING).max(1.0);
        let column_width = self.settings.column_width.clamp(1.0, max_column).max(1.0);

        let bounds = window.bounds();
        let geometry = WindowGeometry {
            x: bounds.origin.x.as_f32(),
            y: bounds.origin.y.as_f32(),
            width: bounds.size.width.as_f32(),
            height: bounds.size.height.as_f32(),
        };
        if self.state.window.is_none_or(|previous| {
            (previous.x - geometry.x).abs() > 0.5
                || (previous.y - geometry.y).abs() > 0.5
                || (previous.width - geometry.width).abs() > 0.5
                || (previous.height - geometry.height).abs() > 0.5
        }) {
            self.state.window = Some(geometry);
            self.maybe_save_state();
        }

        if has_tab {
            self.sync_active_position();
            self.ensure_active_layout(column_width, reading_height, scale, dark, cx);
            self.sync_active_position();
        } else {
            self.layout_job = None;
            self.layout_task_generation = None;
            self.search_open = false;
            self.search_matches.clear();
        }
        if has_tab && self.search_open {
            self.recompute_search(cx);
        }
        if has_tab && self.settings.sidebar_visible {
            self.follow_toc_entry();
        }

        let mut slices = Vec::new();
        let mut progress = None;
        let mut layout_loading = false;
        let active_layout_is_stale = self.layout_job.as_ref().is_some_and(|job| {
            self.active
                .and_then(|index| self.tabs.get(index))
                .is_some_and(|tab| {
                    tab.book.id == job.tab_id && tab.layout_key.as_ref() != Some(&job.key)
                })
        });
        if let Some(index) = self.active {
            if let Some(tab) = self.tabs.get_mut(index) {
                if active_layout_is_stale {
                    layout_loading = true;
                } else if let Some(layout) = tab.layout.as_mut() {
                    let percent = (layout.progress_at(self.scroll_y) * 100.0).round() as i32;
                    if layout.is_complete() {
                        progress = Some(percent);
                    }
                    match layout.visible_slices(self.scroll_y) {
                        Ok(rendered) => slices = rendered,
                        Err(error) => {
                            tab.render_error = Some(error);
                        }
                    }
                } else if tab.render_error.is_some() {
                    progress = Some(0);
                } else {
                    layout_loading = true;
                }
            }
        }
        if self.layout_job.is_some() {
            progress = None;
        }

        let progress_label = progress;
        let render_error = self
            .active
            .and_then(|index| self.tabs.get(index))
            .and_then(|tab| tab.render_error.clone());

        let mut root = div()
            .id("app-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(palette.surface)
            .text_color(palette.on_surface)
            .font_family(self.ui_font.clone())
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::open_book_action))
            .on_action(cx.listener(Self::close_tab_action))
            .on_action(cx.listener(Self::next_tab_action))
            .on_action(cx.listener(Self::prev_tab_action))
            .on_action(cx.listener(Self::toggle_settings_action))
            .on_action(cx.listener(Self::close_settings_action))
            .on_action(cx.listener(Self::toggle_sidebar_action))
            .on_action(cx.listener(Self::focus_next_action))
            .on_action(cx.listener(Self::focus_prev_action))
            .on_action(cx.listener(Self::activate_focused_action))
            .on_action(cx.listener(Self::space_pressed_action))
            .on_action(cx.listener(Self::navigate_up_action))
            .on_action(cx.listener(Self::navigate_down_action))
            .on_action(cx.listener(Self::navigate_left_action))
            .on_action(cx.listener(Self::navigate_right_action))
            .on_action(cx.listener(Self::page_down_action))
            .on_action(cx.listener(Self::page_up_action))
            .on_action(cx.listener(Self::scroll_top_action))
            .on_action(cx.listener(Self::scroll_bottom_action))
            .on_action(cx.listener(Self::move_tab_left_action))
            .on_action(cx.listener(Self::move_tab_right_action))
            .on_action(cx.listener(Self::open_search_action))
            .on_action(cx.listener(Self::close_search_action))
            .on_action(cx.listener(Self::search_next_action))
            .on_action(cx.listener(Self::search_prev_action))
            .on_action(cx.listener(Self::search_backspace_action))
            .on_action(cx.listener(Self::go_back_action))
            .on_action(cx.listener(Self::go_forward_action))
            .on_drop(cx.listener(Self::on_file_drop));

        root = root.child(self.render_top_bar(palette, progress_label, cx));
        if has_tab {
            let mut reading_row = div()
                .relative()
                .flex()
                .flex_row()
                .w(px(window_width))
                .h(px(reading_height));
            if sidebar_visible {
                reading_row =
                    reading_row.child(self.render_sidebar(
                        palette,
                        progress_label,
                        sidebar_width,
                        cx,
                    ));
            }
            reading_row = reading_row.child(self.render_reading_area(
                palette,
                column_width,
                reading_width,
                reading_height,
                slices,
                render_error,
                layout_loading,
                cx,
            ));
            if self.search_open {
                reading_row = reading_row.child(self.render_search_bar(palette, cx));
            }
            if sidebar_visible {
                if let Some(drag) = sidebar_drag {
                    let guide_x = drag.preview_width;
                    let label_left = (guide_x + 8.0).min((window_width - 96.0).max(8.0));
                    reading_row = reading_row
                        .child(
                            div()
                                .absolute()
                                .top(px(0.0))
                                .left(px((guide_x - 1.0).max(0.0)))
                                .w(px(2.0))
                                .h(px(reading_height))
                                .bg(palette.on_surface_variant),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(12.0))
                                .left(px(label_left))
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(palette.outline)
                                .bg(palette.surface_container)
                                .px(px(8.0))
                                .py(px(4.0))
                                .text_size(px(12.0))
                                .text_color(palette.on_surface)
                                .child(format!("{:.0} px", guide_x)),
                        );
                }
            }
            root = root.child(reading_row);
        } else {
            root = root.child(self.render_welcome(palette, window_width, reading_height, cx));
        }
        if self.settings_open {
            root = root.child(self.render_settings(palette, reading_height, cx));
        }
        if let Some(error) = self.error.clone() {
            root = root.child(self.render_error(palette, error, cx));
        }
        root
    }
}

#[allow(dead_code)]
impl Focusable for EblaApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl gpui::EntityInputHandler for EblaApp {
    fn text_for_range(
        &mut self,
        range: std::ops::Range<usize>,
        adjusted_range: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        // The search field's content as UTF-16 code units, matching GPUI's
        // input protocol.
        let utf16: Vec<u16> = self.search_query.encode_utf16().collect();
        let start = range.start.min(utf16.len());
        let end = range.end.min(utf16.len()).max(start);
        if let Some(adjusted_range) = adjusted_range {
            *adjusted_range = start..end;
        }
        String::from_utf16(&utf16[start..end]).ok()
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<gpui::UTF16Selection> {
        let len = self.search_query.encode_utf16().count();
        Some(gpui::UTF16Selection {
            range: len..len,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        Some(0..0)
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.search_open {
            return;
        }
        self.search_insert(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<std::ops::Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.search_open {
            return;
        }
        self.search_insert(new_text, cx);
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.search_query.encode_utf16().count())
    }
}

fn pick_ui_font(fonts: &[String]) -> SharedString {
    for candidate in [
        "Inter",
        "Cantarell",
        "Noto Sans",
        "DejaVu Sans",
        "Liberation Sans",
        "Ubuntu",
    ] {
        if fonts.iter().any(|font| font.eq_ignore_ascii_case(candidate)) {
            return SharedString::from(candidate.to_string());
        }
    }
    SharedString::from(".SystemUIFont")
}

fn shorten(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    palette: Palette,
    primary: bool,
    focused: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label = label.into();
    let background = if primary {
        palette.primary
    } else {
        palette.surface_container
    };
    let foreground = if primary {
        palette.on_primary
    } else {
        palette.on_surface
    };
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(36.0))
        .px(px(12.0))
        .rounded(px(8.0))
        .bg(background)
        .when(focused, |style| style.shadow(focus_shadow(palette)))
        .when(!primary, |style| {
            style.border_1().border_color(palette.outline)
        })
        .text_color(foreground)
        .text_size(px(14.0))
        .font_weight(if primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(palette.primary_container)
                .text_color(palette.on_primary_container)
        })
        .on_click(on_click)
        .child(label)
}

/// Top-bar Back/Forward button: muted and inert when there is no history
/// entry in that direction.
fn nav_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    palette: Palette,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label = label.into();
    let debug = label.to_string();
    div()
        .id(id)
        .debug_selector(move || debug.clone())
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(36.0))
        .px(px(10.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(palette.outline)
        .bg(palette.surface_container)
        .text_size(px(13.0))
        .text_color(if enabled {
            palette.on_surface
        } else {
            palette.on_surface_variant
        })
        .opacity(if enabled { 1.0 } else { 0.5 })
        .when(enabled, |style| {
            style.cursor_pointer().hover(|style| {
                style
                    .bg(palette.primary_container)
                    .text_color(palette.on_primary_container)
            })
        })
        .on_click(on_click)
        .child(label)
}

fn font_row(
    id: impl Into<ElementId>,
    label: String,
    selected: bool,
    focused: bool,
    palette: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let background = if selected {
        palette.primary_container
    } else {
        palette.surface
    };
    let foreground = if selected {
        palette.on_primary_container
    } else {
        palette.on_surface
    };
    div()
        .id(id)
        .w_full()
        .flex()
        .items_center()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(4.0))
        .bg(background)
        .when(focused, |style| style.shadow(focus_shadow(palette)))
        .text_color(foreground)
        .text_size(px(13.0))
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(palette.primary_container)
                .text_color(palette.on_primary_container)
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn numeric_row(
    label: &'static str,
    value: String,
    down_id: &'static str,
    up_id: &'static str,
    palette: Palette,
    focused_down: bool,
    focused_up: bool,
    down_handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    up_handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.on_surface_variant)
                .child(label),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(button(
                    down_id,
                    "−",
                    palette,
                    false,
                    focused_down,
                    down_handler,
                ))
                .child(
                    div()
                        .min_w(px(72.0))
                        .text_size(px(13.0))
                        .text_color(palette.on_surface)
                        .child(value),
                )
                .child(button(up_id, "+", palette, false, focused_up, up_handler)),
        )
}

fn focus_shadow(palette: Palette) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(0.0), palette.on_surface.into())
            .spread_radius(px(FOCUS_RING_WIDTH)),
    ]
}

/// Run the ebla desktop application.
pub fn run(cli_paths: Vec<PathBuf>, state: AppState) {
    let saved_window = state.window;
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            bind_keybindings(cx);

            let bounds = saved_window
                .map(|geometry| {
                    Bounds::new(
                        point(px(geometry.x), px(geometry.y)),
                        size(
                            px(geometry.width.max(480.0)),
                            px(geometry.height.max(360.0)),
                        ),
                    )
                })
                .unwrap_or_else(|| Bounds::centered(None, size(px(1100.0), px(820.0)), cx));

            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    app_id: Some("ebla".to_string()),
                    window_min_size: Some(size(px(480.0), px(360.0))),
                    icon: crate::icon::window_icon(),
                    ..Default::default()
                },
                move |window, cx| {
                    window.set_window_title("ebla");
                    let entity = cx.new(|cx| {
                        let mut app = EblaApp::new(cli_paths, state, cx);
                        app.install_window_observers(window, cx);
                        app
                    });
                    let weak = entity.downgrade();
                    let focus = entity.read_with(cx, |app, _| app.focus_handle.clone());
                    focus.focus(window, cx);
                    window.on_window_should_close(cx, move |_window, cx| {
                        let _ = weak.update(cx, |app, _| app.persist_now());
                        true
                    });
                    entity
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}

fn bind_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-o", OpenBook, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("ctrl-shift-pageup", MoveTabLeft, None),
        KeyBinding::new("ctrl-shift-pagedown", MoveTabRight, None),
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrev, None),
        KeyBinding::new("enter", ActivateFocused, None),
        KeyBinding::new("space", SpacePressed, None),
        KeyBinding::new("up", NavigateUp, None),
        KeyBinding::new("down", NavigateDown, None),
        KeyBinding::new("left", NavigateLeft, None),
        KeyBinding::new("right", NavigateRight, None),
        KeyBinding::new("ctrl-b", ToggleSidebar, None),
        KeyBinding::new("pagedown", ScrollPageDown, None),
        KeyBinding::new("pageup", ScrollPageUp, None),
        KeyBinding::new("home", ScrollTop, None),
        KeyBinding::new("end", ScrollBottom, None),
        KeyBinding::new("escape", CloseSettings, None),
        KeyBinding::new("ctrl-f", OpenSearch, None),
        KeyBinding::new("shift-enter", SearchPrev, None),
        KeyBinding::new("backspace", SearchBackspace, None),
        KeyBinding::new("alt-left", GoBack, None),
        KeyBinding::new("alt-right", GoForward, None),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    async fn window_with(
        cx: &mut TestAppContext,
        state: AppState,
        height: f32,
        path: Option<PathBuf>,
    ) -> (VisualTestContext, Entity<EblaApp>) {
        let app = cx.new(|cx| {
            let mut app = EblaApp::new(Vec::new(), state, cx);
            app.persist = false;
            app.settings = Settings::default();
            app
        });
        if let Some(path) = path {
            app.update(cx, |app, cx| app.open_path(path, true, cx));
        }
        let app_for_window = app.clone();
        let window = cx
            .update(|cx| {
                cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            point(px(0.0), px(0.0)),
                            size(px(1100.0), px(height)),
                        ))),
                        ..Default::default()
                    },
                    move |window, cx| {
                        let focus = app_for_window.read_with(cx, |app, _| app.focus_handle.clone());
                        focus.focus(window, cx);
                        app_for_window
                    },
                )
            })
            .await
            .unwrap();
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        app.update_in(&mut vcx, |app, window, cx| {
            app.install_window_observers(window, cx);
        });
        vcx.run_until_parked();
        (vcx, app)
    }

    #[gpui::test]
    async fn ctrl_f_opens_search_and_finds_matches(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            820.0,
            Some(fixture("sample.md")),
        )
        .await;
        assert!(!app.read_with(&vcx, |app, _| app.search_open));

        vcx.simulate_keystrokes("ctrl-f");
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.search_open));
        assert!(vcx.debug_bounds("search-bar").is_some());
        assert!(vcx.debug_bounds("search-input").is_some());

        vcx.simulate_input("link");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.search_query.clone()),
            "link"
        );
        let count = app.read_with(&vcx, |app, _| app.search_matches.len());
        assert!(count >= 1, "expected matches for 'link' in sample.md, got {count}");
        assert_eq!(app.read_with(&vcx, |app, _| app.search_index), 0);

        // Enter advances to the next match; shift-enter goes back.
        if count > 1 {
            vcx.simulate_keystrokes("enter");
            vcx.run_until_parked();
            assert_eq!(app.read_with(&vcx, |app, _| app.search_index), 1);
            vcx.simulate_keystrokes("shift-enter");
            vcx.run_until_parked();
            assert_eq!(app.read_with(&vcx, |app, _| app.search_index), 0);
        }

        // Escape closes the search bar and clears the matches.
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(!app.read_with(&vcx, |app, _| app.search_open));
        assert!(app.read_with(&vcx, |app, _| app.search_matches.is_empty()));
        assert!(vcx.debug_bounds("search-bar").is_none());
    }

    #[gpui::test]
    async fn search_scrolls_to_the_match_and_wraps(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            300.0,
            Some(fixture("sample.md")),
        )
        .await;
        vcx.simulate_keystrokes("ctrl-f");
        vcx.run_until_parked();
        // Pick a word that appears both near the top and further down.
        vcx.simulate_input("item");
        vcx.run_until_parked();
        let hits = app.read_with(&vcx, |app, _| app.search_matches.clone());
        assert!(hits.len() >= 2, "expected multiple 'item' hits: {hits:?}");
        let first_scroll = app.read_with(&vcx, |app, _| app.scroll_y);
        // Move to the last hit, then one more wraps back to the first.
        let count = hits.len();
        for _ in 1..count {
            vcx.simulate_keystrokes("enter");
            vcx.run_until_parked();
        }
        assert_eq!(app.read_with(&vcx, |app, _| app.search_index), count - 1);
        let last_scroll = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(
            last_scroll > first_scroll,
            "scrolling to later matches should move the reader down: {first_scroll} -> {last_scroll}"
        );
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert_eq!(app.read_with(&vcx, |app, _| app.search_index), 0);
        let wrapped_scroll = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(
            wrapped_scroll <= first_scroll + 1.0,
            "wrapping should return to the first match: {wrapped_scroll} vs {first_scroll}"
        );
    }

    #[gpui::test]
    async fn search_field_types_spaces_and_backspaces(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            820.0,
            Some(fixture("sample.md")),
        )
        .await;
        vcx.simulate_keystrokes("ctrl-f");
        vcx.run_until_parked();
        // "short quotation" exists in the fixture's blockquote.
        vcx.simulate_input("short");
        vcx.run_until_parked();
        let scroll_before_space = app.read_with(&vcx, |app, _| app.scroll_y);
        vcx.simulate_keystrokes("space");
        vcx.run_until_parked();
        let scroll_after_space = app.read_with(&vcx, |app, _| app.scroll_y);
        assert_eq!(
            app.read_with(&vcx, |app, _| app.search_query.clone()),
            "short "
        );
        // Space must not have scrolled the reader (a page-down step would
        // move it by ~85% of the viewport).
        assert!(
            (scroll_after_space - scroll_before_space).abs() < 1.0,
            "space in the search field must not scroll the page: {scroll_before_space} -> {scroll_after_space}"
        );
        vcx.simulate_input("quotation");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.search_query.clone()),
            "short quotation"
        );
        assert!(
            app.read_with(&vcx, |app, _| !app.search_matches.is_empty()),
            "expected matches for 'short quotation'"
        );
        vcx.simulate_keystrokes("backspace");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.search_query.clone()),
            "short quotatio"
        );
    }

    #[gpui::test]
    async fn appearance_button_opens_panel_and_escape_closes_it(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            820.0,
            Some(fixture("sample.md")),
        )
        .await;
        assert!(!app.read_with(&vcx, |app, _| app.settings_open));

        vcx.simulate_click(point(px(1080.0), px(20.0)), Modifiers::default());
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.settings_open));

        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(!app.read_with(&vcx, |app, _| app.settings_open));
    }

    #[gpui::test]
    async fn appearance_has_no_scroll_settings(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            820.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| app.toggle_settings_panel(false, cx));
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.settings_open));
        assert!(vcx.debug_bounds("natural-scroll-toggle").is_none());
        assert!(vcx.debug_bounds("reverse-scroll-toggle").is_none());
        let json = serde_json::to_string(&app.read_with(&vcx, |app, _| app.settings.clone())).unwrap();
        assert!(!json.contains("natural_scroll"));
        assert!(!json.contains("reverse_scroll"));
    }

    #[gpui::test]
    async fn wheel_scrolling_is_always_natural(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| {
            app.ensure_active_layout(720.0, 420.0, 1.0, false, cx);
        });
        cx.run_until_parked();
        let lists = app
            .read_with(&vcx, |app, _| {
                app.tabs.first().and_then(|tab| {
                    tab.book.toc.iter().position(|entry| entry.title == "Lists")
                })
            })
            .expect("Lists entry in TOC");
        app.update(&mut vcx, |app, cx| app.jump_to_toc(lists, cx));
        vcx.run_until_parked();

        let wheel = |vcx: &mut VisualTestContext, delta: f32| {
            vcx.simulate_event(gpui::ScrollEvent {
                position: point(px(700.0), px(300.0)),
                delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(delta))),
                ..Default::default()
            });
            vcx.run_until_parked();
        };

        // Natural scrolling is enforced: the wheel delta is always inverted
        // relative to the platform sign. With no setting to change, the
        // negative and positive wheel events must move the view in opposite
        // directions with equal magnitude.
        let before = app.read_with(&vcx, |app, _| app.scroll_y);
        wheel(&mut vcx, 120.0);
        let step_a = app.read_with(&vcx, |app, _| app.scroll_y) - before;
        app.update(&mut vcx, |app, cx| app.set_scroll_y(before, cx));
        vcx.run_until_parked();
        wheel(&mut vcx, -120.0);
        let step_b = app.read_with(&vcx, |app, _| app.scroll_y) - before;

        assert!(step_a.abs() > 1.0, "wheel must scroll: {step_a}");
        assert!(
            (step_a + step_b).abs() < 1.0,
            "wheel direction must invert: {step_a} vs {step_b}"
        );
    }

    fn long_markdown(dir_name: &str, sections: usize) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "ebla-{dir_name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("long.md");
        let mut source = String::new();
        for i in 0..sections {
            source.push_str(&format!("## Section {i}\n\n{}", "text ".repeat(40)));
            source.push_str("\n\n");
        }
        std::fs::write(&path, source).unwrap();
        (dir, path)
    }

    #[gpui::test]
    async fn sidebar_wheel_chains_to_reader_and_follows_current_entry(cx: &mut TestAppContext) {
        let (dir, path) = long_markdown("toc-chain", 40);
        let (mut vcx, app) = window_with(cx, AppState::default(), 420.0, Some(path)).await;
        vcx.run_until_parked();
        let pos = vcx.debug_bounds("sidebar").expect("sidebar").center();
        // Wheel over the sidebar scrolls the TOC list.
        vcx.simulate_event(gpui::ScrollEvent {
            position: pos,
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(120.0))),
            ..Default::default()
        });
        vcx.run_until_parked();
        let toc_after_one = app.read_with(&vcx, |app, _| app.toc_scroll.offset().y);
        assert!(toc_after_one < px(0.0), "sidebar wheel should scroll the TOC: {toc_after_one:?}");
        let reader_after_one = app.read_with(&vcx, |app, _| app.scroll_y);
        assert_eq!(reader_after_one, 0.0, "TOC still has room: reader stays put");

        // Scroll the TOC to its end; further wheel-down keeps going in the
        // reader instead of getting stuck.
        let toc_max = app.read_with(&vcx, |app, _| app.toc_scroll.max_offset().y);
        for _ in 0..60 {
            vcx.simulate_event(gpui::ScrollEvent {
                position: pos,
                delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(120.0))),
                ..Default::default()
            });
            vcx.run_until_parked();
        }
        let toc_end = app.read_with(&vcx, |app, _| app.toc_scroll.offset().y);
        assert_eq!(toc_end, -toc_max, "TOC should reach its end");
        let reader_after_end = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(
            reader_after_end > 100.0,
            "wheel past the TOC end should chain to the reader: {reader_after_end}"
        );

        // While the reader moves, the TOC sidebar follows the current entry:
        // after jumping far down, the selected entry's scroll position is
        // visible (offset at the bottom).
        let last_entry = app.read_with(&vcx, |app, _| app.tabs[0].book.toc.len() - 1);
        app.update(&mut vcx, |app, cx| app.jump_to_toc(last_entry, cx));
        vcx.run_until_parked();
        vcx.run_until_parked();
        let followed = app.read_with(&vcx, |app, _| app.toc_scroll.offset().y);
        assert!(
            followed < px(0.0),
            "TOC should follow the active entry: {followed:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui::test]
    async fn toc_click_still_works_under_sidebar_scroll_overlay(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| {
            app.ensure_active_layout(720.0, 420.0, 1.0, false, cx);
        });
        vcx.run_until_parked();
        let entry = app
            .read_with(&vcx, |app, _| {
                app.tabs[0]
                    .book
                    .toc
                    .iter()
                    .position(|entry| entry.title == "Code")
            })
            .unwrap();
        // Click the TOC entry via the debug bounds of the sidebar list item.
        // `debug_bounds` needs a &'static str selector; the entry index is
        // small and fixed, so leak the formatted selector for the test.
        let selector: &'static str = Box::leak(format!("toc-entry-{entry}").into_boxed_str());
        let bounds = vcx.debug_bounds(selector).expect("toc entry bounds");
        let click_pos = bounds.center();
        let before = app.read_with(&vcx, |app, _| app.scroll_y);
        vcx.simulate_click(click_pos, Modifiers::default());
        vcx.run_until_parked();
        let after = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(after > before, "clicking the TOC entry should jump: {before} -> {after}");
    }

    #[gpui::test]
    async fn back_and_forward_navigation(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| {
            app.ensure_active_layout(720.0, 420.0, 1.0, false, cx);
        });
        vcx.run_until_parked();
        let lists = app
            .read_with(&vcx, |app, _| {
                app.tabs[0]
                    .book
                    .toc
                    .iter()
                    .position(|entry| entry.title == "Lists")
            })
            .unwrap();
        let code = app
            .read_with(&vcx, |app, _| {
                app.tabs[0]
                    .book
                    .toc
                    .iter()
                    .position(|entry| entry.title == "Code")
            })
            .unwrap();
        app.update(&mut vcx, |app, cx| app.jump_to_toc(lists, cx));
        vcx.run_until_parked();
        let lists_scroll = app.read_with(&vcx, |app, _| app.scroll_y);
        app.update(&mut vcx, |app, cx| app.jump_to_toc(code, cx));
        vcx.run_until_parked();
        let code_scroll = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(code_scroll > lists_scroll);
        assert!(app.read_with(&vcx, |app, _| app.can_go_back()));
        assert!(!app.read_with(&vcx, |app, _| app.can_go_forward()));

        // Alt+Left goes back to the Lists jump.
        vcx.simulate_keystrokes("alt-left");
        vcx.run_until_parked();
        let back_scroll = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(
            (back_scroll - lists_scroll).abs() < 1.0,
            "back should return to the Lists jump: {back_scroll} vs {lists_scroll}"
        );
        assert!(app.read_with(&vcx, |app, _| app.can_go_forward()));
        // Alt+Right goes forward to Code again.
        vcx.simulate_keystrokes("alt-right");
        vcx.run_until_parked();
        let forward_scroll = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(
            (forward_scroll - code_scroll).abs() < 1.0,
            "forward should return to the Code jump: {forward_scroll} vs {code_scroll}"
        );
    }

    #[gpui::test]
    async fn dotfile_remembers_last_document_and_history(cx: &mut TestAppContext) {
        let (dir, path) = long_markdown("dotfile", 6);
        let dotfile = dir.join(".ebla");
        let (mut vcx, app) = window_with(cx, AppState::default(), 420.0, Some(path.clone())).await;
        app.update(&mut vcx, |app, _| {
            app.history_file_path = Some(dotfile.clone());
        });
        app.update(&mut vcx, |app, cx| {
            app.ensure_active_layout(720.0, 420.0, 1.0, false, cx);
        });
        vcx.run_until_parked();
        let last_entry = app.read_with(&vcx, |app, _| app.tabs[0].book.toc.len() - 1);
        app.update(&mut vcx, |app, cx| app.jump_to_toc(last_entry, cx));
        vcx.run_until_parked();
        app.update(&mut vcx, |app, _| app.persist_history_file());
        let contents = std::fs::read_to_string(&dotfile).expect("dot file written");
        assert!(contents.contains("\"last\""), "{contents}");
        assert!(contents.contains("\"entries\""), "{contents}");
        assert!(
            contents.contains(&path.canonicalize().unwrap().to_string_lossy().to_string()),
            "{contents}"
        );

        // A fresh app with no session state reopens the last document from
        // the dot file and restores the back/forward trail.
        let (mut vcx2, app2) = window_with(cx, AppState::default(), 420.0, None).await;
        app2.update(&mut vcx2, |app, _| {
            app.history_file_path = Some(dotfile.clone());
            app.persist = false;
        });
        app2.update(&mut vcx2, |app, cx| {
            let history = crate::state::load_history_file_at(&dotfile);
            app.load_history_dotfile(&history, cx);
        });
        vcx2.run_until_parked();
        assert_eq!(app2.read_with(&vcx2, |app, _| app.tabs.len()), 1);
        assert!(
            app2.read_with(&vcx2, |app, _| app.tabs[0].path_key.ends_with("long.md")),
            "the last opened document should be reopened"
        );
        assert!(
            app2.read_with(&vcx2, |app, _| app.nav_history.len() >= 2),
            "history trail should be restored from the dot file"
        );
        assert!(app2.read_with(&vcx2, |app, _| app.can_go_back()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui::test]
    async fn sidebar_and_panel_wheel_scrolling_is_natural(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| app.toggle_settings_panel(false, cx));
        vcx.run_until_parked();
        // The settings panel is a scrollable GPUI container. Natural
        // scrolling inverts the wheel delta: a negative delta (wheel toward
        // the user on typical platforms) moves the content toward the start,
        // i.e. the offset y becomes more positive (0 is the top).
        // Scroll away from the start first so a wheel-up has room to move.
        app.update(&mut vcx, |app, _| {
            app.settings_scroll.set_offset(point(px(0.0), px(-284.5)));
        });
        vcx.run_until_parked();
        let _ = app.read_with(&vcx, |app, _| app.settings_scroll.offset().y);
        vcx.simulate_event(gpui::ScrollEvent {
            position: point(px(1000.0), px(300.0)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-120.0))),
            ..Default::default()
        });
        vcx.run_until_parked();
        let natural_up = app.read_with(&vcx, |app, _| app.settings_scroll.offset().y);
        assert!(
            natural_up > px(-284.5),
            "natural wheel-up should move the view toward the start (offset y increases): -284.5 -> {natural_up:?}"
        );
        // The opposite wheel direction scrolls forward (content down).
        vcx.simulate_event(gpui::ScrollEvent {
            position: point(px(1000.0), px(300.0)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(120.0))),
            ..Default::default()
        });
        vcx.run_until_parked();
        let natural_down = app.read_with(&vcx, |app, _| app.settings_scroll.offset().y);
        assert!(
            natural_down < natural_up,
            "natural wheel-down should move the view forward (offset y decreases): {natural_up:?} -> {natural_down:?}"
        );

        // The TOC sidebar list: shrink the window so the entries overflow.
        app.update(&mut vcx, |app, cx| {
            app.settings.sidebar_visible = true;
            app.settings_open = false;
            cx.notify();
        });
        vcx.simulate_resize(size(px(700.0), px(160.0)));
        vcx.run_until_parked();
        let toc_max = app.read_with(&vcx, |app, _| app.toc_scroll.max_offset().y);
        assert!(toc_max.as_f32() > 0.0, "TOC should overflow at a short height");
        if toc_max < px(1.0).abs() {
            return;
        }
        let toc_mid = px(-(toc_max.as_f32()) / 2.0);
        app.update(&mut vcx, |app, _| app.toc_scroll.set_offset(point(px(0.0), toc_mid)));
        vcx.run_until_parked();
        let toc_pos = vcx
            .debug_bounds("sidebar")
            .expect("sidebar should be laid out")
            .center();
        vcx.simulate_event(gpui::ScrollEvent {
            position: toc_pos,
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-120.0))),
            ..Default::default()
        });
        vcx.run_until_parked();
        let toc_after = app.read_with(&vcx, |app, _| app.toc_scroll.offset().y);
        assert!(
            toc_after > toc_mid,
            "natural wheel-up in the TOC sidebar should move toward the start: {toc_mid:?} -> {toc_after:?}"
        );
    }

    #[gpui::test]
    async fn keyboard_scroll_and_toc_jump_move_the_reader(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        let initial = app.read_with(&vcx, |app, _| app.scroll_y);

        vcx.simulate_keystrokes("space");
        vcx.run_until_parked();
        let after_space = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(after_space > initial, "space did not scroll: {after_space}");

        let code = app
            .read_with(&vcx, |app, _| {
                app.tabs.first().and_then(|tab| {
                    tab.book
                        .toc
                        .iter()
                        .position(|entry| entry.title == "Code")
                })
            })
            .expect("Code entry in TOC");
        app.update(&mut vcx, |app, cx| app.jump_to_toc(code, cx));
        vcx.run_until_parked();
        let after_toc = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(
            after_toc > after_space,
            "TOC jump did not go past the space scroll: {after_space} -> {after_toc}"
        );
    }

    #[gpui::test]
    async fn user_navigation_touches_the_position_timestamp(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        let path = app.read_with(&vcx, |app, _| app.tabs[0].path_key.clone());
        assert!(
            app.read_with(&vcx, |app, _| app
                .state
                .position_updated
                .get(&path)
                .is_none()),
            "startup layout must not count as user navigation"
        );

        vcx.simulate_keystrokes("space");
        vcx.run_until_parked();
        assert!(
            app.read_with(&vcx, |app, _| app
                .state
                .position_updated
                .get(&path)
                .is_some()),
            "scrolling must timestamp the saved position"
        );
    }

    #[gpui::test]
    async fn ctrl_w_closes_the_active_tab(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            820.0,
            Some(fixture("sample.md")),
        )
        .await;
        assert_eq!(app.read_with(&vcx, |app, _| app.tabs.len()), 1);

        vcx.simulate_keystrokes("ctrl-w");
        vcx.run_until_parked();
        assert_eq!(app.read_with(&vcx, |app, _| app.tabs.len()), 0);
        assert!(app.read_with(&vcx, |app, _| app.active.is_none()));
    }

    #[gpui::test]
    async fn saved_tab_and_position_are_restored(cx: &mut TestAppContext) {
        let key = fixture("sample.md")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let position = ReadingPosition {
            chapter: 0,
            fraction: 0.5,
        };
        let mut state = AppState::default();
        state.tabs = vec![SavedTab {
            path: key.clone(),
            position: Some(position),
        }];
        state.active_tab = Some(0);
        state.positions.insert(key.clone(), position);
        state.recent = vec![key];

        let (vcx, app) = window_with(cx, state, 420.0, None).await;
        let (scroll_y, max_scroll) = app
            .read_with(&vcx, |app, _| {
                let tab = app.tabs.first()?;
                let layout = tab.layout.as_ref()?;
                Some((app.scroll_y, layout.max_scroll()))
            })
            .expect("restored tab should have a layout");
        assert!(max_scroll > 0.0);
        assert!(
            (scroll_y - max_scroll * 0.5).abs() < 2.0,
            "scroll={scroll_y}, max={max_scroll}"
        );
    }

    #[gpui::test]
    async fn appearance_changes_rebuild_the_layout(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            820.0,
            Some(fixture("sample.md")),
        )
        .await;
        let initial = app.read_with(&vcx, |app, _| {
            let key = app.tabs[0].layout_key.as_ref().unwrap();
            (key.dark, key.css.clone())
        });
        let next_theme = if initial.0 {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        app.update(&mut vcx, |app, cx| app.choose_theme(next_theme, cx));
        vcx.run_until_parked();
        let after_theme = app.read_with(&vcx, |app, _| {
            let key = app.tabs[0].layout_key.as_ref().unwrap();
            (key.dark, key.css.clone())
        });
        assert_ne!(initial.0, after_theme.0);
        assert_ne!(initial.1, after_theme.1);

        app.update(&mut vcx, |app, cx| app.adjust_font_size(1.0, cx));
        vcx.run_until_parked();
        let after_size = app.read_with(&vcx, |app, _| {
            app.tabs[0].layout_key.as_ref().unwrap().css.clone()
        });
        assert_ne!(after_theme.1, after_size);
        assert!(after_size.contains("19px"));
    }

    #[gpui::test]
    async fn resizing_the_window_reflows_the_reading_column(cx: &mut TestAppContext) {
        let (vcx, app) = window_with(
            cx,
            AppState::default(),
            820.0,
            Some(fixture("sample.md")),
        )
        .await;
        let before = app.read_with(&vcx, |app, _| {
            app.tabs[0].layout.as_ref().unwrap().viewport_width
        });
        vcx.simulate_resize(size(px(700.0), px(820.0)));
        vcx.run_until_parked();
        let after = app.read_with(&vcx, |app, _| {
            app.tabs[0].layout.as_ref().unwrap().viewport_width
        });
        assert!(after < before, "column did not reflow: {before} -> {after}");
        let expected_max = 700.0 - SIDEBAR_WIDTH_DEFAULT - 2.0 * READING_PADDING;
        assert!(
            after <= expected_max + 1.0,
            "column {after} exceeds available width {expected_max}"
        );
    }

    #[gpui::test]
    async fn epub_opens_in_the_shell(cx: &mut TestAppContext) {
        let (vcx, app) = window_with(
            cx,
            AppState::default(),
            820.0,
            Some(fixture("mini.epub")),
        )
        .await;
        let (chapters, toc_len, render_error, has_layout) = app.read_with(&vcx, |app, _| {
            let tab = &app.tabs[0];
            (
                tab.book.chapter_count(),
                tab.book.toc.len(),
                tab.render_error.clone(),
                tab.layout.is_some(),
            )
        });
        assert_eq!(chapters, 2);
        assert_eq!(toc_len, 3);
        assert_eq!(render_error, None);
        assert!(has_layout);
        assert!(
            app.read_with(&vcx, |app, _| app.brand_image.is_some()),
            "the in-app Ebla mark should be loaded"
        );
    }

    #[gpui::test]
    async fn a_toc_jump_to_an_unbuilt_chapter_is_applied_when_the_tail_arrives(
        cx: &mut TestAppContext,
    ) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            280.0,
            Some(fixture("mini.epub")),
        )
        .await;
        let entry = app
            .read_with(&vcx, |app, _| {
                app.tabs[0]
                    .book
                    .toc
                    .iter()
                    .position(|entry| entry.title == "Two")
            })
            .expect("Two in TOC");
        app.update(&mut vcx, |app, cx| {
            let tab = &mut app.tabs[0];
            let layout = tab.layout.as_mut().expect("initial layout");
            layout.chapters.pop();
            layout.heights.pop();
            layout.offsets.pop();
            layout.total_height = layout.heights[0];
            app.jump_to_toc(entry, cx);
            assert!(matches!(
                &app.pending_scroll,
                Some(PendingScroll { chapter: 1, .. })
            ));
            cx.notify();
        });
        vcx.run_until_parked();

        let (complete, chapter_count, pending, scroll_y, target, max_scroll) =
            app.read_with(&vcx, |app, _| {
                let tab = &app.tabs[0];
                let layout = tab.layout.as_ref().unwrap();
                (
                    layout.is_complete(),
                    layout.chapters.len(),
                    app.pending_scroll.is_some(),
                    app.scroll_y,
                    layout.offsets[1],
                    layout.max_scroll(),
                )
            });
        assert!(complete);
        assert_eq!(chapter_count, 2);
        assert!(!pending);
        assert!(target <= max_scroll);
        assert!(
            (scroll_y - target).abs() < 0.5,
            "scroll_y={scroll_y} target={target} max_scroll={max_scroll}"
        );
    }

    #[gpui::test]
    async fn starting_a_layout_only_queues_an_incremental_job(cx: &mut TestAppContext) {
        let app = cx.new(|cx| {
            let mut app = EblaApp::new(Vec::new(), AppState::default(), cx);
            app.persist = false;
            app.settings = Settings::default();
            app.open_path(fixture("mini.epub"), true, cx);
            app
        });
        let (job_started, layout_built) = app.update(cx, |app, cx| {
            app.ensure_active_layout(480.0, 300.0, 1.0, false, cx);
            (app.layout_job.is_some(), app.tabs[0].layout.is_some())
        });
        assert!(job_started);
        assert!(!layout_built);

        // Replacing a pending layout job must not let the old foreground task install a
        // layout after the newer settings win.
        app.update(cx, |app, cx| {
            app.ensure_active_layout(480.0, 300.0, 1.0, true, cx);
            assert!(app
                .layout_job
                .as_ref()
                .is_some_and(|job| job.key.dark));
            assert!(app.tabs[0].layout.is_none());
        });
        cx.run_until_parked();
        let (complete, job_still_running, dark) = app.read_with(cx, |app, _| {
            (
                app.tabs[0]
                    .layout
                    .as_ref()
                    .is_some_and(ReaderLayout::is_complete),
                app.layout_job.is_some(),
                app.tabs[0]
                    .layout_key
                    .as_ref()
                    .is_some_and(|key| key.dark),
            )
        });
        assert!(complete);
        assert!(!job_still_running);
        assert!(dark);
    }

    /// Manual screenshot probe using GPUI's headless GPU renderer. This does not simulate
    /// OS input; focus is set through the same custom focus model used by keyboard navigation.
    #[test]
    #[ignore = "manual screenshot probe; requires a GPU headless renderer"]
    fn headless_screenshot_probe() {
        use gpui::{AnyWindowHandle, AppContext, HeadlessAppContext};

        let mut cx = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(()),
            || gpui_platform::current_headless_renderer(),
        );
        let app = cx.new(|cx| {
            let mut app = EblaApp::new(Vec::new(), AppState::default(), cx);
            app.persist = false;
            app.settings = Settings::default();
            app
        });
        app.update(&mut cx, |app, cx| {
            app.open_path(fixture("sample.md"), true, cx);
        });
        let app_for_window = app.clone();
        let window = cx
            .open_window(
                size(px(1100.0), px(820.0)),
                move |window, cx| {
                    let focus =
                        app_for_window.read_with(cx, |app, _| app.focus_handle.clone());
                    focus.focus(window, cx);
                    app_for_window
                },
            )
            .unwrap();
        let window: AnyWindowHandle = window.into();
        let output = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".probe");
        std::fs::create_dir_all(&output).unwrap();

        // Capture before draining the layout task, if the initial frame is already present.
        cx.capture_screenshot(window)
            .unwrap()
            .save(output.join("headless-loading.png"))
            .unwrap();
        cx.run_until_parked();
        cx.capture_screenshot(window)
            .unwrap()
            .save(output.join("headless-loaded.png"))
            .unwrap();

        app.update(&mut cx, |app, cx| {
            app.set_focus(Some(FocusTarget::Appearance), cx);
            cx.notify();
        });
        cx.run_until_parked();
        cx.capture_screenshot(window)
            .unwrap()
            .save(output.join("headless-focus.png"))
            .unwrap();
    }

    #[gpui::test]
    async fn move_tab_action_reorders_tabs(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            820.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| {
            app.open_path(fixture("mini.epub"), true, cx);
        });
        vcx.run_until_parked();
        assert_eq!(app.read_with(&vcx, |app, _| app.tabs.len()), 2);
        assert_eq!(app.read_with(&vcx, |app, _| app.active), Some(1));

        vcx.dispatch_action(MoveTabLeft);
        vcx.run_until_parked();
        let titles = app.read_with(&vcx, |app, _| {
            app.tabs
                .iter()
                .map(|tab| tab.book.title.clone())
                .collect::<Vec<_>>()
        });
        assert_eq!(titles, ["Mini Book", "sample"]);
        assert_eq!(app.read_with(&vcx, |app, _| app.active), Some(0));
    }

    #[gpui::test]
    async fn wheel_scroll_events_move_the_reader(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        let lists = app
            .read_with(&vcx, |app, _| {
                app.tabs.first().and_then(|tab| {
                    tab.book
                        .toc
                        .iter()
                        .position(|entry| entry.title == "Lists")
                })
            })
            .expect("Lists entry in TOC");
        app.update(&mut vcx, |app, cx| app.jump_to_toc(lists, cx));
        vcx.run_until_parked();
        let before = app.read_with(&vcx, |app, _| app.scroll_y);
        assert!(before > 0.0);

        vcx.simulate_event(gpui::ScrollEvent {
            position: point(px(700.0), px(300.0)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(120.0))),
            ..Default::default()
        });
        let after_positive = app.read_with(&vcx, |app, _| app.scroll_y);
        if after_positive == before {
            vcx.simulate_event(gpui::ScrollEvent {
                position: point(px(700.0), px(300.0)),
                delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-120.0))),
                ..Default::default()
            });
        }
        let after = app.read_with(&vcx, |app, _| app.scroll_y);
        assert_ne!(before, after, "wheel event did not scroll the reader");
    }

    #[gpui::test]
    async fn clicking_a_checkbox_toggles_it_and_rewrites_the_source(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!(
            "ebla-checkbox-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tasks.md");
        std::fs::write(&path, "# Tasks\n\n- [ ] first\n- [x] second\n").unwrap();

        let (mut vcx, app) = window_with(cx, AppState::default(), 420.0, Some(path.clone())).await;
        app.update(&mut vcx, |app, cx| {
            app.ensure_active_layout(720.0, 420.0, 1.0, false, cx);
        });
        cx.run_until_parked();
        let (count, states) = app.read_with(&vcx, |app, _| {
            let layout = app.tabs[0].layout.as_ref().unwrap();
            (layout.chapters[0].checkbox_count(), app.tabs[0].checkbox_states.clone())
        });
        assert_eq!(count, 2);
        assert_eq!(states, vec![false, true]);

        // Drive the same update a click performs: rewrite the source, reload.
        app.update(&mut vcx, |app, cx| app.write_checkbox_toggle(0, 0, true, cx));
        cx.run_until_parked();
        cx.run_until_parked();
        let source = std::fs::read_to_string(&path).unwrap();
        assert_eq!(source, "# Tasks\n\n- [x] first\n- [x] second\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui::test]
    async fn sidebar_can_be_hidden_and_shown(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        assert!(vcx.debug_bounds("sidebar").is_some());

        vcx.simulate_keystrokes("ctrl-b");
        vcx.run_until_parked();
        assert!(!app.read_with(&vcx, |app, _| app.settings.sidebar_visible));
        assert!(vcx.debug_bounds("sidebar").is_none());

        vcx.dispatch_action(ToggleSidebar);
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.settings.sidebar_visible));
        assert!(vcx.debug_bounds("sidebar").is_some());
    }

    #[gpui::test]
    async fn hiding_the_sidebar_preserves_the_reading_position(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        vcx.simulate_resize(size(px(700.0), px(420.0)));
        vcx.run_until_parked();
        let lists = app
            .read_with(&vcx, |app, _| {
                app.tabs.first().and_then(|tab| {
                    tab.book
                        .toc
                        .iter()
                        .position(|entry| entry.title == "Lists")
                })
            })
            .expect("Lists entry in TOC");
        app.update(&mut vcx, |app, cx| app.jump_to_toc(lists, cx));
        vcx.run_until_parked();
        let before = app.read_with(&vcx, |app, _| app.tabs[0].position);
        assert!(before.fraction > 0.0);

        vcx.dispatch_action(ToggleSidebar);
        vcx.run_until_parked();
        let after = app.read_with(&vcx, |app, _| app.tabs[0].position);
        assert_eq!(before.chapter, after.chapter);
        assert!(
            (before.fraction - after.fraction).abs() < 0.01,
            "position changed: {before:?} -> {after:?}"
        );
    }

    #[gpui::test]
    async fn sidebar_width_and_resets(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;

        app.update(&mut vcx, |app, cx| app.adjust_sidebar_width(1000.0, cx));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.settings.sidebar_width),
            SIDEBAR_WIDTH_MAX
        );
        app.update(&mut vcx, |app, cx| app.adjust_sidebar_width(-1000.0, cx));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.settings.sidebar_width),
            SIDEBAR_WIDTH_MIN
        );

        app.update(&mut vcx, |app, cx| {
            app.set_sidebar_visible(false, cx);
            app.adjust_sidebar_width(40.0, cx);
        });
        app.update(&mut vcx, |app, cx| app.reset_appearance(cx));
        assert!(!app.read_with(&vcx, |app, _| app.settings.sidebar_visible));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.settings.sidebar_width),
            SIDEBAR_WIDTH_MIN + 40.0
        );

        app.update(&mut vcx, |app, cx| app.reset_sidebar(cx));
        assert!(app.read_with(&vcx, |app, _| app.settings.sidebar_visible));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.settings.sidebar_width),
            SIDEBAR_WIDTH_DEFAULT
        );
        let effective = app.read_with(&vcx, |app, _| {
            app.effective_sidebar_width(700.0)
        });
        assert_eq!(effective, SIDEBAR_WIDTH_DEFAULT);

        app.update(&mut vcx, |app, _| {
            app.settings.sidebar_width = SIDEBAR_WIDTH_MAX;
        });
        assert_eq!(
            app.read_with(&vcx, |app, _| app.effective_sidebar_width(700.0)),
            340.0
        );
        assert_eq!(
            app.read_with(&vcx, |app, _| app.visible_sidebar_width(1100.0, false)),
            0.0
        );
    }

    #[gpui::test]
    async fn dragging_the_sidebar_grip_commits_the_width(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        let handle = vcx
            .debug_bounds("sidebar-resize-handle")
            .expect("resize handle should be laid out");
        let start = handle.center();
        let moved = point(start.x + px(40.0), start.y);

        vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.sidebar_drag.is_some()));

        vcx.simulate_event(MouseMoveEvent {
            position: moved,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        });
        vcx.run_until_parked();
        let preview = app
            .read_with(&vcx, |app, _| app.sidebar_drag.map(|drag| drag.preview_width))
            .expect("drag should still be active");
        assert_eq!(preview, SIDEBAR_WIDTH_DEFAULT + 40.0);

        vcx.simulate_mouse_up(moved, MouseButton::Left, Modifiers::default());
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.sidebar_drag.is_none()));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.settings.sidebar_width),
            SIDEBAR_WIDTH_DEFAULT + 40.0
        );
    }

    #[gpui::test]
    async fn keyboard_focus_traverses_welcome_and_settings(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(cx, AppState::default(), 420.0, None).await;
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            None
        );

        vcx.simulate_keystrokes("tab");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::OpenBook)
        );
        vcx.simulate_keystrokes("tab");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::Appearance)
        );
        vcx.simulate_keystrokes("shift-tab");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::OpenBook)
        );
        vcx.simulate_keystrokes("tab");
        vcx.run_until_parked();
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.settings_open));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::Theme(ThemeMode::System))
        );

        vcx.simulate_keystrokes("tab");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::FontPicker)
        );

        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert!(!app.read_with(&vcx, |app, _| app.settings_open));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::Appearance)
        );
        vcx.simulate_keystrokes("escape");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            None
        );
    }

    #[gpui::test]
    async fn keyboard_tab_close_and_space_activation(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        vcx.simulate_keystrokes("tab");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::Tab(0))
        );
        vcx.simulate_keystrokes("tab");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::TabClose(0))
        );
        app.update(&mut vcx, |app, cx| {
            app.focus_target = Some(FocusTarget::HideSidebar);
            cx.notify();
        });
        vcx.simulate_keystrokes("space");
        vcx.run_until_parked();
        assert!(!app.read_with(&vcx, |app, _| app.settings.sidebar_visible));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::ShowContents)
        );
        vcx.simulate_keystrokes("space");
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.settings.sidebar_visible));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::HideSidebar)
        );

        app.update(&mut vcx, |app, cx| {
            app.focus_target = Some(FocusTarget::TabClose(0));
            cx.notify();
        });
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.tabs.is_empty()));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            None
        );
    }

    #[gpui::test]
    async fn arrow_keys_step_numeric_controls_and_toc_focus(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| {
            app.settings_open = true;
            app.focus_target = Some(FocusTarget::SidebarWidthUp);
            cx.notify();
        });
        vcx.simulate_keystrokes("right");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.settings.sidebar_width),
            SIDEBAR_WIDTH_DEFAULT + SIDEBAR_WIDTH_STEP
        );
        vcx.simulate_keystrokes("left");
        vcx.run_until_parked();
        assert_eq!(
            app.read_with(&vcx, |app, _| app.settings.sidebar_width),
            SIDEBAR_WIDTH_DEFAULT
        );

        app.update(&mut vcx, |app, cx| {
            app.focus_target = Some(FocusTarget::Toc);
            cx.notify();
        });
        vcx.simulate_keystrokes("down");
        vcx.run_until_parked();
        assert_eq!(app.read_with(&vcx, |app, _| app.toc_focus), 1);
        vcx.simulate_keystrokes("up");
        vcx.run_until_parked();
        assert_eq!(app.read_with(&vcx, |app, _| app.toc_focus), 0);
    }

    #[gpui::test]
    async fn keyboard_theme_and_font_list_controls(cx: &mut TestAppContext) {
        cx.update(|cx| bind_keybindings(cx));
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| {
            app.settings_open = true;
            app.focus_target = Some(FocusTarget::Theme(ThemeMode::Dark));
            cx.notify();
        });
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert_eq!(app.read_with(&vcx, |app, _| app.settings.theme), ThemeMode::Dark);

        app.update(&mut vcx, |app, cx| {
            app.focus_target = Some(FocusTarget::FontPicker);
            cx.notify();
        });
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert!(app.read_with(&vcx, |app, _| app.font_list_open));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::FontList)
        );
        vcx.simulate_keystrokes("down");
        vcx.run_until_parked();
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
        assert!(!app.read_with(&vcx, |app, _| app.font_list_open));
        assert_eq!(
            app.read_with(&vcx, |app, _| app.focus_target),
            Some(FocusTarget::FontPicker)
        );
    }

    #[gpui::test]
    async fn move_tab_preserves_active_tab_and_focus(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| {
            app.open_path(fixture("mini.epub"), true, cx);
        });
        vcx.run_until_parked();
        app.update(&mut vcx, |app, cx| {
            app.focus_target = Some(FocusTarget::Tab(0));
            cx.notify();
        });
        vcx.run_until_parked();

        app.update(&mut vcx, |app, cx| app.move_tab(0, 1, cx));
        vcx.run_until_parked();
        let (titles, active, focus_target) = app.read_with(&vcx, |app, _| {
            (
                app.tabs
                    .iter()
                    .map(|tab| tab.book.title.clone())
                    .collect::<Vec<_>>(),
                app.active,
                app.focus_target,
            )
        });
        assert_eq!(titles, ["Mini Book", "sample"]);
        assert_eq!(active, Some(0));
        assert_eq!(focus_target, Some(FocusTarget::Tab(1)));
    }

    #[gpui::test]
    async fn dragging_a_tab_reorders_it(cx: &mut TestAppContext) {
        let (mut vcx, app) = window_with(
            cx,
            AppState::default(),
            420.0,
            Some(fixture("sample.md")),
        )
        .await;
        app.update(&mut vcx, |app, cx| {
            app.open_path(fixture("mini.epub"), true, cx);
        });
        vcx.run_until_parked();
        let first = vcx
            .debug_bounds("tab-0")
            .expect("first tab should be laid out")
            .center();
        let second = vcx
            .debug_bounds("tab-1")
            .expect("second tab should be laid out")
            .center();

        vcx.simulate_mouse_move(first, None, Modifiers::default());
        vcx.simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
        vcx.run_until_parked();
        vcx.simulate_event(MouseMoveEvent {
            position: point(first.x + px(12.0), first.y),
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        });
        vcx.run_until_parked();
        vcx.simulate_event(MouseMoveEvent {
            position: second,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        });
        vcx.run_until_parked();
        vcx.simulate_mouse_up(second, MouseButton::Left, Modifiers::default());
        vcx.run_until_parked();

        let titles = app.read_with(&vcx, |app, _| {
            app.tabs
                .iter()
                .map(|tab| tab.book.title.clone())
                .collect::<Vec<_>>()
        });
        assert_eq!(titles, ["Mini Book", "sample"]);

        let second = vcx
            .debug_bounds("tab-1")
            .expect("moved tab should be laid out");
        vcx.simulate_click(second.center(), Modifiers::default());
        vcx.run_until_parked();
        assert_eq!(app.read_with(&vcx, |app, _| app.active), Some(1));
    }
}
