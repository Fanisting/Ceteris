//! The title bar badge (`link-views`): names the machine this window shows,
//! Local or a host, and opens the menu that switches views.
//!
//! The menu lists Local, then every saved host with its connection state.
//! Picking a host that is not connected connects it first; its window fills
//! in as the host's tabs arrive. The badge also carries the "Link slow" and
//! reconnecting hints (ADR-050) for host windows.
//!
//! Do not keep state here; the service owns views and connections.

use gpui::{AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, div, px};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex};

use super::link_service;
use crate::ceteris::link::client::ClientState;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

pub(crate) fn render(cx: &mut Context<NebulaWorkspace>) -> AnyElement {
    let me = cx.entity();
    let language = crate::gpui_shell::config::ui_language(cx);
    let saved = crate::gpui_shell::config::ceteris(cx).map(|c| c.link.hosts.clone()).unwrap_or_default();
    let service = link_service::service(cx);
    let current = service.view_of(&me).map(str::to_owned);
    let theme = cx.theme();
    let (muted, warning, danger, success) = (theme.muted_foreground, theme.warning, theme.danger, theme.success);
    let name_of = |id: &str| {
        saved
            .iter()
            .find(|h| h.id == id)
            .map(|h| if h.label.is_empty() { h.host.clone() } else { h.label.clone() })
            .unwrap_or_else(|| id.to_owned())
    };
    let (text, dot) = match &current {
        None => (language.text(Message::CeterisLinkBadgeLocal).to_owned(), None),
        Some(host) => {
            let view = service.hosts.get(host);
            let name = name_of(host);
            match view.map(|v| (&v.state, v.laggy)) {
                Some((ClientState::Connected { .. }, false)) => (name, Some(success)),
                Some((ClientState::Connected { .. }, true)) => (
                    format!("{name} · {}", language.text(Message::CeterisLinkBannerSlow)),
                    Some(warning),
                ),
                Some((ClientState::Connecting { .. } | ClientState::Retrying { .. }, _)) => (
                    language.format(Message::CeterisLinkBannerReconnecting, &[("host", &name)]),
                    Some(warning),
                ),
                _ => (name, Some(danger)),
            }
        },
    };
    let entries: Vec<(String, String, bool, String)> = saved
        .iter()
        .map(|host| {
            let view = service.hosts.get(&host.id);
            let state = match view.map(|v| &v.state) {
                Some(ClientState::Connected { .. }) => language.text(Message::CeterisLinkStateConnected),
                Some(ClientState::Connecting { .. } | ClientState::Retrying { .. }) => {
                    language.text(Message::CeterisLinkStateConnecting)
                },
                _ => language.text(Message::CeterisLinkStateOff),
            };
            let label = format!("{}  ({state})", name_of(&host.id));
            (host.id.clone(), label, service.connected(&host.id), name_of(&host.id))
        })
        .collect();
    let local_label = language.text(Message::CeterisLinkMenuLocal).to_owned();
    let settings_label = language.text(Message::CeterisLinkMenuSettings).to_owned();
    let none_label = language.text(Message::CeterisLinkMenuNone).to_owned();
    let hosts_title = language.text(Message::CeterisLinkMenuHosts).to_owned();
    let is_local = current.is_none();
    let menu_owner = me.clone();
    let button = Button::new("ceteris-link-badge")
        .ghost()
        .xsmall()
        .tooltip(language.text(Message::CeterisLinkBadgeTooltip))
        .child(
            h_flex()
                .gap_1()
                .items_center()
                .children(dot.map(|color| div().size(px(6.0)).rounded_full().bg(color)))
                .child(div().text_xs().text_color(muted).child(text)),
        )
        .dropdown_menu(move |mut menu, _, _| {
            let local_owner = menu_owner.clone();
            menu = menu.item(PopupMenuItem::new(local_label.clone()).checked(is_local).on_click(
                move |_, _, cx| link_service::switch_view(&local_owner, None, cx),
            ));
            menu = menu.separator().label(hosts_title.clone());
            if entries.is_empty() {
                menu = menu.item(PopupMenuItem::new(none_label.clone()).disabled(true));
            }
            for (id, label, connected, _) in &entries {
                let (owner, id, connected) = (menu_owner.clone(), id.clone(), *connected);
                let checked = current.as_deref() == Some(id.as_str());
                menu = menu.item(PopupMenuItem::new(label.clone()).checked(checked).on_click(
                    move |_, _, cx| {
                        if !connected {
                            link_service::set_connected(&id, true, cx);
                        }
                        link_service::switch_view(&owner, Some(&id), cx);
                    },
                ));
            }
            let settings_owner = menu_owner.clone();
            menu.separator().item(PopupMenuItem::new(settings_label.clone()).on_click(move |_, window, cx| {
                settings_owner.update(cx, |workspace, cx| workspace.ceteris_open_settings(window, cx));
            }))
        });
    button.into_any_element()
}
