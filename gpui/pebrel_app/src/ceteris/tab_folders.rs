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
//! Hook point: branch gpui/tabsmcp adds the same map as `crate::tab_control`
//! (`set_folder`, `folder`) for the agent tab tools. When it merges, make
//! [`set_folder`] and [`folder`] delegate to `crate::tab_control` and delete
//! the map here, so both features read one authority.
//!
//! Do not decide folder membership of the list here; that is `folders.rs`.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use super::folders::FolderId;

static FOLDERS: Mutex<Option<HashMap<u64, FolderId>>> = Mutex::new(None);

fn map() -> MutexGuard<'static, Option<HashMap<u64, FolderId>>> {
    FOLDERS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Records the folder a pane was opened in. A second call for the same pane
/// is ignored: the first folder is the pane's folder for life.
pub(crate) fn set_folder(pane_id: u64, folder: FolderId) {
    let mut guard = map();
    let map = guard.get_or_insert_with(HashMap::new);
    if let std::collections::hash_map::Entry::Vacant(slot) = map.entry(pane_id) {
        log::info!("ceteris tab folder pane_id={pane_id} folder={folder}");
        slot.insert(folder);
    }
}

pub(crate) fn folder(pane_id: u64) -> Option<FolderId> {
    map().as_ref().and_then(|map| map.get(&pane_id).cloned())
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
