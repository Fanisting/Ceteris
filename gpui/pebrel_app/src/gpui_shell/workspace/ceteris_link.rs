//! `NebulaWorkspace` side of Ceteris Link host windows: keep the window's
//! remote tabs in step with the host, and open new tabs on the host.
//!
//! A host window holds one tab per host pane (`TerminalLaunch::Link`). The
//! pane map (host pane to local pane) lives in the service; a local id of 0
//! marks a pane whose tab the user closed here and whose close the host has
//! not confirmed yet, so the next sync does not open it again.
//!
//! Do not start connections or read settings here; `ceteris/link_service.rs`
//! owns both.

use std::collections::{HashMap, HashSet};

use gpui::{Context, Window};

use super::{NebulaWorkspace, WorkspaceTab};
use crate::ceteris::link::connections;
use crate::gpui_shell::terminal::view::TerminalLaunch;
use crate::i18n::Message;

/// A host pane a window should show: (host pane, host window, title).
pub(crate) type WantedPane = (u64, u64, String);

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

    /// Opens, closes and forgets remote tabs so this window shows `wanted`.
    /// Returns the updated pane map.
    pub(crate) fn ceteris_link_sync(
        &mut self,
        host: &str,
        label: &str,
        wanted: &[WantedPane],
        mut map: HashMap<u64, u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> HashMap<u64, u64> {
        let live = self.live_pane_ids();
        let wanted_ids: HashSet<u64> = wanted.iter().map(|(id, _, _)| *id).collect();
        let mut left_host = Vec::new();
        let mut closed_here = Vec::new();
        map.retain(|remote, local| {
            if !wanted_ids.contains(remote) {
                if *local != 0 && live.contains(local) {
                    left_host.push(*local);
                }
                return false;
            }
            if *local != 0 && !live.contains(local) {
                closed_here.push(*remote);
                *local = 0;
            }
            true
        });
        for local in left_host {
            if let Some(tab) = self.tab_of_pane(local) {
                self.close_pane(tab, local, window, cx);
            }
        }
        if let Some(connection) = connections::get(host) {
            for remote in closed_here {
                let host_window = wanted.iter().find(|(id, _, _)| *id == remote).map(|(_, w, _)| *w);
                let params = serde_json::json!({ "window_id": host_window, "pane_id": remote });
                let reply = connection.command("pane.close", params);
                let host = host.to_owned();
                // Report a refused close in the log; the tab is gone here anyway.
                let _ = std::thread::Builder::new().name("ceteris-link-close".into()).spawn(move || {
                    if let Ok(Err(error)) = reply.recv() {
                        log::warn!("link: closing pane {remote} on {host} failed: {error}");
                    }
                });
            }
        }
        for (remote, _, title) in wanted {
            if map.contains_key(remote) {
                continue;
            }
            let label = if title.is_empty() { label.to_owned() } else { title.clone() };
            let launch = TerminalLaunch::Link { host: host.to_owned(), pane: *remote, label };
            self.open_remote_tab(launch, crate::session::LaunchSession::Default, window, cx);
            if let Some(local) = self.active_terminal_pane_id() {
                map.insert(*remote, local);
            }
        }
        // Remote tabs carry the host's tab names.
        for (remote, _, title) in wanted {
            let Some(&local) = map.get(remote).filter(|local| **local != 0) else { continue };
            let Some(ix) = self.tab_of_pane(local) else { continue };
            let name = (!title.is_empty()).then(|| title.clone());
            if let Some(meta) = self.tab_meta.get_mut(ix)
                && meta.custom_name != name
            {
                meta.custom_name = name;
                cx.notify();
            }
        }
        map
    }

    /// In a host window, "+" opens the tab on the host. Returns false in a
    /// local window, where the caller opens a local tab as usual.
    pub(super) fn ceteris_link_add_terminal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let me = cx.entity();
        let service = crate::gpui_shell::ceteris::link_service::service(cx);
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
