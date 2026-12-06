//! The Ceteris window layout (the Electron build's `window-chrome` plus
//! `Sidebar`): tabs on top of the main panel, and the folder sidebar beside it
//! at full height, with the logo and the Local badge above the sidebar column.
//!
//! Key design:
//! - In Pebrel, `tabs_position = top` hid the sidebar because the sidebar held
//!   the tab list. In Ceteris the sidebar holds folders and the bottom cards
//!   (files, skills, memory, prompts, settings), so top mode keeps it.
//! - The title bar row stays one row. Its lead slot (name, Local badge) is as
//!   wide as the sidebar under it, so the first tab starts at the sidebar's
//!   right edge, as in Electron, without moving the sidebar into the title bar.
//!   In a narrow window the lead gives that alignment up first, so the strip
//!   keeps room for one tab and its page buttons.
//! - In this layout the sidebar has no separate TABS list: folders list their
//!   own tabs (`ceteris/folder_sidebar`), and the strip on top shows them all.
//! - The title bar cannot shrink its content (gpui-component's `TitleBar`
//!   keeps the bar at its content width), so anything wider than the budget
//!   pushes the window buttons out of the window. [`ceteris_strip_extras_w`]
//!   is the budget for what Ceteris adds to the row: the quick launch ghost,
//!   other windows' tabs and the shelf box.
//!
//! Do not add keyboard shortcuts here (red line: mouse first).

use gpui::App;

use super::NebulaWorkspace;
use super::top_tabs::{TOP_TAB_LEFT_INSET, TOP_TAB_RESERVED_W};

/// What the strip keeps at least: one tab at its minimum width and the two
/// page buttons around it.
const MIN_STRIP_W: f32 = 160.0 + 2.0 * 22.0;
/// The toolbar right of the strip has gaps and an inset that
/// `TOP_TAB_RESERVED_W` (Pebrel's five 32 px buttons) leaves out.
const TOOLBAR_SLACK_W: f32 = 24.0;
/// Room for one tab of another window (its pill is at most 160 px wide).
const OTHER_TAB_W: f32 = 164.0;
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

    /// Width of the column under the title bar lead with tabs on top: the
    /// sidebar, or the settings list while Settings is open (it replaces the
    /// sidebar there), so the first tab keeps starting at that column's edge
    /// and the Local badge stays by the name. `None` while no column shows.
    pub(super) fn ceteris_top_column_w(&self, cx: &App) -> Option<f32> {
        if self.tabs_position != pebrel_settings::TabsPositionName::Top
            || self.reader_focus_active(cx)
        {
            None
        } else if self.settings_open {
            Some(crate::gpui_shell::settings_pane::SETTINGS_NAV_WIDTH)
        } else {
            (!self.sidebar_collapsed).then_some(self.sidebar_width)
        }
    }

    /// Logical width of the Ceteris items in the top row besides the tabs.
    pub(super) fn ceteris_strip_extras_w(&self, cx: &mut App) -> f32 {
        let ghost = crate::gpui_shell::ceteris::folder_sidebar::rows::top_ghost_width(self, cx);
        let others = super::windowing::ceteris_other_window_tabs(self.runtime_window_id, cx).len();
        let shelf = super::ceteris_shelf::shelf_len(cx) > 0;
        extras_width(ghost, others, shelf)
    }

    /// Width of the title bar lead before the first top tab: the width of the
    /// column under it ([`Self::ceteris_top_column_w`]) less the bar's own
    /// left inset, else the name.
    /// `window_w` and `extras_w` (from [`Self::ceteris_strip_extras_w`]) let
    /// a narrow window take the room back for the strip.
    pub(super) fn ceteris_top_lead_w(&self, window_w: f32, extras_w: f32, cx: &App) -> f32 {
        let name_w = crate::gpui_shell::ceteris::titlebar::top_tabs_width(cx);
        match self.ceteris_top_column_w(cx) {
            Some(column_w) => {
                lead_width(column_w, name_w, window_w - TOP_TAB_RESERVED_W - extras_w)
            },
            None => name_w,
        }
    }
}

fn extras_width(ghost_w: f32, other_tabs: usize, shelf: bool) -> f32 {
    TOOLBAR_SLACK_W
        + ghost_w
        + OTHER_TAB_W * other_tabs as f32
        + if shelf { SHELF_BOX_W } else { 0.0 }
}

/// The lead covers the sidebar column when the strip still keeps
/// [`MIN_STRIP_W`] of the `room` left, and never less than the name needs.
fn lead_width(sidebar_w: f32, name_w: f32, room: f32) -> f32 {
    (sidebar_w - TOP_TAB_LEFT_INSET).min(room - MIN_STRIP_W).max(name_w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lead_matches_the_sidebar_edge_but_keeps_the_name() {
        assert_eq!(lead_width(280.0, 120.0, 2000.0), 272.0);
        assert_eq!(lead_width(100.0, 120.0, 2000.0), 120.0);
    }

    #[test]
    fn a_narrow_window_takes_the_lead_back_for_one_tab() {
        // 500 px of room: the strip keeps 204, so the lead gets 296 at most.
        assert_eq!(lead_width(400.0, 120.0, 500.0), 296.0);
        // Not even the name fits beside the strip: the name still wins.
        assert_eq!(lead_width(400.0, 120.0, 250.0), 120.0);
    }

    #[test]
    fn extras_count_ghost_other_windows_and_shelf() {
        assert_eq!(extras_width(0.0, 0, false), TOOLBAR_SLACK_W);
        assert_eq!(extras_width(110.0, 2, true), TOOLBAR_SLACK_W + 110.0 + 328.0 + 52.0);
    }
}
