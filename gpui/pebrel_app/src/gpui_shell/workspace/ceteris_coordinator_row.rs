//! The coordinator row (ADR-023, amended 2026-11-17): tabs with a role
//! (Coordinator or Fintuner) move out of the TABS list into their own row
//! above it, so the agents that supervise the others stay in one place.
//!
//! Rules from the Electron build (`MainPane.tsx`):
//! - Only the selected folder's role tabs, the same set the TABS list would
//!   show (`folder_sidebar::shown_tabs`); other folders do not show them.
//! - Tab order, so a new terminal never moves them; one tab never shows twice.
//! - The row is absent while the folder has no role tab.
//!
//! Hooks in `workspace/sidebar.rs`: the row goes right above the TABS header,
//! and the TABS list skips the tabs [`NebulaWorkspace::ceteris_in_coordinator_row`]
//! names. Click selects the tab, right click opens its tab menu (Role is
//! there to make it a Worker again).
//! With tabs on top there is no TABS list and each folder lists all its tabs,
//! role tabs included, so the sidebar leaves the row out.
//!
//! Do not decide roles here: `tab_role.rs` and `crate::tab_control` own them.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};
use gpui_component::{ActiveTheme as _, h_flex};

use super::NebulaWorkspace;
use crate::gpui_shell::terminal::view::SidebarActivity;
use crate::i18n::Message;
use crate::tab_control::Role;

/// How many of `len` tabs the TABS list shows, given which ones it lists.
fn listed_count(len: usize, listed: impl Fn(usize) -> bool) -> usize {
    (0..len).filter(|&ix| listed(ix)).count()
}

impl NebulaWorkspace {
    /// The TABS count chip: the tabs the list shows, which are the selected
    /// folder's (`folder_sidebar::shown_tabs`) minus the role tabs in this row.
    pub(super) fn ceteris_tabs_list_count(&self) -> usize {
        let shown = crate::gpui_shell::ceteris::folder_sidebar::shown_tabs(self);
        listed_count(self.tabs.len(), |ix| {
            crate::gpui_shell::ceteris::folder_sidebar::tab_shown(shown.as_ref(), ix)
                && !self.ceteris_in_coordinator_row(ix)
        })
    }

    /// Whether tab `ix` shows in the coordinator row instead of the TABS list.
    pub(super) fn ceteris_in_coordinator_row(&self, ix: usize) -> bool {
        self.tab_role(ix) != Role::Worker
    }

    /// The row, or `None` while the selected folder has no role tab.
    pub(super) fn render_ceteris_coordinator_row(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = crate::gpui_shell::ceteris::folder_sidebar::shown_tabs(self);
        let tabs: Vec<usize> = (0..self.tabs.len())
            .filter(|&ix| {
                crate::gpui_shell::ceteris::folder_sidebar::tab_shown(shown.as_ref(), ix)
                    && self.ceteris_in_coordinator_row(ix)
            })
            .collect();
        if tabs.is_empty() {
            return None;
        }
        let dark = cx.theme().is_dark();
        let theme = cx.theme();
        let (strip, active_bg, active_fg, fg, hover) = (
            theme.secondary,
            theme.sidebar_accent,
            theme.sidebar_accent_foreground,
            theme.foreground,
            theme.list_hover,
        );
        let (primary, warning, danger) = (theme.primary, theme.warning, theme.danger);
        let pills: Vec<AnyElement> = tabs
            .into_iter()
            .map(|ix| {
                let presentation = self.tab_presentation(ix, cx, dark);
                let active = ix == self.active;
                let dot = match presentation.activity {
                    SidebarActivity::Running | SidebarActivity::Paused => Some(primary),
                    SidebarActivity::Attention | SidebarActivity::WaitingInput => Some(warning),
                    SidebarActivity::Done | SidebarActivity::Completed => {
                        Some(primary.opacity(0.6))
                    },
                    SidebarActivity::CommandFailed | SidebarActivity::Failed => Some(danger),
                    SidebarActivity::Idle => None,
                };
                h_flex()
                    .id(("ceteris-coordinator-tab", ix))
                    .debug_selector(move || format!("ceteris-coordinator-tab-{ix}"))
                    .h(px(28.0))
                    .px_2()
                    .gap_1p5()
                    .items_center()
                    .rounded(crate::gpui_shell::ceteris::look::block_radius())
                    .text_size(px(crate::gpui_shell::ceteris::look::BLOCK_TEXT))
                    .text_color(if active { active_fg } else { fg })
                    .when(active, |pill| pill.bg(active_bg))
                    .when(!active, |pill| pill.hover(move |style| style.bg(hover)))
                    .cursor_pointer()
                    .children(dot.map(|color| div().size(px(6.0)).rounded_full().bg(color)))
                    .child(div().truncate().max_w(px(160.0)).child(presentation.title))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.activate_tab(ix, window, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_tab_context_menu(ix, event.position, window, cx);
                        }),
                    )
                    .into_any_element()
            })
            .collect();
        Some(
            h_flex()
                .id("ceteris-coordinator-row")
                .debug_selector(|| "ceteris-coordinator-row".to_owned())
                .w_full()
                .flex_wrap()
                .gap_1()
                .p_1()
                .rounded(crate::gpui_shell::ceteris::look::block_radius())
                .bg(strip)
                .tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(
                        crate::gpui_shell::config::ui_language(cx)
                            .text(Message::CeterisCoordinatorRowTooltip),
                    )
                    .build(window, cx)
                })
                .children(pills)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn count_follows_the_listed_tabs_only() {
        assert_eq!(super::listed_count(0, |_| true), 0);
        assert_eq!(super::listed_count(4, |_| true), 4);
        // Tab 1 sits in the coordinator row, tab 3 belongs to another folder.
        assert_eq!(super::listed_count(4, |ix| ix != 1 && ix != 3), 2);
    }
}
