//! The Role submenu of a terminal tab (Ceteris ADR-023, ADR-024): Worker, Coordinator or
//! Fintuner. A role is the user's consent for the agent in that tab to control the other
//! tabs of its folder through the ceteris-next-tabs tools; the store is
//! `crate::tab_control` (one store, keyed by pane, the same in every window).
//!
//! Choosing Coordinator or Fintuner renames the tab after the role, as a manual name, and
//! remembers the name it had; choosing Worker clears the role and brings that name back.
//!
//! Do not set roles anywhere but on a user's click (or session restore replaying one).

use gpui::{App, Context, WeakEntity, Window};
use gpui_component::menu::{PopupMenu, PopupMenuItem};

use super::{NebulaWorkspace, WorkspaceTab};
use crate::i18n::Message;
use crate::tab_control::{self, Role};

fn role_label(role: Role) -> Message {
    match role {
        Role::Worker => Message::CeterisTabsWorker,
        Role::Coordinator => Message::CeterisTabsCoordinator,
        Role::Fintuner => Message::CeterisTabsFintuner,
    }
}

impl NebulaWorkspace {
    /// Terminal pane ids of the tab at `ix`; empty for document and settings tabs.
    pub(super) fn tab_terminal_panes(&self, ix: usize) -> Vec<u64> {
        match self.tabs.get(ix) {
            Some(WorkspaceTab::Terminal { panes, .. }) => {
                panes.iter().map(|pane| pane.id).collect()
            },
            _ => Vec::new(),
        }
    }

    /// The tab's role: the role every pane shares, else Worker.
    pub(super) fn tab_role(&self, ix: usize) -> Role {
        let panes = self.tab_terminal_panes(ix);
        let Some(first) = panes.first().map(|pane| tab_control::role(*pane)) else {
            return Role::Worker;
        };
        if panes.iter().all(|pane| tab_control::role(*pane) == first) {
            first
        } else {
            Role::Worker
        }
    }

    /// Sets the role of every pane of tab `ix` and renames the tab after it.
    pub(super) fn set_tab_role(&mut self, ix: usize, role: Role, cx: &mut Context<Self>) {
        let panes = self.tab_terminal_panes(ix);
        if panes.is_empty() {
            return;
        }
        for pane in &panes {
            tab_control::set_role(*pane, role);
        }
        if let Some(meta) = self.tab_meta.get_mut(ix) {
            apply_role_name(meta, role);
        }
        log::info!("tab role: tab={ix} panes={panes:?} role={role:?}");
        self.ceteris_tour_role_set(ix, role, cx);
        cx.notify();
    }

    /// Sets the role of the tab holding `pane_id` (the Fintuner shortcut, ADR-024).
    pub(crate) fn set_pane_tab_role(&mut self, pane_id: u64, role: Role, cx: &mut Context<Self>) {
        match self.tab_of_pane(pane_id) {
            Some(ix) => self.set_tab_role(ix, role, cx),
            None => log::warn!("tab role: pane {pane_id} has no tab; role {role:?} not set"),
        }
    }

    /// The Role submenu for the tab menu; `None` for tabs without a terminal.
    pub(super) fn role_menu_item(
        &self,
        ix: usize,
        language: crate::display::UiLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<PopupMenuItem> {
        if self.tab_terminal_panes(ix).is_empty() {
            return None;
        }
        let current = self.tab_role(ix);
        let workspace: WeakEntity<Self> = cx.entity().downgrade();
        let submenu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for role in Role::ALL {
                let workspace = workspace.clone();
                menu = menu.item(
                    PopupMenuItem::new(language.text(role_label(role)))
                        .checked(role == current)
                        .on_click(move |_, _, cx: &mut App| {
                            let Some(workspace) = workspace.upgrade() else { return };
                            workspace
                                .update(cx, |workspace, cx| workspace.set_tab_role(ix, role, cx));
                        }),
                );
            }
            menu
        });
        Some(PopupMenuItem::submenu(language.text(Message::CeterisTabsRole), submenu))
    }
}

