use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    System,
}

impl ThemeMode {
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => system_dark,
        }
    }
}

pub const SIDEBAR_WIDTH_DEFAULT: f32 = 280.0;
pub const SIDEBAR_WIDTH_MIN: f32 = 280.0;
pub const SIDEBAR_WIDTH_MAX: f32 = 480.0;
pub const SIDEBAR_WIDTH_STEP: f32 = 20.0;
pub const READING_FONT_SIZE_DEFAULT: f32 = 18.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    /// Reading font family chosen from the system. `None` uses the built-in
    /// system serif stack.
    pub font_family: Option<String>,
    pub font_size: f32,
    pub line_height: f32,
    pub column_width: f32,
    pub sidebar_visible: bool,
    pub sidebar_width: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            font_family: None,
            font_size: READING_FONT_SIZE_DEFAULT,
            line_height: 1.6,
            column_width: 720.0,
            sidebar_visible: true,
            sidebar_width: SIDEBAR_WIDTH_DEFAULT,
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        if !self.font_size.is_finite() {
            self.font_size = READING_FONT_SIZE_DEFAULT;
        }
        if !self.line_height.is_finite() {
            self.line_height = 1.6;
        }
        if !self.column_width.is_finite() {
            self.column_width = 720.0;
        }
        if !self.sidebar_width.is_finite() {
            self.sidebar_width = SIDEBAR_WIDTH_DEFAULT;
        }
        self.font_size = self.font_size.clamp(10.0, 48.0);
        self.line_height = self.line_height.clamp(1.0, 3.0);
        self.column_width = self.column_width.clamp(320.0, 1600.0);
        self.sidebar_width = self
            .sidebar_width
            .clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX);
        if self.font_family.as_deref().is_some_and(str::is_empty) {
            self.font_family = None;
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct ReadingPosition {
    pub chapter: usize,
    /// Progress inside the chapter, from 0.0 to 1.0.
    pub fraction: f32,
}

impl Default for ReadingPosition {
    fn default() -> Self {
        Self {
            chapter: 0,
            fraction: 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SavedTab {
    pub path: String,
    #[serde(default)]
    pub position: Option<ReadingPosition>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppState {
    pub tabs: Vec<SavedTab>,
    pub active_tab: Option<usize>,
    pub recent: Vec<String>,
    pub window: Option<WindowGeometry>,
    /// Last reading position for every file ever opened, keyed by path.
    pub positions: BTreeMap<String, ReadingPosition>,
    /// Per-path wall-clock timestamps for merging positions across instances.
    #[serde(default)]
    pub position_updated: BTreeMap<String, u64>,
    /// Per-path wall-clock timestamps for ordering the recent list across instances.
    #[serde(default)]
    pub recent_updated: BTreeMap<String, u64>,
}

impl AppState {
    pub const RECENT_LIMIT: usize = 8;

    pub fn note_recent(&mut self, path: &str) {
        self.note_recent_at(path, now_ms());
    }

    pub fn note_recent_at(&mut self, path: &str, at: u64) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_string());
        self.recent.truncate(Self::RECENT_LIMIT);
        self.recent_updated.insert(path.to_string(), at);
        let recent = self.recent.clone();
        self.recent_updated.retain(|kept, _| recent.contains(kept));
    }

    pub fn note_position(&mut self, path: &str, position: ReadingPosition) {
        self.note_position_at(path, position, now_ms());
    }

    pub fn note_position_at(&mut self, path: &str, position: ReadingPosition, at: u64) {
        let changed = self.positions.get(path).copied() != Some(position);
        self.positions.insert(path.to_string(), position);
        if changed {
            self.position_updated.insert(path.to_string(), at);
        }
    }

    pub fn touch_position(&mut self, path: &str) {
        self.position_updated.insert(path.to_string(), now_ms());
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SessionState {
    pub updated_at: u64,
    pub tabs: Vec<SavedTab>,
    pub active_tab: Option<usize>,
    pub window: Option<WindowGeometry>,
}

/// Persistent navigation history stored in the `~/.ebla` dot file: the
/// back/forward trail (entries in visit order and the index of the current
/// entry) plus the last opened document so the app can reopen it on launch
/// even when the session state is missing.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HistoryFile {
    pub last: Option<SavedTab>,
    pub entries: Vec<SavedTab>,
    pub index: Option<usize>,
}

impl HistoryFile {
    pub fn sanitize(&mut self) {
        self.entries.retain(|entry| !entry.path.is_empty());
        if self.entries.is_empty() {
            self.index = None;
        } else {
            let index = self.index.unwrap_or(0).min(self.entries.len() - 1);
            self.index = Some(index);
        }
    }
}

/// Path of the ebla dot file in the user's home directory (`~/.ebla`).
///
/// Unit tests override `EblaApp::history_file_path` with a temp path instead
/// of touching the user's real home directory.
pub fn dotfile_path() -> Option<PathBuf> {
    #[cfg(test)]
    {
        return None;
    }
    #[cfg(not(test))]
    {
        let home = std::env::var_os("HOME")?;
        if home.is_empty() {
            return None;
        }
        Some(PathBuf::from(home).join(".ebla"))
    }
}

pub fn load_history_file_at(path: &Path) -> HistoryFile {
    let mut history: HistoryFile = read_json(path).unwrap_or_default();
    history.sanitize();
    history
}

pub fn load_history_file() -> HistoryFile {
    dotfile_path()
        .map(|path| load_history_file_at(&path))
        .unwrap_or_default()
}

pub fn save_history_file_at(path: &Path, history: &HistoryFile) -> io::Result<()> {
    let json = serde_json::to_string_pretty(history).map_err(io::Error::other)?;
    write_atomic(path, json.as_bytes())
}

pub fn save_history_file(history: &HistoryFile) -> io::Result<()> {
    let Some(path) = dotfile_path() else {
        return Ok(());
    };
    save_history_file_at(&path, history)
}

const SESSION_RETAIN: usize = 32;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn new_instance_id() -> String {
    format!(
        "{:x}-{:x}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

fn xdg_dir(env: &str, fallback: &str) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(env) {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir).join("ebla"));
        }
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(fallback).join("ebla"))
}

pub fn config_dir() -> Option<PathBuf> {
    xdg_dir("XDG_CONFIG_HOME", ".config")
}

pub fn state_dir() -> Option<PathBuf> {
    xdg_dir("XDG_STATE_HOME", ".local/state")
}

fn settings_path() -> Option<PathBuf> {
    Some(config_dir()?.join("settings.json"))
}

fn settings_path_in(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

fn state_path_in(dir: &Path) -> PathBuf {
    dir.join("state.json")
}

fn sessions_dir_in(dir: &Path) -> PathBuf {
    dir.join("sessions")
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
}

pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?
        .to_string_lossy();
    let temp = parent.join(format!(
        ".{name}.ebla-{}-{}.tmp",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let result = (|| {
        fs::write(&temp, contents)?;
        if let Ok(metadata) = fs::metadata(path) {
            let _ = fs::set_permissions(&temp, metadata.permissions());
        }
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn with_file_lock<T>(
    path: &Path,
    action: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    fs::create_dir_all(parent)?;
    let lock_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(path.with_extension("lock"))?;
    lock_file.lock()?;
    action()
}

fn load_settings_at(path: &Path) -> Settings {
    let mut settings = read_json::<Settings>(path).unwrap_or_default();
    settings.sanitize();
    settings
}

pub fn load_settings() -> Settings {
    let Some(path) = settings_path() else {
        return Settings::default();
    };
    load_settings_at(&path)
}

fn save_settings_merged_at(
    path: &Path,
    updated: &Settings,
    baseline: &Settings,
) -> io::Result<()> {
    with_file_lock(path, || {
        let mut merged = load_settings_at(path);
        let mut changed = false;
        if updated.theme != baseline.theme {
            merged.theme = updated.theme;
            changed = true;
        }
        if updated.font_family != baseline.font_family {
            merged.font_family = updated.font_family.clone();
            changed = true;
        }
        if updated.font_size != baseline.font_size {
            merged.font_size = updated.font_size;
            changed = true;
        }
        if updated.line_height != baseline.line_height {
            merged.line_height = updated.line_height;
            changed = true;
        }
        if updated.column_width != baseline.column_width {
            merged.column_width = updated.column_width;
            changed = true;
        }
        if updated.sidebar_visible != baseline.sidebar_visible {
            merged.sidebar_visible = updated.sidebar_visible;
            changed = true;
        }
        if updated.sidebar_width != baseline.sidebar_width {
            merged.sidebar_width = updated.sidebar_width;
            changed = true;
        }
        if !changed {
            return Ok(());
        }
        merged.sanitize();
        let json = serde_json::to_string_pretty(&merged).map_err(io::Error::other)?;
        write_atomic(path, json.as_bytes())
    })
}

pub fn save_settings_merged(updated: &Settings, baseline: &Settings) -> io::Result<()> {
    let Some(dir) = config_dir() else {
        return Ok(());
    };
    save_settings_merged_at(&settings_path_in(&dir), updated, baseline)
}

fn load_shared_state_at(path: &Path) -> AppState {
    read_json::<AppState>(path).unwrap_or_default()
}

fn load_state_in(dir: &Path) -> AppState {
    let mut state = load_shared_state_at(&state_path_in(dir));
    let sessions = sessions_dir_in(dir);
    if let Some(session) = load_latest_session_at(&sessions) {
        state.tabs = session.tabs;
        state.active_tab = session.active_tab;
        state.window = session.window;
    }
    prune_sessions_at(&sessions);
    state
}

pub fn load_state() -> AppState {
    state_dir()
        .map(|dir| load_state_in(&dir))
        .unwrap_or_default()
}

fn recent_timestamp(state: &AppState, index: usize, path: &str) -> u64 {
    state.recent_updated.get(path).copied().unwrap_or_else(|| {
        (state.recent.len().saturating_sub(index)) as u64
    })
}

fn merge_positions(next: &mut AppState, local: &AppState) {
    for (path, position) in &local.positions {
        let local_timestamp = local.position_updated.get(path).copied().unwrap_or(0);
        if next.positions.get(path).is_none() {
            next.positions.insert(path.clone(), *position);
            next.position_updated.insert(path.clone(), local_timestamp);
            continue;
        }
        let stored_timestamp = next.position_updated.get(path).copied().unwrap_or(0);
        if local_timestamp > stored_timestamp {
            next.positions.insert(path.clone(), *position);
            next.position_updated.insert(path.clone(), local_timestamp);
        }
    }
}

fn merge_recent(next: &mut AppState, local: &AppState) {
    let mut candidates: BTreeMap<String, (u64, usize, usize)> = BTreeMap::new();
    for (index, path) in next.recent.iter().enumerate() {
        let entry = candidates
            .entry(path.clone())
            .or_insert((0, usize::MAX, usize::MAX));
        entry.0 = entry.0.max(recent_timestamp(next, index, path));
        entry.2 = entry.2.min(index);
    }
    for (index, path) in local.recent.iter().enumerate() {
        let entry = candidates
            .entry(path.clone())
            .or_insert((0, usize::MAX, usize::MAX));
        entry.0 = entry.0.max(recent_timestamp(local, index, path));
        entry.1 = entry.1.min(index);
    }
    let mut entries: Vec<(String, u64, usize, usize)> = candidates
        .into_iter()
        .map(|(path, (timestamp, local_rank, stored_rank))| {
            (path, timestamp, local_rank, stored_rank)
        })
        .collect();
    entries.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.2.min(a.3).cmp(&b.2.min(b.3)))
            .then_with(|| a.0.cmp(&b.0))
    });
    entries.truncate(AppState::RECENT_LIMIT);
    next.recent = entries.iter().map(|entry| entry.0.clone()).collect();
    next.recent_updated = entries
        .into_iter()
        .map(|(path, timestamp, _, _)| (path, timestamp))
        .collect();
}

fn save_state_merged_at(path: &Path, local: &AppState) -> io::Result<()> {
    with_file_lock(path, || {
        let mut merged = load_shared_state_at(path);
        merge_positions(&mut merged, local);
        merge_recent(&mut merged, local);
        let json = serde_json::to_string_pretty(&merged).map_err(io::Error::other)?;
        write_atomic(path, json.as_bytes())
    })
}

pub fn save_state_merged(state: &AppState) -> io::Result<()> {
    let Some(dir) = state_dir() else {
        return Ok(());
    };
    save_state_merged_at(&state_path_in(&dir), state)
}

fn save_session_at(dir: &Path, instance_id: &str, session: &SessionState) -> io::Result<()> {
    if instance_id.is_empty()
        || !instance_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid session id",
        ));
    }
    let json = serde_json::to_string_pretty(session).map_err(io::Error::other)?;
    write_atomic(&dir.join(format!("{instance_id}.json")), json.as_bytes())
}

pub fn save_session(instance_id: &str, state: &AppState) -> io::Result<()> {
    let Some(dir) = state_dir() else {
        return Ok(());
    };
    let session = SessionState {
        updated_at: now_ms(),
        tabs: state.tabs.clone(),
        active_tab: state.active_tab,
        window: state.window,
    };
    save_session_at(&sessions_dir_in(&dir), instance_id, &session)
}

struct StoredSession {
    updated_at: u64,
    state: SessionState,
    path: PathBuf,
}

fn read_sessions(dir: &Path) -> Vec<StoredSession> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut sessions = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        let Some(state) = read_json::<SessionState>(&path) else {
            continue;
        };
        sessions.push(StoredSession {
            updated_at: state.updated_at,
            state,
            path,
        });
    }
    sessions.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.path.cmp(&a.path))
    });
    sessions
}

