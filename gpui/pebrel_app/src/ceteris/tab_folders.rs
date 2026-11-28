//! Which sidebar folder each pane belongs to (ADR-008: a tab never changes
//! folder after it opens, even when its shell `cd`s elsewhere).
//!
//! Key design:
//! - Keyed by pane id; GPUI pane ids are unique in the process and never
//!   reused, so entries of closed panes are inert.
//! - A tab's folder is the folder of its first pane. Tabs opened from the
//!   Ceteris sidebar register their folder explicitly; tabs opened any other
//!   way (Pebrel's new tab, restore, runtime API) are assigned lazily from the
//!   cwd they report first, then frozen.
//!
//! The map itself is `crate::tab_control` (shared with the agent tab tools,
//! whose `tabctl.create` registers the folder of the tabs it opens); this
//! module adds the first-folder-for-life rule and the folder id form.
//!
//! Do not decide folder membership of the list here; that is `folders.rs`.

use super::folders::FolderId;

/// Records the folder a pane was opened in. A second call for the same pane
/// is ignored: the first folder is the pane's folder for life.
pub(crate) fn set_folder(pane_id: u64, folder: FolderId) {
    if crate::tab_control::folder(pane_id).is_some() {
        return;
    }
    log::info!("ceteris tab folder pane_id={pane_id} folder={folder}");
    crate::tab_control::set_folder(pane_id, std::path::PathBuf::from(folder));
}

pub(crate) fn folder(pane_id: u64) -> Option<FolderId> {
    crate::tab_control::folder(pane_id).map(|path| path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_folder_is_kept_for_life() {
        let pane = 7_100_001;
        assert_eq!(folder(pane), None);
        set_folder(pane, r"C:\a".into());
        set_folder(pane, r"C:\b".into());
        assert_eq!(folder(pane).as_deref(), Some(r"C:\a"));
    }
}