impl NebulaWorkspace {
    /// The Ceteris state of tab `ix` for the session snapshot, `None` for a plain tab.
    pub(super) fn ceteris_tab_state(
        &self,
        ix: usize,
        cx: &App,
    ) -> Option<crate::ceteris::tab_state::CeterisTabState> {
        use crate::ceteris::tab_state::{CeterisPaneState, CeterisTabState, PriorName, role_id};
        let Some(WorkspaceTab::Terminal { panes, tree, .. }) = self.tabs.get(ix) else {
            return None;
        };
        let panes = tree
            .leaves()
            .into_iter()
            .map(|id| {
                let bell = panes
                    .iter()
                    .find(|pane| pane.id == id)
                    .is_some_and(|pane| pane.view.read(cx).ceteris_bell());
                CeterisPaneState { role: role_id(tab_control::role(id)).map(str::to_owned), bell }
            })
            .collect();
        let role_prior_name = self
            .tab_meta
            .get(ix)
            .and_then(|meta| meta.role_prior_name.clone())
            .map(|name| PriorName { name });
        CeterisTabState { panes, role_prior_name }.non_empty()
    }

    /// Replays a snapshot's roles and bells on the freshly restored tab `ix`. The role
    /// name is already in `custom_name`; only the name from before it comes back here.
    pub(super) fn apply_ceteris_tab_state(
        &mut self,
        ix: usize,
        state: Option<&crate::ceteris::tab_state::CeterisTabState>,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = state else { return };
        let Some(WorkspaceTab::Terminal { panes, tree, .. }) = self.tabs.get(ix) else { return };
        let leaves = tree.leaves();
        let views: Vec<_> = leaves
            .iter()
            .map(|id| panes.iter().find(|pane| pane.id == *id).map(|pane| pane.view.clone()))
            .collect();
        for ((id, view), saved) in leaves.iter().zip(views).zip(&state.panes) {
            let role = crate::ceteris::tab_state::parse_role(saved.role.as_deref());
            if role != Role::Worker {
                tab_control::set_role(*id, role);
            }
            if saved.bell
                && let Some(view) = view
            {
                view.update(cx, |view, cx| view.set_ceteris_bell(true, cx));
            }
        }
        if let Some(meta) = self.tab_meta.get_mut(ix) {
            meta.role_prior_name = state.role_prior_name.clone().map(|prior| prior.name);
        }
        log::info!("tab role: restored tab={ix} panes={}", state.panes.len());
    }
}

/// Renames a tab after its role; Worker brings back the name from before the first role.
fn apply_role_name(meta: &mut super::TabMeta, role: Role) {
    match role.tab_name() {
        Some(name) => {
            // Keep the name from before the first role, not a previous role's name.
            if meta.role_prior_name.is_none() {
                meta.role_prior_name = Some(meta.custom_name.clone());
            }
            meta.custom_name = Some(name.to_owned());
        },
        None => {
            if let Some(prior) = meta.role_prior_name.take() {
                meta.custom_name = prior;
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_renames_the_tab_and_worker_brings_the_old_name_back() {
        let mut meta =
            super::super::TabMeta { custom_name: Some("docs".into()), ..Default::default() };
        apply_role_name(&mut meta, Role::Coordinator);
        assert_eq!(meta.custom_name.as_deref(), Some("Coordinator"));
        apply_role_name(&mut meta, Role::Fintuner);
        assert_eq!(meta.custom_name.as_deref(), Some("Fintuner"));
        apply_role_name(&mut meta, Role::Worker);
        assert_eq!(meta.custom_name.as_deref(), Some("docs"), "the name before the first role");
        assert!(meta.role_prior_name.is_none());
    }

    #[test]
    fn an_automatic_name_comes_back_automatic() {
        let mut meta = super::super::TabMeta::default();
        apply_role_name(&mut meta, Role::Coordinator);
        apply_role_name(&mut meta, Role::Worker);
        assert_eq!(meta.custom_name, None);
        // Worker on a tab that never had a role leaves its name alone.
        meta.custom_name = Some("mine".into());
        apply_role_name(&mut meta, Role::Worker);
        assert_eq!(meta.custom_name.as_deref(), Some("mine"));
    }

    #[test]
    fn coordinator_and_fintuner_control_tabs() {
        assert!(!Role::Worker.controls_tabs());
        assert!(Role::Coordinator.controls_tabs() && Role::Fintuner.controls_tabs());
    }
}