fn load_latest_session_at(dir: &Path) -> Option<SessionState> {
    read_sessions(dir).into_iter().next().map(|session| session.state)
}

fn prune_sessions_at(dir: &Path) {
    for session in read_sessions(dir).into_iter().skip(SESSION_RETAIN) {
        let _ = fs::remove_file(session.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_clamps_invalid_values() {
        let mut s = Settings {
            font_size: f32::NAN,
            line_height: 0.1,
            column_width: 5000.0,
            sidebar_width: f32::NAN,
            font_family: Some(String::new()),
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!(s.font_size, 18.0);
        assert_eq!(s.line_height, 1.0);
        assert_eq!(s.column_width, 1600.0);
        assert_eq!(s.sidebar_width, SIDEBAR_WIDTH_DEFAULT);
        assert_eq!(s.font_family, None);
    }

    #[test]
    fn old_settings_files_get_sidebar_defaults() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(settings.sidebar_visible);
        assert_eq!(settings.sidebar_width, SIDEBAR_WIDTH_DEFAULT);
    }

    #[test]
    fn old_scroll_settings_are_ignored_on_load() {
        // Older builds wrote reverse_scroll/natural_scroll; loading must skip
        // them without error (and they must not be written back).
        let mut value = serde_json::to_value(Settings::default()).unwrap();
        value["reverse_scroll"] = serde_json::Value::Bool(true);
        value["natural_scroll"] = serde_json::Value::Bool(true);
        let settings: Settings = serde_json::from_value(value).unwrap();
        let json = serde_json::to_string(&settings).unwrap();
        assert!(!json.contains("reverse_scroll"));
        assert!(!json.contains("natural_scroll"));
    }

    #[test]
    fn history_file_round_trips_and_sanitizes() {
        let dir = temp_dir("history-file");
        let path = dir.join(".ebla");
        let entry = |path: &str, fraction: f32| SavedTab {
            path: path.to_string(),
            position: Some(ReadingPosition {
                chapter: 0,
                fraction,
            }),
        };
        let history = HistoryFile {
            last: Some(entry("/books/last.md", 0.4)),
            entries: vec![entry("/books/a.md", 0.0), entry("/books/last.md", 0.4)],
            index: Some(5),
        };
        save_history_file_at(&path, &history).unwrap();
        let loaded = load_history_file_at(&path);
        assert_eq!(loaded.last.as_ref().unwrap().path, "/books/last.md");
        assert_eq!(loaded.entries.len(), 2);
        assert_eq!(loaded.index, Some(1), "out-of-range index clamps to the last entry");

        // Entries without paths are dropped and an empty trail has no index.
        let mut bad = HistoryFile {
            last: None,
            entries: vec![entry("", 0.0)],
            index: Some(3),
        };
        bad.sanitize();
        assert!(bad.entries.is_empty());
        assert_eq!(bad.index, None);
        assert!(load_history_file_at(&dir.join("missing")).entries.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_replaces_contents_and_preserves_permissions() {
        let dir = temp_dir("write-atomic");
        let path = dir.join("book.md");
        fs::write(&path, "old").unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            permissions.set_mode(0o640);
        }
        fs::set_permissions(&path, permissions).unwrap();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
        }
        // No stray temp files are left behind.
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidebar_settings_round_trip() {
        let settings = Settings {
            sidebar_visible: false,
            sidebar_width: 360.0,
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let restored: Settings = serde_json::from_str(&json).unwrap();
        assert!(!restored.sidebar_visible);
        assert_eq!(restored.sidebar_width, 360.0);
    }

    #[test]
    fn recent_files_are_moved_to_front_and_capped() {
        let mut state = AppState::default();
        for i in 0..12 {
            state.note_recent(&format!("/books/{i}.epub"));
        }
        assert_eq!(state.recent.len(), AppState::RECENT_LIMIT);
        assert_eq!(state.recent[0], "/books/11.epub");
        state.note_recent("/books/5.epub");
        assert_eq!(state.recent[0], "/books/5.epub");
        assert_eq!(state.recent.iter().filter(|p| *p == "/books/5.epub").count(), 1);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ebla-state-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock is after the Unix epoch")
                .as_nanos()
        ));
        fs::create_dir_all(&dir).expect("create temp directory");
        dir
    }

    fn saved_tab(path: &str) -> SavedTab {
        SavedTab {
            path: path.to_string(),
            position: Some(ReadingPosition {
                chapter: 2,
                fraction: 0.5,
            }),
        }
    }

    fn window_geometry() -> WindowGeometry {
        WindowGeometry {
            x: 10.0,
            y: 20.0,
            width: 900.0,
            height: 700.0,
        }
    }

    #[test]
    fn settings_saves_merge_fields_from_two_instances() {
        let dir = temp_dir("settings-merge");
        let path = settings_path_in(&dir);
        let baseline = Settings::default();

        let mut first = baseline.clone();
        first.theme = ThemeMode::Dark;
        first.font_size = 22.0;
        save_settings_merged_at(&path, &first, &baseline).unwrap();

        let mut second = baseline.clone();
        second.sidebar_visible = false;
        second.sidebar_width = 360.0;
        save_settings_merged_at(&path, &second, &baseline).unwrap();

        let merged = load_settings_at(&path);
        assert_eq!(merged.theme, ThemeMode::Dark);
        assert_eq!(merged.font_size, 22.0);
        assert!(!merged.sidebar_visible);
        assert_eq!(merged.sidebar_width, 360.0);

        let mut first_again = first.clone();
        first_again.line_height = 1.8;
        save_settings_merged_at(&path, &first_again, &first).unwrap();
        let merged = load_settings_at(&path);
        assert_eq!(merged.line_height, 1.8);
        assert!(!merged.sidebar_visible);
        assert_eq!(merged.sidebar_width, 360.0);

        let mut same_field = baseline.clone();
        same_field.theme = ThemeMode::Light;
        save_settings_merged_at(&path, &same_field, &baseline).unwrap();
        assert_eq!(load_settings_at(&path).theme, ThemeMode::Light);
        assert_eq!(load_settings_at(&path).font_size, 22.0);
        assert_eq!(load_settings_at(&path).line_height, 1.8);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn shared_state_merges_positions_and_recent_files() {
        let dir = temp_dir("state-merge");
        let path = state_path_in(&dir);
        let position_a = ReadingPosition {
            chapter: 1,
            fraction: 0.25,
        };
        let position_a_new = ReadingPosition {
            chapter: 4,
            fraction: 0.75,
        };
        let position_b = ReadingPosition {
            chapter: 2,
            fraction: 0.5,
        };
        let position_c = ReadingPosition {
            chapter: 3,
            fraction: 0.35,
        };
        let position_c_stale = ReadingPosition {
            chapter: 0,
            fraction: 0.0,
        };

        let mut first = AppState::default();
        first.positions.insert("book-a".into(), position_a);
        first.position_updated.insert("book-a".into(), 100);
        first.positions.insert("book-c".into(), position_c);
        first.position_updated.insert("book-c".into(), 200);
        first.recent = vec!["book-a".into(), "book-c".into()];
        first.recent_updated.insert("book-a".into(), 300);
        first.recent_updated.insert("book-c".into(), 200);
        save_state_merged_at(&path, &first).unwrap();

        let mut second = AppState::default();
        second
            .positions
            .insert("book-a".into(), position_a_new);
        second.position_updated.insert("book-a".into(), 150);
        second.positions.insert("book-b".into(), position_b);
        second.position_updated.insert("book-b".into(), 250);
        second.positions.insert("book-c".into(), position_c_stale);
        second.position_updated.insert("book-c".into(), 50);
        second.recent = vec!["book-b".into(), "book-c".into()];
        second.recent_updated.insert("book-b".into(), 250);
        second.recent_updated.insert("book-c".into(), 100);
        save_state_merged_at(&path, &second).unwrap();

        let merged = load_shared_state_at(&path);
        assert_eq!(merged.positions["book-a"], position_a_new);
        assert_eq!(merged.positions["book-b"], position_b);
        assert_eq!(merged.positions["book-c"], position_c);
        assert_eq!(merged.position_updated["book-a"], 150);
        assert_eq!(merged.recent, ["book-a", "book-b", "book-c"]);
        assert_eq!(merged.recent_updated["book-a"], 300);
        assert_eq!(merged.recent_updated["book-c"], 200);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_recent_lists_merge_without_losing_entries() {
        let dir = temp_dir("legacy-recent");
        let path = state_path_in(&dir);

        let mut disk = AppState::default();
        disk.recent = vec!["old-a".into(), "old-b".into()];
        save_state_merged_at(&path, &disk).unwrap();

        let mut local = AppState::default();
        local.recent = vec!["new".into(), "old-a".into()];
        local.recent_updated.insert("new".into(), 1_000_000);
        save_state_merged_at(&path, &local).unwrap();

        let merged = load_shared_state_at(&path);
        assert_eq!(merged.recent, ["new", "old-a", "old-b"]);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn touching_a_position_timestamps_only_changes() {
        let mut state = AppState::default();
        let first = ReadingPosition {
            chapter: 1,
            fraction: 0.1,
        };
        let second = ReadingPosition {
            chapter: 2,
            fraction: 0.2,
        };
        state.note_position_at("book", first, 10);
        assert_eq!(state.position_updated["book"], 10);
        state.note_position_at("book", first, 20);
        assert_eq!(state.position_updated["book"], 10);
        state.note_position_at("book", second, 30);
        assert_eq!(state.position_updated["book"], 30);
        assert_eq!(state.positions["book"], second);
    }

    #[test]
    fn sessions_are_per_instance_and_newest_is_latest() {
        let dir = temp_dir("sessions");
        let sessions = sessions_dir_in(&dir);
        let first = SessionState {
            updated_at: 10,
            tabs: vec![saved_tab("first.md")],
            active_tab: Some(0),
            window: Some(window_geometry()),
        };
        let second = SessionState {
            updated_at: 20,
            tabs: vec![saved_tab("second.md")],
            active_tab: None,
            window: None,
        };
        save_session_at(&sessions, "instance-a", &first).unwrap();
        save_session_at(&sessions, "instance-b", &second).unwrap();
        assert!(sessions.join("instance-a.json").is_file());
        assert!(sessions.join("instance-b.json").is_file());

        let latest = load_latest_session_at(&sessions).unwrap();
        assert_eq!(latest.updated_at, 20);
        assert_eq!(latest.tabs[0].path, "second.md");
        assert!(save_session_at(&sessions, "../escape", &first).is_err());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn old_sessions_are_pruned() {
        let dir = temp_dir("sessions-prune");
        let sessions = sessions_dir_in(&dir);
        for index in 0..(SESSION_RETAIN + 2) {
            let session = SessionState {
                updated_at: index as u64,
                tabs: Vec::new(),
                active_tab: None,
                window: None,
            };
            save_session_at(&sessions, &format!("s{index}"), &session).unwrap();
        }
        prune_sessions_at(&sessions);
        let remaining = read_sessions(&sessions);
        assert_eq!(remaining.len(), SESSION_RETAIN);
        assert_eq!(remaining[0].updated_at, (SESSION_RETAIN + 1) as u64);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn state_restores_latest_session_and_keeps_shared_totals() {
        let dir = temp_dir("load-state");
        let mut legacy = AppState::default();
        legacy.tabs = vec![saved_tab("legacy.md")];
        legacy.active_tab = Some(0);
        legacy.window = Some(window_geometry());
        legacy.recent = vec!["legacy.md".into()];
        legacy.recent_updated.insert("legacy.md".into(), 1);
        legacy.positions.insert(
            "legacy.md".into(),
            ReadingPosition {
                chapter: 1,
                fraction: 0.1,
            },
        );
        legacy.position_updated.insert("legacy.md".into(), 1);
        fs::write(
            state_path_in(&dir),
            serde_json::to_string_pretty(&legacy).unwrap(),
        )
        .unwrap();

        let loaded = load_state_in(&dir);
        assert_eq!(loaded.tabs[0].path, "legacy.md");

        let session = SessionState {
            updated_at: 100,
            tabs: vec![saved_tab("session.md")],
            active_tab: Some(0),
            window: Some(window_geometry()),
        };
        save_session_at(&sessions_dir_in(&dir), "instance-a", &session).unwrap();
        let loaded = load_state_in(&dir);
        assert_eq!(loaded.tabs[0].path, "session.md");
        assert_eq!(loaded.recent, ["legacy.md"]);
        assert_eq!(loaded.positions["legacy.md"].chapter, 1);

        let _ = fs::remove_dir_all(dir);
    }
}
