//! Workspace side of the Ceteris file viewer (`gpui_shell/ceteris/viewer.rs`):
//! which terminal pane a file opens beside, and the entry point for agents
//! (`open_file`, the open-written hook).
//!
//! Routing (Electron `MainPane` + `pdf-view-store`): a file the viewer can
//! show opens over the folder's new tab page while that page is shown
//! (`ceteris/viewer/page.rs`), else beside the focused pane of the active
//! terminal tab. With no
//! terminal tab active it falls back to Pebrel's document tab ("full"
//! placement). Files the viewer cannot show keep Pebrel's route (system
//! handler).
//!
//! Do not keep viewer state here; it lives in the viewer's global.

use std::path::PathBuf;

use gpui::{AnyElement, App, Context, Window};

use super::{NebulaWorkspace, WorkspaceTab};
use crate::ceteris::file_viewer::Placement;
use crate::gpui_shell::ceteris::viewer;

/// Lay out a pane with its viewer. Kept here so `workspace.rs` only gains a
/// call per render path.
pub(super) fn place(
    pane_id: u64,
    placement: Placement,
    terminal: AnyElement,
    cx: &App,
) -> AnyElement {
    viewer::place(pane_id, placement, terminal, cx)
}

impl NebulaWorkspace {
    /// The pane a file clicked now opens beside: the focused pane of the
    /// active terminal tab.
    fn ceteris_viewer_pane(&self) -> Option<u64> {
        if self.settings_open {
            return None;
        }
        match self.tabs.get(self.active) {
            Some(WorkspaceTab::Terminal { focused, .. }) => Some(*focused),
            _ => None,
        }
    }

    /// The only terminal pane on screen (a one pane or zoomed terminal tab),
    /// which a file can sit beside.
    pub(crate) fn ceteris_lone_terminal_pane(&self) -> Option<u64> {
        match self.tabs.get(self.active) {
            Some(WorkspaceTab::Terminal { tree, focused, zoomed, .. })
                if *zoomed || tree.is_leaf() =>
            {
                Some(*focused)
            },
            _ => None,
        }
    }

    /// The pane the debug-only remote stub opens beside.
    #[cfg(debug_assertions)]
    pub(super) fn ceteris_viewer_pane_for_dev(&self) -> Option<u64> {
        self.ceteris_viewer_pane()
    }

    /// Open `path` over the new tab page or beside the active terminal pane
    /// when the viewer can show it. Returns false when the caller should use
    /// Pebrel's route.
    pub(super) fn ceteris_open_beside(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !viewer::shows_in_app(path) {
            return false;
        }
        let page = self.ceteris_sidebar().launch_page.as_ref().map(|page| page.folder.clone());
        if let Some(folder) = page.filter(|_| !self.settings_open) {
            let key = viewer::page::page_key(cx.entity_id());
            viewer::page::open_over_page(key, folder, vec![path.to_path_buf()], window, cx);
            cx.notify();
            return true;
        }
        let Some(pane_id) = self.ceteris_viewer_pane() else { return false };
        viewer::open_beside(pane_id, vec![path.to_path_buf()], window, cx);
        cx.notify();
        true
    }

    /// Show `paths` beside terminal pane `pane_id` of this window, the first
    /// on screen and the rest as pills. For agent tools (`open_file`) and the
    /// open-written hook.
    ///
    /// # Errors
    /// When the pane is not in this window, or a path is not a file the viewer
    /// shows; nothing is opened then. The message names the path and says
    /// what to do.
    pub(crate) fn ceteris_show_files_beside(
        &mut self,
        pane_id: u64,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if paths.is_empty() {
            return Err("open beside a pane needs at least one file".to_owned());
        }
        if self.tab_of_pane(pane_id).is_none() {
            return Err(format!(
                "pane {pane_id} is not in this window; it may have closed or moved. \
                 List the panes again and retry."
            ));
        }
        if let Some(path) = paths.iter().find(|path| !viewer::shows_in_app(path)) {
            return Err(format!(
                "Ceteris cannot show {} beside a terminal. It shows Markdown, text, code and \
                 data files, PDFs and images; open other files with their own program.",
                path.display()
            ));
        }
        viewer::open_beside(pane_id, paths, window, cx);
        cx.notify();
        Ok(())
    }
}
