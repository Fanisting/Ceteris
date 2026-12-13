//! The Ceteris window layout (the Electron build's `window-chrome` plus
//! `Sidebar`): tabs on top of the main panel, and the folder sidebar beside it
//! at full height, with the logo and the Local badge above the sidebar column.
//!
//! Key design:
//! - In Pebrel, `tabs_position = top` hid the sidebar because the sidebar held
//!   the tab list. In Ceteris the sidebar holds folders and the bottom cards
//!   (files, skills, memory, prompts, settings), so top mode keeps it.
//! - Two rows, as in Electron: the title bar spans the window (name, Local
//!   badge, tools, window buttons), and the tabs sit in their own row at the
//!   top of the main panel, right of the sidebar (`.tab-bar` in
//!   `.main-pane`). In Settings the row sits right of the settings list.
//! - In this layout the sidebar has no separate TABS list: folders list their
//!   own tabs (`ceteris/folder_sidebar`), and the tab row shows them all.
//! - Tabs have a fixed width from the panel's width, so the row budgets it:
//!   [`ceteris_strip_extras_w`] counts what Ceteris adds to the row (the
//!   quick launch ghost, other windows' tabs and the shelf box), and the panel
//!   width comes from the bounds the last frame laid out.
//!
//! Do not add keyboard shortcuts here (red line: mouse first).

use gpui::{App, Window};

use super::NebulaWorkspace;
use super::top_tabs::{TOP_STRIP_RESERVED_W, TOP_TAB_LEFT_INSET};

/// Gaps between the row's items that `TOP_STRIP_RESERVED_W` leaves out.
const TOOLBAR_SLACK_W: f32 = 24.0;
/// Room for one tab of another window (its pill is at most 160 px wide).
const OTHER_TAB_W: f32 = 164.0;
/// Radius of the main panel's top left corner beside the sidebar: the card
/// radius (option B), since the main panel is the largest card in the window.
const PANEL_CORNER: f32 = crate::gpui_shell::ceteris::look::CARD_RADIUS;
/// Room for the shelf's grey box.
const SHELF_BOX_W: f32 = 52.0;

impl NebulaWorkspace {
    /// Tabs on top with the sidebar showing next to the main panel.
    pub(crate) fn ceteris_top_sidebar(&self, cx: &App) -> bool {
        self.tabs_position == pebrel_settings::TabsPositionName::Top
            && !self.sidebar_collapsed
            && !self.settings_open
            && !self.reader_focus_active(cx)
    }

    /// Left edge and width of the panel the tab row sits in: right of the
    /// settings list while Settings is open, else the terminal card as the
    /// last frame laid it out (before the first frame: right of the sidebar).
    pub(crate) fn ceteris_top_strip_span(&self, window: &Window, cx: &App) -> (f32, f32) {
        let window_w = f32::from(window.viewport_size().width);
        if self.settings_open {
            let nav_w = crate::gpui_shell::settings_pane::SETTINGS_NAV_WIDTH;
            return (nav_w, window_w - nav_w);
        }
        if let Some(pane) = self.window_backdrop.pane_bounds() {
            let margin = crate::gpui_shell::theme::PaneCardStyle::current(cx).margin;
            let left = f32::from(pane.origin.x) + margin.left;
            return (left, f32::from(pane.size.width) - margin.left - margin.right);
        }
        let left = if self.ceteris_top_sidebar(cx) { self.sidebar_width } else { 0.0 };
        (left, window_w - left)
    }

    /// Left edge of the tab viewport (before any page button) and the width
    /// the tabs may fill, given `extras_w` from [`Self::ceteris_strip_extras_w`].
    pub(super) fn ceteris_top_strip_capacity(
        &self,
        window: &Window,
        extras_w: f32,
        cx: &mut App,
    ) -> (f32, f32) {
        let (left, width) = self.ceteris_top_strip_span(window, cx);
        let shelf = if super::ceteris_shelf::shelf_len(cx) > 0 { SHELF_BOX_W } else { 0.0 };
        (left + TOP_TAB_LEFT_INSET + shelf, strip_capacity(width, extras_w))
    }

    /// The main panel's rounded top left corner, where it meets the sidebar
    /// and the title bar: only beside the sidebar, and only for a square
    /// card (a rounded card has its own corners).
    pub(super) fn ceteris_panel_corner(&self, cx: &App) -> Option<f32> {
        let square = crate::gpui_shell::theme::PaneCardStyle::current(cx).radius <= 0.0;
        (self.ceteris_top_sidebar(cx) && square).then_some(PANEL_CORNER)
    }

    /// Top of the seams beside the main panel (the sidebar's and the right
    /// panel's resize lines): under the title bar with tabs on top, where the
    /// title bar is one band across the window, else the window top.
    pub(super) fn ceteris_seam_top(&self, window: &Window) -> f32 {
        if self.tabs_position == pebrel_settings::TabsPositionName::Top {
            super::window_titlebar::effective_title_bar_height(
                self.density,
                crate::platform::window_chrome::layout(window),
            )
        } else {
            0.0
        }
    }

    /// Logical width of the Ceteris items in the top row besides the tabs.
    pub(super) fn ceteris_strip_extras_w(&self, cx: &mut App) -> f32 {
        let ghost = crate::gpui_shell::ceteris::folder_sidebar::rows::top_ghost_width(self, cx);
        let others = super::windowing::ceteris_other_window_tabs(self.runtime_window_id, cx).len();
        let shelf = super::ceteris_shelf::shelf_len(cx) > 0;
        extras_width(ghost, others, shelf)
    }
}

fn extras_width(ghost_w: f32, other_tabs: usize, shelf: bool) -> f32 {
    TOOLBAR_SLACK_W
        + ghost_w
        + OTHER_TAB_W * other_tabs as f32
        + if shelf { SHELF_BOX_W } else { 0.0 }
}

/// Room the tabs may fill in a panel `panel_w` wide; never below one tab.
fn strip_capacity(panel_w: f32, extras_w: f32) -> f32 {
    (panel_w - TOP_STRIP_RESERVED_W - extras_w).max(160.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_fill_the_panel_less_its_buttons_but_keep_one_tab() {
        assert_eq!(strip_capacity(1000.0, 100.0), 1000.0 - TOP_STRIP_RESERVED_W - 100.0);
        assert_eq!(strip_capacity(200.0, 100.0), 160.0);
    }

    #[test]
    fn extras_count_ghost_other_windows_and_shelf() {
        assert_eq!(extras_width(0.0, 0, false), TOOLBAR_SLACK_W);
        assert_eq!(extras_width(110.0, 2, true), TOOLBAR_SLACK_W + 110.0 + 328.0 + 52.0);
    }
}
