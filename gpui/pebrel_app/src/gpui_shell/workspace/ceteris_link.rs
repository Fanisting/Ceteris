//! `NebulaWorkspace` side of Ceteris Link host windows: keep the window's
//! remote tabs in step with the host, and open new tabs on the host.
//!
//! A host window holds one tab per host tab, its splits mirrored
//! (`ceteris/link/mirror.rs`), every pane a `TerminalLaunch::Link`. The
//! [`Mirror`] (host tab to local panes) lives in the service; a local id of 0
//! marks a pane the user closed here whose close the host has not confirmed
//! yet, so the next sync does not count it twice.
//!
//! Do not start connections or read settings here; `ceteris/link_service.rs`
//! owns both.

use std::collections::{HashMap, HashSet};

use gpui::{Context, Window};

use pebrel_split::{SplitDirection, SplitTree};

use super::{NebulaWorkspace, TabMeta, WorkspaceTab};
use crate::ceteris::link::message::LinkTab;
use crate::ceteris::link::{connections, mirror};
use crate::runtime_api::{RuntimeLayout, RuntimeSplitDirection};
use crate::gpui_shell::terminal::view::TerminalLaunch;
use crate::i18n::Message;

/// The host tabs a window mirrors, by host tab id.
#[derive(Clone, Debug, Default)]
pub(crate) struct Mirror {
    tabs: HashMap<String, MirroredTab>,
}

#[derive(Clone, Debug)]
struct MirroredTab {
    /// `mirror::signature` of the layout it was built from.
    signature: String,
    /// The host window holding the tab (for `pane.close`).
    window: u64,
    /// Host pane to local pane; 0 once the user closed it here.
    panes: HashMap<u64, u64>,
}

impl Mirror {
    /// The local pane showing host pane `remote`.
    pub(crate) fn local_pane(&self, remote: u64) -> Option<u64> {
        self.tabs.values().find_map(|tab| tab.panes.get(&remote).copied()).filter(|id| *id != 0)
    }
}

/// Closes a pane on the host; a refusal goes to the log (the tab is gone here).
fn close_on_host(host: &str, host_window: u64, remote: u64) {
    let Some(connection) = connections::get(host) else { return };
    let reply = connection
        .command("pane.close", serde_json::json!({ "window_id": host_window, "pane_id": remote }));
    let host = host.to_owned();
    let _ = std::thread::Builder::new().name("ceteris-link-close".into()).spawn(move || {
        if let Ok(Err(error)) = reply.recv() {
            log::warn!("link: closing pane {remote} on {host} failed: {error}");
        }
    });
}

