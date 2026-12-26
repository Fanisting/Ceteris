//! Names of the Ceteris JSON stores in the data directory, gathered for the
//! Electron import, the settings archive and the data bundle.
//!
//! Stores keep the Electron v1 schemas (see "Data folder layout" in
//! `docs/gpui-port/ceteris-features.md`) and sit at the top of the data dir,
//! like in the Electron build. The owning modules define the names; this file
//! only points at them so the importers never write a second copy elsewhere.

use std::path::{Path, PathBuf};

/// Folder list and tag colours: `{version, paths: PersistedBookmark[], tagColors?}`.
pub const BOOKMARKS: &str = super::folders::FILE_NAME;
/// Launch templates: `{version, defaultTemplateId, templates: Template[]}`.
pub const TEMPLATES: &str = super::templates::FILE_NAME;
/// Preset prompts: `{version, items: PresetPrompt[]}` (Electron kept them in
/// `settings.prompts.items`).
pub const PROMPTS: &str = crate::preset_prompts::STORE_FILE;
/// Shelved tabs: `{version, entries: ShelfEntry[]}`.
pub const SHELF: &str = "shelf.json";
/// Tabs to reopen at launch: `{version, savedAt, tabs: RestoreTab[]}`.
pub const RESTORE: &str = "restore.json";
/// Per folder model and effort for new agent tabs: `{version, items}`
/// (Electron kept them in `settings.agents.folderDefaults`).
pub const FOLDER_MODELS: &str = super::folder_models::STORE_FILE;
/// New tab button click counts: `{version, entries}`.
pub const TEMPLATE_USAGE: &str = super::template_usage::FILE_NAME;
/// The complete Electron `settings.json` as imported, for packages that own
/// Electron settings without a Pebrel equivalent (agents, link, notifications).
/// Read only; never written back after the import.
pub const ELECTRON_SETTINGS: &str = "electron-settings.json";

/// The folder that holds the stores: the data dir itself.
pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.to_owned()
}

/// `<data dir>/<name>`.
pub fn path(data_dir: &Path, name: &str) -> PathBuf {
    dir(data_dir).join(name)
}
