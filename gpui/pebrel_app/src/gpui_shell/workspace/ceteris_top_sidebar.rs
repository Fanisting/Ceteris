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
//! - In this layout the sidebar has no separate TABS list: folders list their
//!   own tabs (`ceteris/folder_sidebar`), and the strip on top shows them all.
//!
//! Do not add keyboard shortcuts here (red line: mouse first).

use gpui::App;

use super::NebulaWorkspace;

impl NebulaWorkspace {
    /// Tabs on top with the sidebar showing next to the main panel.
    pub(crate) fn ceteris_top_sidebar(&self, cx: &App) -> bool {
        self.tabs_position == pebrel_settings::TabsPositionName::Top
            && !self.sidebar_collapsed
            && !self.settings_open
            && !self.reader_focus_active(cx)
    }

    /// Width of the title bar lead before the first top tab: the sidebar's
    /// width while it shows (less the bar's own left inset), else the name.
    pub(super) fn ceteris_top_lead_w(&self, cx: &App) -> f32 {
        let name_w = crate::gpui_shell::ceteris::titlebar::top_tabs_width(cx);
        if self.ceteris_top_sidebar(cx) {
            lead_width(self.sidebar_width, name_w)
        } else {
            name_w
        }
    }
}

/// The lead covers the sidebar column, never less than the name needs.
fn lead_width(sidebar_w: f32, name_w: f32) -> f32 {
    (sidebar_w - super::top_tabs::TOP_TAB_LEFT_INSET).max(name_w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lead_matches_the_sidebar_edge_but_keeps_the_name() {
        assert_eq!(lead_width(280.0, 120.0), 272.0);
        assert_eq!(lead_width(100.0, 120.0), 120.0);
    }
}
