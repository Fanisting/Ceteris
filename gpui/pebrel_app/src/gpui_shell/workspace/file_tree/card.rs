//! The file tree as a card at the sidebar bottom (Electron: the files button
//! beside the prompts and skills buttons opens `FileTreePanel` in the lower
//! sidebar, one card at a time). `gpui_shell/ceteris/sidebar_bottom.rs` draws
//! the button and the card frame; this module decides what the card shows.
//!
//! Key design:
//! - One file tree model per window. Pebrel's `SidePanel` only reads folders
//!   and polls while it is open on the Files view, so the card keeps the
//!   model open on Files and the right drawer steps aside while the card
//!   holds it. Nothing about the tree itself is duplicated.
//! - The card follows the model: once anything else moves the model off
//!   Files (the Git view, document details) or closes it, the card closes
//!   and the right drawer shows that view as before ([`sync`]).
//! - The drawer's own button takes the tree over to the right side.
//!
//! Do not draw the tree here; it is `render_file_tree` (or the remote browser
//! for SSH tabs), the same as in the drawer. Do not add shortcuts (mouse first).

use super::*;
use crate::display::side_panel::PanelView;

impl NebulaWorkspace {
    /// Whether the file tree is shown as the sidebar bottom card.
    pub(crate) fn ceteris_files_panel_open(&self) -> bool {
        self.ceteris_sidebar().files_card
    }

    /// The sidebar files button: open the tree as a card, or close it.
    pub(crate) fn ceteris_toggle_files_panel(&mut self, cx: &mut Context<Self>) {
        if self.ceteris_files_panel_open() {
            self.ceteris_close_files_card(cx);
            return;
        }
        self.ceteris_sidebar_mut().bottom_panel = None;
        // Document details would take the Files view's place in the model.
        self.details_panel.section = None;
        self.select_side_panel_view(PanelView::Files, cx);
        self.ceteris_sidebar_mut().files_card = true;
        cx.notify();
    }

    /// Close the files card and stop the model it kept open.
    pub(crate) fn ceteris_close_files_card(&mut self, cx: &mut Context<Self>) {
        if !self.ceteris_files_panel_open() {
            return;
        }
        self.ceteris_sidebar_mut().files_card = false;
        if self.side_panel.open && self.side_panel.view == PanelView::Files {
            self.toggle_side_panel(PanelView::Files, cx);
        }
        cx.notify();
    }

    /// The right drawer button while the card is open: the tree moves to the
    /// drawer. Returns false when there is no card, so the button does its
    /// usual toggle.
    pub(in crate::gpui_shell::workspace) fn ceteris_files_card_to_drawer(
        &mut self,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.ceteris_files_panel_open() {
            return false;
        }
        self.ceteris_sidebar_mut().files_card = false;
        cx.notify();
        true
    }

    /// True while the card holds the Files view, so the right drawer must not
    /// draw it a second time.
    pub(in crate::gpui_shell::workspace) fn ceteris_files_in_card(&self) -> bool {
        self.ceteris_files_panel_open()
    }

    /// The card's content: the same view the drawer would show for Files.
    pub(crate) fn ceteris_render_files_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if self.route_remote_browser(window, cx) {
            self.render_remote_files(cx)
        } else {
            self.render_file_tree(cx)
        }
    }

    /// Close the card when the model no longer shows Files (see the header).
    pub(crate) fn ceteris_sync_files_card(&mut self, cx: &mut Context<Self>) {
        let holds_files = self.side_panel.open
            && self.side_panel.view == PanelView::Files
            && self.active_document_section(cx).is_none();
        if self.ceteris_files_panel_open() && !holds_files {
            log::info!(
                "ceteris files card closed: the file tree model moved to view={:?} open={}",
                self.side_panel.view,
                self.side_panel.open
            );
            self.ceteris_sidebar_mut().files_card = false;
        }
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[path = "card_tests.rs"]
mod tests;
