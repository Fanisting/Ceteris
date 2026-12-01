//! The viewer over a folder's new tab page (Electron `pdfViewKey` and
//! `MainPane`: with no terminal on screen, a file clicked in a folder opens
//! over that folder's page).
//!
//! Key design:
//! - The page has no terminal pane, so its viewer lives in the same global
//!   under a page key: the window's workspace entity id with the top bit set.
//!   Pane ids count up from 1 and never reach that bit.
//! - The viewer remembers the folder it was opened for. When the page closes
//!   because a terminal of that folder came on screen alone, the viewer moves
//!   beside it and the file stays in view; otherwise it closes, so a terminal
//!   just opened is never hidden (Electron `movePdfView` / `closePdf`).
//!
//! Do not draw the page here (`new_tab_page.rs`); this module only decides
//! where the page's viewer goes.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{App, EntityId, Global, Window};

use crate::ceteris::folders::FolderId;
use crate::gpui_shell::workspace::NebulaWorkspace;

const PAGE_KEY_BIT: u64 = 1 << 63;

/// The viewer key of the new tab page of the window whose workspace is
/// `workspace`.
pub(crate) fn page_key(workspace: EntityId) -> u64 {
    PAGE_KEY_BIT | workspace.as_u64()
}

/// The folder each page viewer was opened for, by page key.
#[derive(Default)]
struct PageFolders(HashMap<u64, FolderId>);

impl Global for PageFolders {}

/// Show `paths` over the new tab page of `folder` (page key `key`).
pub(crate) fn open_over_page(
    key: u64,
    folder: FolderId,
    paths: Vec<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) {
    let previous = cx.default_global::<PageFolders>().0.insert(key, folder.clone());
    if previous.as_ref().is_some_and(|previous| *previous != folder) {
        // The page moved to another folder in the same frame; its old file goes.
        super::close(key, cx);
    }
    super::open_beside(key, paths, window, cx);
}

/// What happens to a page viewer this frame.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    Keep,
    /// Move beside this terminal pane.
    MoveTo(u64),
    Close,
}

/// A lone terminal on screen: its pane, its folder, and whether it already
/// has a viewer of its own.
pub(crate) struct LoneTerminal {
    pub pane: u64,
    pub folder: Option<FolderId>,
    pub has_viewer: bool,
}

/// The rule for a viewer opened over the page of `viewer_folder`, when the
/// window now shows the page of `page_folder` (`None`: no page) and maybe a
/// lone terminal.
pub(crate) fn fate(
    viewer_folder: &str,
    page_folder: Option<&str>,
    lone: Option<&LoneTerminal>,
) -> Fate {
    match (page_folder, lone) {
        (Some(page), _) if page == viewer_folder => Fate::Keep,
        (Some(_), _) => Fate::Close,
        (None, Some(lone)) if !lone.has_viewer && lone.folder.as_deref() == Some(viewer_folder) => {
            Fate::MoveTo(lone.pane)
        },
        (None, _) => Fate::Close,
    }
}

/// Apply [`fate`] to the page viewer of `workspace`'s window. Called once a
/// frame from the content render, before the page draws.
pub(crate) fn sync(workspace: &NebulaWorkspace, key: u64, cx: &mut App) {
    let Some(folder) = cx.try_global::<PageFolders>().and_then(|map| map.0.get(&key).cloned())
    else {
        return;
    };
    if super::viewer_for(key, cx).is_none() {
        // Closed from its own header.
        cx.global_mut::<PageFolders>().0.remove(&key);
        return;
    }
    let page = workspace.ceteris_sidebar().launch_page.as_ref().map(|page| page.folder.clone());
    let lone = workspace.ceteris_lone_terminal_pane().map(|pane| LoneTerminal {
        pane,
        folder: crate::ceteris::tab_folders::folder(pane),
        has_viewer: super::viewer_for(pane, cx).is_some(),
    });
    match fate(&folder, page.as_deref(), lone.as_ref()) {
        Fate::Keep => {},
        Fate::MoveTo(pane) => {
            log::info!("ceteris viewer: file over the new tab page moves beside pane {pane}");
            cx.global_mut::<PageFolders>().0.remove(&key);
            super::rekey(key, pane, cx);
        },
        Fate::Close => {
            log::info!("ceteris viewer: the new tab page of {folder} closed, its file closes");
            cx.global_mut::<PageFolders>().0.remove(&key);
            super::close(key, cx);
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{Fate, LoneTerminal, fate};

    fn lone(folder: &str, has_viewer: bool) -> LoneTerminal {
        LoneTerminal { pane: 7, folder: Some(folder.to_owned()), has_viewer }
    }

    #[test]
    fn the_page_of_the_same_folder_keeps_its_file() {
        assert_eq!(fate("a", Some("a"), None), Fate::Keep);
        assert_eq!(fate("a", Some("b"), None), Fate::Close, "another folder's page");
    }

    #[test]
    fn a_lone_terminal_of_the_folder_takes_the_file_beside_it() {
        assert_eq!(fate("a", None, Some(&lone("a", false))), Fate::MoveTo(7));
        assert_eq!(fate("a", None, Some(&lone("b", false))), Fate::Close, "other folder");
        assert_eq!(fate("a", None, Some(&lone("a", true))), Fate::Close, "has its own file");
        assert_eq!(fate("a", None, None), Fate::Close, "split panes or no terminal");
    }
}
