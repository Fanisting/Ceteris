//! The Coordinator tick in a terminal tab's menu: the user's consent for the agent in that
//! tab to control the other tabs of its folder through the ceteris-next-tabs tools (Ceteris
//! ADR-024). The role itself lives in `crate::tab_control`.
//!
//! This is the minimal switch the agent tools need. The full Role submenu (Worker,
//! Coordinator, Fintuner), the coordinator row above the tabs and renaming the tab after
//! its role belong to the roles feature; it replaces this item.
//!
//! Do not set roles anywhere but on a user's click.

use gpui::{App, Context, WeakEntity};
use gpui_component::menu::PopupMenuItem;

use super::{NebulaWorkspace, WorkspaceTab};
use crate::i18n::Message;
use crate::tab_control::{self, Role};

impl NebulaWorkspace {
    /// Terminal pane ids of the tab at `ix`; empty for document and settings tabs.
    fn tab_terminal_panes(&self, ix: usize) -> Vec<u64> {
        match self.tabs.get(ix) {
            Some(WorkspaceTab::Terminal { panes, .. }) => {
                panes.iter().map(|pane| pane.id).collect()
            },
            _ => Vec::new(),
        }
    }

    /// The Coordinator item for the tab menu, ticked when every pane of the tab already is
    /// one; `None` for tabs without a terminal.
    pub(super) fn coordinator_menu_item(
        &self,
        ix: usize,
        language: crate::display::UiLanguage,
        cx: &Context<Self>,
    ) -> Option<PopupMenuItem> {
        let panes = self.tab_terminal_panes(ix);
        if panes.is_empty() {
            return None;
        }
        let checked = panes.iter().all(|pane| tab_control::role(*pane) == Role::Coordinator);
        let workspace: WeakEntity<Self> = cx.entity().downgrade();
        Some(
            PopupMenuItem::new(language.text(Message::CeterisTabsCoordinator))
                .checked(checked)
                .on_click(move |_, _, cx: &mut App| {
                    let Some(workspace) = workspace.upgrade() else { return };
                    workspace.update(cx, |workspace, cx| {
                        // The tab may have gained or lost panes since the menu opened.
                        let role = if checked { Role::Worker } else { Role::Coordinator };
                        for pane in workspace.tab_terminal_panes(ix) {
                            tab_control::set_role(pane, role);
                        }
                        cx.notify();
                    });
                }),
        )
    }
}
