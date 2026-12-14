//! Private presentation state for the Rust app. Restoring this file never starts
//! a process, sends a prompt, or repeats a domain action.
use crate::ImageAttachment;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const VERSION: u32 = 1;
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_VIEWS: usize = 128;
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceView {
    pub version: u32,
    pub windows: Vec<SavedWindow>,
    pub tabs: Vec<SavedTab>,
    pub active_tab: usize,
    /// How many tabs after the Hub are pinned: they come first, in this order.
    #[serde(default)]
    pub pinned_tabs: usize,
    pub camera: Option<SavedCamera>,
    pub native_size: [f64; 2],
    pub party_collapsed: Vec<String>,
}
impl Default for WorkspaceView {
    fn default() -> Self {
        Self {
            version: VERSION,
            windows: vec![],
            tabs: vec![SavedTab::Hub],
            active_tab: 0,
            pinned_tabs: 0,
            camera: None,
            native_size: [1180., 860.],
            party_collapsed: vec![],
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedCamera {
    pub center_x: f64,
    pub center_y: f64,
    pub zoom: f64,
    #[serde(default)]
    pub auto_fit: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedWindow {
    pub content: SavedContent,
    pub bounds: Rect,
    #[serde(default)]
    pub folded: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SavedContent {
    Chat {
        session: SavedSession,
    },
    Panel {
        id: String,
    },
    Quest {
        id: String,
    },
    #[serde(other)]
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SavedTab {
    Hub,
    Terminal {
        address: String,
        created_ms: u64,
    },
    Chat {
        session: SavedSession,
        #[serde(default)]
        terminal: bool,
    },
    Archive,
    /// A panel that fills a tab (the Dispatch Hall, The Machine), by the panel's id.
    Panel {
        panel: String,
    },
    #[serde(other)]
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedSession {
    pub terminal: String,
    pub spawn: String,
    #[serde(default)]
    pub draft: String,
    #[serde(default)]
    pub selection: Option<SavedSelection>,
    #[serde(default)]
    pub attachments: Vec<ImageAttachment>,
    #[serde(default)]
    pub terminal_open: bool,
    /// Messages waiting to be sent when the waifu is at rest, oldest first: they outlast the chat and the app.
    #[serde(default)]
    pub queue: Vec<QueuedMessage>,
    /// The user stopped the waifu, or a queued message failed: the queue waits until the user goes on.
    #[serde(default)]
    pub queue_paused: bool,
}
/// A message in a chat's queue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedMessage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine_run: Option<String>,
    pub text: String,
    #[serde(default)]
    pub attachments: Vec<ImageAttachment>,
    /// A prompt that came from Telegram: its answer goes back on this route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telegram: Option<TelegramPrompt>,
}
/// Where a queued Telegram prompt came from, and for which session it was written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramPrompt {
    pub route: crate::telegram::Route,
    /// The session it was written for: it is never sent to another one.
    pub spawn: String,
    pub queued_ms: u64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedSelection {
    pub start: usize,
    pub end: usize,
    pub reversed: bool,
}
impl SavedSession {
    pub fn matches(&self, terminal: &str, spawn: &str) -> bool {
        self.terminal == terminal && !self.spawn.is_empty() && self.spawn == spawn
    }
    fn valid(&self) -> bool {
        !self.terminal.is_empty() && !self.spawn.is_empty() && self.terminal.len() <= 4096 && self.spawn.len() <= 4096
    }
}
impl WorkspaceView {
    /// Reject unsafe geometry and stale schema versions; retain the active tab's
    /// identity when unknown/duplicate entries are removed.
    pub fn normalize(&mut self) -> Result<(), String> {
        if self.version != VERSION {
            return Err(format!("Unsupported saved view version {}", self.version));
        }
        if self.tabs.len() > MAX_VIEWS || self.windows.len() > MAX_VIEWS {
            return Err("Saved view contains too many windows or tabs".into());
        }
        if self.camera.as_ref().is_some_and(|c| {
            !c.center_x.is_finite()
                || !c.center_y.is_finite()
                || !c.zoom.is_finite()
                || c.zoom < 0.18
                || c.zoom > 2.
                || c.center_x.abs() > 1e7
                || c.center_y.abs() > 1e7
        }) {
            self.camera = None;
        }
        for (n, default) in self.native_size.iter_mut().zip([1180., 860.]) {
            if !n.is_finite() || *n < 300. || *n > 16384. {
                *n = default;
            }
        }
        let selected = self.tabs.get(self.active_tab).cloned();
        let mut sessions = HashSet::new();
        let mut archive = false;
        let mut panels = HashSet::new();
        let mut tabs = vec![SavedTab::Hub];
        let was_pinned = std::mem::take(&mut self.pinned_tabs);
        for (at, t) in std::mem::take(&mut self.tabs).into_iter().enumerate() {
            let keep = match &t {
                SavedTab::Chat { session, .. } => session.valid() && sessions.insert(session.terminal.clone()),
                SavedTab::Archive => !std::mem::replace(&mut archive, true),
                // One tab for a panel; whether the panel may fill a tab at all is the app's to say.
                SavedTab::Panel { panel } => !panel.is_empty() && panel.len() < 64 && panels.insert(panel.clone()),
                SavedTab::Terminal { address, .. } => !address.is_empty() && address.len() < 256 && sessions.insert(address.clone()),
                _ => false,
            };
            if keep {
                tabs.push(t);
                // A pinned tab that is kept stays pinned; one that is dropped leaves the others in front.
                if (1..=was_pinned).contains(&at) {
                    self.pinned_tabs += 1;
                }
            }
        }
        self.active_tab = selected.and_then(|s| tabs.iter().position(|t| *t == s)).unwrap_or(0);
        self.tabs = tabs;
        let mut ids = HashSet::new();
        self.windows.retain(|w| {
            let b = w.bounds;
            if ![b.x, b.y, b.w, b.h].iter().all(|n| n.is_finite()) || b.w <= 0. || b.h <= 0. || b.x.abs() > 1e7 || b.y.abs() > 1e7 {
                return false;
            }
            match &w.content {
                SavedContent::Chat { session } => session.valid() && sessions.insert(session.terminal.clone()),
                SavedContent::Panel { id } => !id.is_empty() && id.len() < 256 && id != "inn" && ids.insert(format!("panel:{id}")),
                SavedContent::Quest { id } => !id.is_empty() && id.len() < 4096 && ids.insert(format!("quest:{id}")),
                SavedContent::Unknown => false,
            }
        });
        self.party_collapsed.truncate(1024);
        Ok(())
    }
}
pub fn path(home: &Path) -> PathBuf {
    home.join("workspace-view.json")
}
pub fn read(home: &Path) -> Result<Option<WorkspaceView>, String> {
    let path = path(home);
    match fs::metadata(&path) {
        Ok(m) if m.len() > MAX_BYTES => return Err("Saved view is too large".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        _ => {}
    }
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    let mut state: WorkspaceView = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    state.normalize()?;
    Ok(Some(state))
}
pub fn write(home: &Path, state: &WorkspaceView) -> io::Result<()> {
    let mut state = state.clone();
    state.normalize().map_err(io::Error::other)?;
    let bytes = serde_json::to_vec_pretty(&state).map_err(io::Error::other)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("Saved view is too large"));
    }
    fs::create_dir_all(home)?;
    let dest = path(home);
    let tmp = dest.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, dest)
}
/// Serializes background saves with the final quit save. A queued, older save
/// can never overwrite a newer snapshot that finished first.
pub struct Writer {
    home: PathBuf,
    revision: u64,
}
impl Writer {
    pub fn new(home: PathBuf) -> Self {
        Self { home, revision: 0 }
    }
    pub fn save(&mut self, revision: u64, state: &WorkspaceView) -> io::Result<()> {
        if revision <= self.revision {
            return Ok(());
        }
        write(&self.home, state)?;
        self.revision = revision;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn session() -> SavedSession {
        SavedSession {
            terminal: "t1".into(),
            spawn: "session-1".into(),
            draft: "Unsent\nmessage".into(),
            selection: Some(SavedSelection { start: 7, end: 14, reversed: true }),
            attachments: vec![],
            terminal_open: true,
            queue: vec![],
            queue_paused: false,
        }
    }
    #[test]
    fn a_queue_is_kept_with_its_session_and_older_drafts_read_without_one() {
        let mut saved = session();
        let route = crate::telegram::Route {
            channel: crate::telegram::Channel::Telegram,
            account: 7,
            message: 99,
            target: crate::telegram::Target {
                terminal: "t1".into(),
                spawn: "session-1".into(),
                project: "/p".into(),
                label: "Paul · p".into(),
                state: "idle".into(),
            },
        };
        let telegram = Some(TelegramPrompt { route, spawn: "session-1".into(), queued_ms: 5 });
        saved.queue = vec![
            QueuedMessage { text: "Then run the tests".into(), attachments: vec![], routine_run: None, telegram: None },
            QueuedMessage { text: "From the phone".into(), attachments: vec![], routine_run: None, telegram },
        ];
        saved.queue_paused = true;
        let back: SavedSession = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(back, saved);
        let older: SavedSession = serde_json::from_str(r#"{"terminal":"t1","spawn":"s1","draft":"hi"}"#).unwrap();
        assert!(older.queue.is_empty() && !older.queue_paused);
    }
    #[test]
    fn shell_tabs_roundtrip_without_losing_identity_or_active_tab() {
        let shell = SavedTab::Terminal { address: "t-shell".into(), created_ms: 42 };
        let view = WorkspaceView { tabs: vec![SavedTab::Hub, shell.clone(), shell.clone()], active_tab: 2, ..WorkspaceView::default() };
        let mut saved: WorkspaceView = serde_json::from_str(&serde_json::to_string(&view).unwrap()).unwrap();
        saved.normalize().unwrap();
        assert_eq!(saved.tabs, vec![SavedTab::Hub, shell]);
        assert_eq!(saved.active_tab, 1);
    }

    #[test]
    fn pinned_tabs_stay_pinned_when_others_are_dropped() {
        let shell = |n: &str| SavedTab::Terminal { address: n.into(), created_ms: 1 };
        let mut v = WorkspaceView {
            tabs: vec![SavedTab::Hub, shell("a"), SavedTab::Unknown, shell("b"), shell("c")],
            pinned_tabs: 3,
            ..WorkspaceView::default()
        };
        v.normalize().unwrap();
        assert_eq!((v.tabs.len(), v.pinned_tabs), (4, 2), "the unknown one is gone, and a and b are still the pinned ones");
        // A count beyond the tabs there are is only as many as there are; an old file has none.
        let mut v = WorkspaceView { tabs: vec![SavedTab::Hub, shell("a")], pinned_tabs: 9, ..WorkspaceView::default() };
        v.normalize().unwrap();
        assert_eq!(v.pinned_tabs, 1);
        let old: WorkspaceView =
            serde_json::from_str(&serde_json::to_string(&WorkspaceView::default()).unwrap().replace("\"pinned_tabs\":0,", "")).unwrap();
        assert_eq!(old.pinned_tabs, 0);
    }

    #[test]
    fn a_panels_tab_is_kept_once_and_stays_the_active_one() {
        let machine = SavedTab::Panel { panel: "machine".into() };
        let hall = SavedTab::Panel { panel: "needs-you".into() };
        let view = WorkspaceView {
            tabs: vec![SavedTab::Hub, hall.clone(), machine.clone(), machine.clone(), SavedTab::Panel { panel: String::new() }],
            active_tab: 3,
            ..WorkspaceView::default()
        };
        let mut saved: WorkspaceView = serde_json::from_str(&serde_json::to_string(&view).unwrap()).unwrap();
        saved.normalize().unwrap();
        assert_eq!(saved.tabs, vec![SavedTab::Hub, hall, machine]);
        assert_eq!(saved.active_tab, 2);
    }

    #[test]
    fn normalizes_geometry_duplicates_and_preserves_active_identity() {
        let mut v = WorkspaceView {
            tabs: vec![SavedTab::Hub, SavedTab::Unknown, SavedTab::Chat { session: session(), terminal: true }],
            active_tab: 2,
            windows: vec![SavedWindow {
                content: SavedContent::Chat { session: session() },
                bounds: Rect { x: 0., y: 0., w: 500., h: 400. },
                folded: true,
            }],
            camera: Some(SavedCamera { center_x: f64::NAN, center_y: 0., zoom: 1., auto_fit: false }),
            ..WorkspaceView::default()
        };
        v.normalize().unwrap();
        assert_eq!(v.active_tab, 1);
        assert_eq!(v.tabs.len(), 2);
        assert!(v.windows.is_empty());
        assert!(v.camera.is_none());
        assert!(!session().matches("t1", "replacement"));
        assert!(session().matches("t1", "session-1"));
    }
    #[test]
    fn private_atomic_roundtrip_and_out_of_order_writes() {
        let home = std::env::temp_dir().join(format!("workspace-view-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert!(read(&home).unwrap().is_none());
        let v = WorkspaceView {
            tabs: vec![SavedTab::Hub, SavedTab::Chat { session: session(), terminal: false }, SavedTab::Archive],
            active_tab: 2,
            windows: vec![SavedWindow {
                content: SavedContent::Panel { id: "settings".into() },
                bounds: Rect { x: 140., y: 90., w: 700., h: 500. },
                folded: true,
            }],
            camera: Some(SavedCamera { center_x: 50., center_y: -90., zoom: 0.6, auto_fit: false }),
            ..WorkspaceView::default()
        };
        let mut writer = Writer::new(home.clone());
        writer.save(2, &v).unwrap();
        writer.save(1, &WorkspaceView::default()).unwrap();
        assert_eq!(read(&home).unwrap(), Some(v));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(path(&home)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        fs::write(path(&home), "{broken").unwrap();
        assert!(read(&home).is_err());
        assert_eq!(fs::read_to_string(path(&home)).unwrap(), "{broken");
        fs::write(path(&home), r#"{"version":999}"#).unwrap();
        assert!(read(&home).is_err());
        fs::remove_dir_all(home).unwrap();
    }
}
