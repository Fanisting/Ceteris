//! Pinned folders of the file tree (Electron `src/renderer/file-tree-pins.ts`,
//! features/file-tree-pins.md): small blocks under the tree header; a click
//! shows that folder in the tree, a second click (or switching tab) returns
//! to the session's folder.
//!
//! Key design:
//! - One list for every window, kept in `ceteris_file_tree_pins.json` in the
//!   data dir (Electron kept it in renderer localStorage; a real file lets
//!   other windows and a later importer read it).
//! - The file is `{ "version": 1, "pins": ["C:\\path", ...] }`. An unknown
//!   version is refused rather than guessed.
//! - Pins follow renames made in the file tree. Remote (SSH) pins are not
//!   supported yet: the GPUI tree has no SFTP root of its own here.
//!
//! Do not touch GPUI here; `gpui_shell/workspace/file_tree/ceteris.rs` draws
//! the blocks.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const FILE_NAME: &str = "ceteris_file_tree_pins.json";
const VERSION: u32 = 1;
/// More pins than this would push the tree out of a short sidebar card.
pub const MAX_PINS: usize = 12;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pins {
    folders: Vec<PathBuf>,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    pins: Vec<PathBuf>,
}

impl Pins {
    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }

    pub fn contains(&self, folder: &Path) -> bool {
        self.folders.iter().any(|pinned| pinned == folder)
    }

    /// Pin `folder` at the end. Returns false when it was already pinned or
    /// the list is full.
    pub fn pin(&mut self, folder: PathBuf) -> bool {
        if self.contains(&folder) || self.folders.len() >= MAX_PINS {
            return false;
        }
        self.folders.push(folder);
        true
    }

    pub fn unpin(&mut self, folder: &Path) -> bool {
        let before = self.folders.len();
        self.folders.retain(|pinned| pinned != folder);
        self.folders.len() != before
    }

    /// Follow a rename of `from` (or of a folder above it) to `to`.
    pub fn rename(&mut self, from: &Path, to: &Path) -> bool {
        let mut changed = false;
        for pinned in &mut self.folders {
            if let Ok(rest) = pinned.strip_prefix(from) {
                *pinned =
                    if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
                changed = true;
            }
        }
        changed
    }

    /// Read the list. A missing file is an empty list.
    ///
    /// # Errors
    /// When the file cannot be read, is not valid JSON, or has a version this
    /// build does not know. The message names the file; delete or fix it to
    /// start over.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            },
            Err(error) => {
                return Err(format!(
                    "read file tree pins {}: {error}; check the file's permissions",
                    path.display()
                ));
            },
        };
        let stored: Stored = serde_json::from_str(&text).map_err(|error| {
            format!(
                "parse file tree pins {}: {error}; the file is damaged, delete it to start over",
                path.display()
            )
        })?;
        if stored.version != VERSION {
            return Err(format!(
                "file tree pins {} have version {}, this build reads {VERSION}; \
                 a newer Ceteris wrote them",
                path.display(),
                stored.version
            ));
        }
        let mut pins = Self::default();
        for folder in stored.pins {
            pins.pin(folder);
        }
        Ok(pins)
    }

    /// Write the list atomically.
    ///
    /// # Errors
    /// When the data dir cannot be written; the message names the file.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let stored = Stored { version: VERSION, pins: self.folders.clone() };
        let text = serde_json::to_string_pretty(&stored)
            .map_err(|error| format!("encode file tree pins: {error}"))?;
        crate::atomic_file::write(path, text.as_bytes()).map_err(|error| {
            format!(
                "write file tree pins {}: {error}; check free space and permissions",
                path.display()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_unpin_and_limits() {
        let mut pins = Pins::default();
        assert!(pins.pin(PathBuf::from("a")));
        assert!(!pins.pin(PathBuf::from("a")));
        for i in 1..MAX_PINS {
            assert!(pins.pin(PathBuf::from(format!("f{i}"))));
        }
        assert!(!pins.pin(PathBuf::from("one too many")));
        assert!(pins.unpin(Path::new("a")));
        assert!(!pins.unpin(Path::new("a")));
    }

    #[test]
    fn rename_follows_the_folder_and_folders_inside_it() {
        let mut pins = Pins::default();
        pins.pin(PathBuf::from("root/a"));
        pins.pin(PathBuf::from("root/a/b"));
        pins.pin(PathBuf::from("root/ab"));
        assert!(pins.rename(Path::new("root/a"), Path::new("root/z")));
        assert_eq!(
            pins.folders(),
            [PathBuf::from("root/z"), PathBuf::from("root/z/b"), PathBuf::from("root/ab")]
        );
    }

    #[test]
    fn round_trip_missing_damaged_and_future_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        assert_eq!(Pins::load(&path).unwrap(), Pins::default());
        let mut pins = Pins::default();
        pins.pin(dir.path().join("x"));
        pins.save(&path).unwrap();
        assert_eq!(Pins::load(&path).unwrap(), pins);
        std::fs::write(&path, "{ not json").unwrap();
        assert!(Pins::load(&path).unwrap_err().contains("damaged"));
        std::fs::write(&path, r#"{"version": 9, "pins": []}"#).unwrap();
        assert!(Pins::load(&path).unwrap_err().contains("version 9"));
    }
}