impl NebulaWorkspace {
    /// Opens the settings page (the badge menu's "Link settings...").
    pub(crate) fn ceteris_open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings_open {
            self.toggle_settings(window, cx);
        }
    }

    fn live_pane_ids(&self) -> HashSet<u64> {
        self.tabs
            .iter()
            .filter_map(|tab| match tab {
                WorkspaceTab::Terminal { panes, .. } => Some(panes.iter().map(|pane| pane.id)),
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// Opens, rebuilds, renames and closes remote tabs so this window mirrors
    /// the host's `tabs`, and closes on the host the panes the user closed
    /// here. Returns the updated mirror.
    pub(crate) fn ceteris_link_sync(
        &mut self,
        host: &str,
        label: &str,
        tabs: &[LinkTab],
        mut state: Mirror,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Mirror {
        let live = self.live_pane_ids();
        let wanted: Vec<(&LinkTab, RuntimeLayout)> =
            tabs.iter().filter_map(|tab| mirror::tab_layout(tab).map(|layout| (tab, layout))).collect();
        // Panes the user closed here: close them on the host, once.
        for mirrored in state.tabs.values_mut() {
            for (remote, local) in &mut mirrored.panes {
                if *local != 0 && !live.contains(local) {
                    close_on_host(host, mirrored.window, *remote);
                    *local = 0;
                }
            }
        }
        // Tabs that left the host.
        let gone: Vec<String> = state
            .tabs
            .keys()
            .filter(|id| !wanted.iter().any(|(tab, _)| &tab.id == *id))
            .cloned()
            .collect();
        for id in gone {
            if let Some(mirrored) = state.tabs.remove(&id) {
                self.close_mirrored(&mirrored, window, cx);
            }
        }
        for (tab, layout) in &wanted {
            let signature = mirror::signature(layout);
            let title = if tab.title.is_empty() { label.to_owned() } else { tab.title.clone() };
            if let Some(mirrored) = state.tabs.get(&tab.id)
                && mirrored.signature == signature
            {
                self.rename_mirrored(mirrored, &title, cx);
                continue;
            }
            // New, or the host changed its splits: build the tab, then close
            // the old one, so the window never runs empty.
            let old = state.tabs.remove(&tab.id);
            let at = old
                .as_ref()
                .and_then(|m| self.mirrored_index(m))
                .map_or(self.tabs.len(), |ix| ix + 1);
            let built = self.build_mirrored(host, &title, tab.window, layout, signature, at, window, cx);
            if let Some(old) = old {
                self.close_mirrored(&old, window, cx);
            }
            state.tabs.insert(tab.id.clone(), built);
        }
        state
    }

    fn mirrored_index(&self, mirrored: &MirroredTab) -> Option<usize> {
        mirrored.panes.values().filter(|local| **local != 0).find_map(|local| self.tab_of_pane(*local))
    }

    fn close_mirrored(&mut self, mirrored: &MirroredTab, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.mirrored_index(mirrored) {
            self.close_tab(ix, window, cx);
        }
    }

    fn rename_mirrored(&mut self, mirrored: &MirroredTab, title: &str, cx: &mut Context<Self>) {
        let Some(ix) = self.mirrored_index(mirrored) else { return };
        let name = (!title.is_empty()).then(|| title.to_owned());
        if let Some(meta) = self.tab_meta.get_mut(ix)
            && meta.custom_name != name
        {
            meta.custom_name = name;
            cx.notify();
        }
    }

    /// Builds one client tab whose splits mirror `layout`, at index `at`.
    #[allow(clippy::too_many_arguments)]
    fn build_mirrored(
        &mut self,
        host: &str,
        title: &str,
        host_window: u64,
        layout: &RuntimeLayout,
        signature: String,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> MirroredTab {
        let grid = self.inherited_grid(cx);
        let mut panes = Vec::new();
        let mut map = HashMap::new();
        let target = MirrorTarget { host, title, grid };
        let tree = self.mirror_tree(&target, layout, &mut panes, &mut map, window, cx);
        let focused = tree.first_leaf();
        let tab = WorkspaceTab::Terminal { tree, panes, focused, zoomed: false, broadcast: false };
        let meta = TabMeta {
            launch: Some(crate::session::LaunchSession::Default),
            custom_name: (!title.is_empty()).then(|| title.to_owned()),
            born: Some(std::time::Instant::now()),
            ..TabMeta::default()
        };
        let at = at.min(self.tabs.len());
        self.insert_tab_at(at, tab, meta);
        self.active = at;
        self.reveal_active_tab();
        self.focus_active(window, cx);
        cx.notify();
        MirroredTab { signature, window: host_window, panes: map }
    }

    fn mirror_tree(
        &mut self,
        target: &MirrorTarget<'_>,
        layout: &RuntimeLayout,
        panes: &mut Vec<super::TerminalPane>,
        map: &mut HashMap<u64, u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SplitTree<u64> {
        match layout {
            RuntimeLayout::Pane { pane_id } => {
                let launch = TerminalLaunch::Link {
                    host: target.host.to_owned(),
                    pane: *pane_id,
                    label: target.title.to_owned(),
                };
                let pane = self.new_pane(target.grid, launch, None, window, cx);
                let local = pane.id;
                map.insert(*pane_id, local);
                panes.push(pane);
                SplitTree::Leaf(local)
            },
            RuntimeLayout::Split { direction, ratio, first, second } => {
                let first = self.mirror_tree(target, first, panes, map, window, cx);
                let second = self.mirror_tree(target, second, panes, map, window, cx);
                SplitTree::Split {
                    direction: match direction {
                        RuntimeSplitDirection::LeftRight => SplitDirection::LeftRight,
                        RuntimeSplitDirection::TopBottom => SplitDirection::TopBottom,
                    },
                    ratio: ratio.clamp(0.05, 0.95),
                    preview_ratio: None,
                    dragging: false,
                    first: Box::new(first),
                    second: Box::new(second),
                }
            },
        }
    }

    /// In a host window, "+" opens the tab on the host. Returns false in a
    /// local window, where the caller opens a local tab as usual.
    pub(super) fn ceteris_link_add_terminal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let me = cx.entity();
        // Workspace tests run without the Link service: every window is local.
        let Some(service) = cx.try_global::<crate::gpui_shell::ceteris::link_service::LinkService>() else {
            return false;
        };
        let Some(host) = service.view_of(&me).map(str::to_owned) else { return false };
        let target = service
            .hosts
            .get(&host)
            .and_then(|view| view.tabs.iter().find(|tab| tab.active).or(view.tabs.first()))
            .map(|tab| tab.window);
        let language = crate::gpui_shell::config::ui_language(cx);
        let Some(connection) = connections::get(&host) else {
            let error = language.text(Message::CeterisLinkStateOff).to_owned();
            let text = language.format(Message::CeterisLinkHostTabFailed, &[("host", &host), ("error", &error)]);
            crate::gpui_shell::toast::toast(window, cx, crate::display::ToastKind::Warning, text);
            return true;
        };
        let params = match target {
            Some(window_id) => serde_json::json!({ "window_id": window_id }),
            None => serde_json::json!({}),
        };
        let reply = connection.command("tab.new", params);
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { reply.recv() }).await;
            let error = match result {
                Ok(Ok(_)) => return,
                Ok(Err(error)) => error,
                Err(_) => "the connection closed".to_owned(),
            };
            let _ = this.update_in(cx, |_, window, cx| {
                let text = language
                    .format(Message::CeterisLinkHostTabFailed, &[("host", &host), ("error", &error)]);
                crate::gpui_shell::toast::toast(window, cx, crate::display::ToastKind::Warning, text);
            });
        })
        .detach();
        true
    }
}

/// Where the panes of one mirrored tab come from and how they start.
struct MirrorTarget<'a> {
    host: &'a str,
    title: &'a str,
    grid: (u16, u16),
}
