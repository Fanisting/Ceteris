//! Tab shelf (收纳盒, ADR-036): tabs put away with their process stopped,
//! restorable later with their folder, split layout and agent conversation.
//!
//! An entry stores the tab exactly as `session.json` stores it
//! (`crate::session::TabSession`), so reopening reuses Pebrel's cold restore
//! path, including the agent resume command. The store is
//! `ceteris_shelf.json` in the data dir, written atomically; newest entry
//! first, at most [`MAX_ENTRIES`].
//!
//! Idle rule (pure, see [`should_shelve_idle`]): never a working agent, never
//! a tab a window is showing, only after the configured hours without output
//! or keys.
//!
//! Do not keep GPUI types here; the UI lives in `gpui_shell/ceteris/shelf.rs`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::session::TabSession;

/// Most entries kept; the oldest fall off (Electron `shelf.json` cap).
pub(crate) const MAX_ENTRIES: usize = 100;

const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ShelfReason {
    Idle,
    Manual,
    /// Custom command, SSH or Admin Shell tab put away at launch.
    Restore,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ShelfEntry {
    pub id: String,
    /// Tab label at the moment it was shelved.
    pub name: String,
    pub tab: TabSession,
    /// Agent source (`claude`, `codex`, ...) of the focused pane, for the icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Unix milliseconds.
    pub shelved_at_ms: u64,
    pub reason: ShelfReason,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Shelf {
    pub version: u32,
    pub entries: Vec<ShelfEntry>,
}

impl Default for Shelf {
    fn default() -> Self {
        Self { version: VERSION, entries: Vec::new() }
    }
}

impl Shelf {
    /// Put an entry on top; drops the oldest beyond [`MAX_ENTRIES`].
    pub(crate) fn push(&mut self, entry: ShelfEntry) {
        self.entries.retain(|existing| existing.id != entry.id);
        self.entries.insert(0, entry);
        self.entries.truncate(MAX_ENTRIES);
    }

    /// Remove and return an entry (restore or forget).
    pub(crate) fn take(&mut self, id: &str) -> Option<ShelfEntry> {
        let ix = self.entries.iter().position(|entry| entry.id == id)?;
        Some(self.entries.remove(ix))
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }
}

pub(crate) fn path() -> PathBuf {
    crate::display::nebula_data_dir().join("ceteris_shelf.json")
}

/// Load the shelf. A missing file is an empty shelf; a damaged file or an
/// unknown version is an error so the caller can report it instead of
/// silently overwriting the user's entries.
pub(crate) fn load_from(path: &Path) -> Result<Shelf, String> {
    let data = match std::fs::read_to_string(path) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Shelf::default()),
        Err(error) => {
            return Err(format!(
                "read shelf {}: {error}. Check that the file is readable, or move it away to start empty",
                path.display()
            ));
        },
    };
    let shelf: Shelf = serde_json::from_str(&data).map_err(|error| {
        format!(
            "parse shelf {}: {error}. The file is damaged or was edited by hand; move it away to start empty",
            path.display()
        )
    })?;
    if shelf.version != VERSION {
        return Err(format!(
            "shelf {} has version {}, this build reads {VERSION}. A newer Ceteris wrote it; update Ceteris",
            path.display(),
            shelf.version
        ));
    }
    Ok(shelf)
}

pub(crate) fn save_to(path: &Path, shelf: &Shelf) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(shelf).map_err(std::io::Error::other)?;
    crate::atomic_file::write(path, json.as_bytes())
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .expect("system clock is before 1970; fix the clock")
}

/// What the idle sweep knows about one tab.
#[derive(Clone, Copy, Debug)]
pub(crate) struct IdleFacts {
    /// Milliseconds since the last output or key in any pane of the tab.
    pub idle_ms: u64,
    /// Some agent pane is working, waiting for the user, or steers other tabs.
    pub agent_busy: bool,
    /// A window currently shows this tab.
    pub visible: bool,
}

/// Whether the idle sweep shelves a tab. `hours == 0` turns shelving off.
pub(crate) fn should_shelve_idle(hours: u32, facts: IdleFacts) -> bool {
    hours > 0
        && !facts.agent_busy
        && !facts.visible
        && facts.idle_ms >= u64::from(hours) * 3_600_000
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> ShelfEntry {
        ShelfEntry {
            id: id.to_owned(),
            name: format!("tab {id}"),
            tab: TabSession::single(r"C:\work".to_owned(), None, None),
            agent: Some("claude".to_owned()),
            shelved_at_ms: 1,
            reason: ShelfReason::Manual,
        }
    }

    #[test]
    fn push_puts_newest_first_and_caps() {
        let mut shelf = Shelf::default();
        for i in 0..(MAX_ENTRIES + 5) {
            shelf.push(entry(&i.to_string()));
        }
        assert_eq!(shelf.entries.len(), MAX_ENTRIES);
        assert_eq!(shelf.entries[0].id, (MAX_ENTRIES + 4).to_string());
        assert!(shelf.entries.iter().all(|entry| entry.id != "0"));
    }

    #[test]
    fn push_replaces_an_entry_with_the_same_id() {
        let mut shelf = Shelf::default();
        shelf.push(entry("a"));
        shelf.push(entry("b"));
        shelf.push(entry("a"));
        let ids: Vec<_> = shelf.entries.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
    }

    #[test]
    fn take_and_clear() {
        let mut shelf = Shelf::default();
        shelf.push(entry("a"));
        shelf.push(entry("b"));
        assert_eq!(shelf.take("a").unwrap().id, "a");
        assert!(shelf.take("a").is_none());
        shelf.clear();
        assert!(shelf.entries.is_empty());
    }

    #[test]
    fn round_trips_and_missing_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ceteris_shelf.json");
        assert_eq!(load_from(&path).unwrap(), Shelf::default());
        let mut shelf = Shelf::default();
        shelf.push(entry("a"));
        save_to(&path, &shelf).unwrap();
        assert_eq!(load_from(&path).unwrap(), shelf);
    }

    #[test]
    fn damaged_or_future_files_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ceteris_shelf.json");
        std::fs::write(&path, "{not json").unwrap();
        assert!(load_from(&path).unwrap_err().contains("damaged"));
        std::fs::write(&path, r#"{"version":9,"entries":[]}"#).unwrap();
        assert!(load_from(&path).unwrap_err().contains("version 9"));
    }

    #[test]
    fn idle_rule() {
        let idle = IdleFacts { idle_ms: 3 * 3_600_000, agent_busy: false, visible: false };
        assert!(should_shelve_idle(3, idle));
        assert!(!should_shelve_idle(0, idle), "0 hours = off");
        assert!(!should_shelve_idle(5, idle), "not idle long enough");
        assert!(!should_shelve_idle(3, IdleFacts { agent_busy: true, ..idle }));
        assert!(!should_shelve_idle(3, IdleFacts { visible: true, ..idle }));
    }
}
