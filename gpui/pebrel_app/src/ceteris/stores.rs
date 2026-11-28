//! Where Ceteris-only JSON stores live inside the data directory.
//!
//! Stores keep the Electron v1 schemas (see "Data folder layout" in
//! `docs/gpui-port/ceteris-features.md`), so data imported from the Electron
//! build and data written by the GPUI build share one format. Feature
//! packages read and write their store through these names; do not invent a
//! second location for the same data.

use std::path::{Path, PathBuf};

/// Subdirectory of the data dir that holds every Ceteris store.
pub const DIR: &str = "ceteris";

/// Folder list and tag colours: `{version, paths: PersistedBookmark[], tagColors?}`.
pub const BOOKMARKS: &str = "bookmarks.json";
/// Launch templates: `{version, defaultTemplateId, templates: Template[]}`.
pub const TEMPLATES: &str = "templates.json";
/// Preset prompts: `{version, items: PresetPrompt[]}` (Electron kept them in
/// `settings.prompts.items`).
pub const PROMPTS: &str = "prompts.json";
/// Shelved tabs: `{version, entries: ShelfEntry[]}`.
pub const SHELF: &str = "shelf.json";
/// Tabs to reopen at launch: `{version, savedAt, tabs: RestoreTab[]}`.
pub const RESTORE: &str = "restore.json";
/// New tab button click counts: `{version, entries}`.
pub const TEMPLATE_USAGE: &str = "template-usage.json";
/// The complete Electron `settings.json` as imported, for packages that own
/// Electron settings without a Pebrel equivalent (agents, link, notifications).
/// Read only; never written back after the import.
pub const ELECTRON_SETTINGS: &str = "electron-settings.json";

/// `<data dir>/ceteris`.
pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join(DIR)
}

/// `<data dir>/ceteris/<name>`.
pub fn path(data_dir: &Path, name: &str) -> PathBuf {
    dir(data_dir).join(name)
}
