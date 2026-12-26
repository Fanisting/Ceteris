//! Unsaved edits kept on disk (features/text-file-editing.md, ADR-016): a
//! closed viewer, tab or window never loses typed text, and the next open of
//! the file shows the draft again. Ceteris never asks before closing, so this
//! store replaces Pebrel's "save, discard or cancel" prompt.
//!
//! Key design:
//! - One JSON file per edited file in `ceteris_drafts/` in the data dir,
//!   named by a stable FNV-1a hash of the path (Rust's `DefaultHasher` may
//!   change between releases). The file records the path, so a hash
//!   collision reads as "no draft" instead of someone else's text.
//! - Writes go through `atomic_file::write`; a crash leaves the old draft.
//!
//! Do not decide here when to save a draft; the editor does
//! (`gpui_shell/file_editor/ceteris.rs`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DIR_NAME: &str = "ceteris_drafts";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    path: PathBuf,
    text: String,
}

/// Drafts in one folder.
#[derive(Clone, Debug)]
pub struct DraftStore {
    dir: PathBuf,
}

fn fnv1a(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

impl DraftStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The store in the app data dir.
    pub fn in_data_dir() -> Self {
        Self::new(crate::platform::dirs::data_entry(DIR_NAME))
    }

    fn file_for(&self, path: &Path) -> PathBuf {
        // Windows paths compare without case; one draft per file either way.
        let key = path.to_string_lossy().to_lowercase();
        self.dir.join(format!("{:016x}.json", fnv1a(&key)))
    }

    /// Keep `text` as the unsaved edits of `path`.
    ///
    /// # Errors
    /// When the draft folder or file cannot be written; the message names it.
    pub fn save(&self, path: &Path, text: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|error| {
            format!("create draft folder {}: {error}; check free space", self.dir.display())
        })?;
        let stored = Stored { version: VERSION, path: path.to_path_buf(), text: text.to_owned() };
        let json = serde_json::to_vec(&stored)
            .map_err(|error| format!("encode draft of {}: {error}", path.display()))?;
        let file = self.file_for(path);
        crate::atomic_file::write(&file, &json).map_err(|error| {
            format!("write draft {} of {}: {error}", file.display(), path.display())
        })
    }

    /// The unsaved edits of `path`, if any.
    ///
    /// # Errors
    /// When a draft exists but cannot be read or parsed; the message names
    /// the draft file, which can be deleted to drop it.
    pub fn load(&self, path: &Path) -> Result<Option<String>, String> {
        let file = self.file_for(path);
        let bytes = match std::fs::read(&file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("read draft {}: {error}", file.display())),
        };
        let stored: Stored = serde_json::from_slice(&bytes).map_err(|error| {
            format!("parse draft {}: {error}; delete it to drop the draft", file.display())
        })?;
        if stored.version != VERSION {
            return Err(format!(
                "draft {} has version {}, this build reads {VERSION}",
                file.display(),
                stored.version
            ));
        }
        let same =
            stored.path.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase();
        Ok(same.then_some(stored.text))
    }

    /// Drop the draft of `path` (saved, or edits undone). Missing is fine.
    ///
    /// # Errors
    /// When an existing draft cannot be deleted.
    pub fn remove(&self, path: &Path) -> Result<(), String> {
        let file = self.file_for(path);
        match std::fs::remove_file(&file) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("delete draft {}: {error}", file.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_remove_and_case_insensitive_paths() {
        let dir = tempfile::tempdir().unwrap();
        let store = DraftStore::new(dir.path().join("drafts"));
        let file = Path::new("C:/work/Notes.md");
        assert_eq!(store.load(file).unwrap(), None);
        store.save(file, "typed\nlines").unwrap();
        assert_eq!(
            store.load(Path::new("c:/WORK/notes.md")).unwrap().as_deref(),
            Some("typed\nlines")
        );
        store.save(file, "newer").unwrap();
        assert_eq!(store.load(file).unwrap().as_deref(), Some("newer"));
        store.remove(file).unwrap();
        store.remove(file).unwrap();
        assert_eq!(store.load(file).unwrap(), None);
    }

    #[test]
    fn damaged_or_future_drafts_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let store = DraftStore::new(dir.path().to_path_buf());
        let file = Path::new("a.txt");
        std::fs::write(store.file_for(file), "{oops").unwrap();
        assert!(store.load(file).unwrap_err().contains("delete it"));
        std::fs::write(store.file_for(file), r#"{"version":7,"path":"a.txt","text":""}"#).unwrap();
        assert!(store.load(file).unwrap_err().contains("version 7"));
    }

    #[test]
    fn a_hash_collision_reads_as_no_draft() {
        let dir = tempfile::tempdir().unwrap();
        let store = DraftStore::new(dir.path().to_path_buf());
        let stored = Stored { version: VERSION, path: "other.txt".into(), text: "x".into() };
        std::fs::write(store.file_for(Path::new("a.txt")), serde_json::to_vec(&stored).unwrap())
            .unwrap();
        assert_eq!(store.load(Path::new("a.txt")).unwrap(), None);
    }
}
