//! The title bar badge (`link-views`, port of Electron `view-menu.ts`): names
//! the machine this window shows (Local, a Link host, or Remote while the
//! sidebar lists remote folders) and opens the menu that switches. It is the
//! only Local | Remote switch: the sidebar has none.
//!
//! Menu, top to bottom: the views that exist (Local, Remote and connected
//! hosts);
//! then saved hosts not connected yet and the saved SSH servers; then Add a
//! Link host, Add a remote folder, and the remote setup guide (ADR-032).
//! Inside a host view only the views are offered: settings, SSH servers and
//! new connections there would act on the wrong machine.
//!
//! Like Electron, the badge always opens its menu, even with nothing set up;
//! the setup guide entry is there for that case. Rendering never reads the
//! disk.
//!
//! Picking a host that is not connected connects it first; its window fills
//! in as the host's tabs arrive (`link_banner.rs` covers the wait). Picking
//! an SSH server switches the sidebar to its remote folders.
//!
//! Do not keep state here; the service owns views and connections.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, AppContext as _, Context, DismissEvent, Entity, EntityId, Focusable as _, Global,
    InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, Subscription,
    Window, anchored, deferred, div, point, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex};

use super::link_service;
use super::remote_folders::Segment;
use crate::ceteris::link::client::ClientState;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

/// `workspace` is the window being drawn; it cannot be read through `cx`
/// while it renders.
pub(crate) fn render(workspace: &NebulaWorkspace, cx: &mut Context<NebulaWorkspace>) -> AnyElement {
    let me = cx.entity();
    let language = crate::gpui_shell::config::ui_language(cx);
    let saved =
        crate::gpui_shell::config::ceteris(cx).map(|c| c.link.hosts.clone()).unwrap_or_default();
    // Workspace tests render without the Link service; then there is no badge.
    let Some(service) = cx.try_global::<link_service::LinkService>() else {
        return div().into_any_element();
    };
    let current = service.view_of(&me).map(str::to_owned);
    let segment = workspace.ceteris_sidebar().segment;
    let theme = cx.theme();
    let (badge_fg, warning, danger, success) =
        (theme.secondary_foreground, theme.warning, theme.danger, theme.success);
    let name_of = |id: &str| {
        saved
            .iter()
            .find(|h| h.id == id)
            .map(|h| if h.label.is_empty() { h.host.clone() } else { h.label.clone() })
            .unwrap_or_else(|| id.to_owned())
    };
    let (text, dot) = match &current {
        None if segment == Segment::Remote => {
            (language.text(Message::CeterisRemoteSegmentRemote).to_owned(), None)
        },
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
    // Views first (Local and connected hosts), then hosts still to connect.
    let mut views: Vec<(String, String)> = Vec::new();
    let mut to_connect: Vec<(String, String)> = Vec::new();
    for host in &saved {
        let state = service.hosts.get(&host.id).map(|v| &v.state);
        match state {
            Some(ClientState::Connected { .. }) => views.push((host.id.clone(), name_of(&host.id))),
            Some(ClientState::Connecting { .. } | ClientState::Retrying { .. }) => {
                let connecting = language.text(Message::CeterisLinkStateConnecting);
                to_connect
                    .push((host.id.clone(), format!("{}  ({connecting})", name_of(&host.id))));
            },
            _ => to_connect.push((host.id.clone(), name_of(&host.id))),
        }
    }
    let label = |message| language.text(message).to_owned();
    let remote_label = label(Message::CeterisRemoteSegmentRemote);
    let (local_label, settings_label, hosts_title, ssh_title) = (
        label(Message::CeterisLinkMenuLocal),
        label(Message::CeterisLinkMenuSettings),
        label(Message::CeterisLinkMenuHosts),
        label(Message::CeterisLinkMenuSsh),
    );
    let (add_link, add_ssh, guide) = (
        label(Message::CeterisLinkMenuAddLink),
        label(Message::CeterisLinkMenuAddSsh),
        label(Message::CeterisLinkMenuSetupGuide),
    );
    let in_host_view = current.is_some();
    let content = h_flex()
        .gap_1()
        .items_center()
        .children(dot.map(|color| div().size(px(6.0)).rounded_full().bg(color)))
        .child(div().text_size(px(super::look::BLOCK_TEXT)).text_color(badge_fg).child(text));
    // A filled chip, so it reads as the switch it is.
    let button = Button::new("ceteris-link-badge")
        .secondary()
        .xsmall()
        .h(px(24.0))
        .px(px(8.0))
        .tooltip(language.text(Message::CeterisLinkBadgeTooltip))
        .child(content);
    let menu_owner = me.clone();
    let build = move |mut menu: PopupMenu| -> PopupMenu {
            let local_owner = menu_owner.clone();
            let local_checked = current.is_none() && segment == Segment::Local;
            menu =
                menu.item(PopupMenuItem::new(local_label.clone()).checked(local_checked).on_click(
                    move |_, _, cx| {
                        local_owner.update(cx, |workspace, cx| {
                            workspace.ceteris_sidebar_mut().segment = Segment::Local;
                            cx.notify();
                        });
                        link_service::switch_view(&local_owner, None, cx);
                    },
                ));
            let remote_owner = menu_owner.clone();
            let remote_checked = current.is_none() && segment == Segment::Remote;
            menu = menu.item(
                PopupMenuItem::new(remote_label.clone()).checked(remote_checked).on_click(
                    move |_, window, cx| {
                        remote_owner.update(cx, |workspace, cx| {
                            workspace.ceteris_sidebar_mut().segment = Segment::Remote;
                            cx.notify();
                        });
                        link_service::switch_view(&remote_owner, None, cx);
                        if super::remote_setup::should_ask(cx) {
                            super::remote_setup::ask(window, cx);
                        }
                    },
                ),
            );
            for (id, name) in &views {
                let (owner, id) = (menu_owner.clone(), id.clone());
                let checked = current.as_deref() == Some(id.as_str());
                menu =
                    menu.item(PopupMenuItem::new(name.clone()).checked(checked).on_click(
                        move |_, _, cx| link_service::switch_view(&owner, Some(&id), cx),
                    ));
            }
            if in_host_view {
                return menu;
            }
            let servers = super::remote_picker::server_labels().unwrap_or_else(|error| {
                log::warn!("link badge: cannot list SSH servers: {error}");
                Vec::new()
            });
            if !to_connect.is_empty() {
                menu = menu.separator().label(hosts_title.clone());
            }
            for (id, name) in &to_connect {
                let (owner, id) = (menu_owner.clone(), id.clone());
                menu = menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| {
                    link_service::set_connected(&id, true, cx);
                    link_service::switch_view(&owner, Some(&id), cx);
                }));
            }
            if !servers.is_empty() {
                menu = menu.separator().label(ssh_title.clone());
            }
            for (_, name) in servers {
                let owner = menu_owner.clone();
                menu = menu.item(PopupMenuItem::new(name).on_click(move |_, _, cx| {
                    owner.update(cx, |workspace, cx| {
                        workspace.ceteris_sidebar_mut().segment = Segment::Remote;
                        cx.notify();
                    });
                }));
            }
            let settings_owner = menu_owner.clone();
            let link_owner = menu_owner.clone();
            menu.separator()
                .item(PopupMenuItem::new(add_link.clone()).on_click(move |_, window, cx| {
                    link_owner
                        .update(cx, |workspace, cx| workspace.ceteris_open_settings(window, cx));
                }))
                .item(PopupMenuItem::new(add_ssh.clone()).on_click(|_, window, cx| {
                    super::remote_picker::open(window, cx);
                }))
                .item(PopupMenuItem::new(guide.clone()).on_click(|_, window, cx| {
                    super::remote_setup::ask(window, cx);
                }))
                .separator()
                .item(PopupMenuItem::new(settings_label.clone()).on_click(move |_, window, cx| {
                    settings_owner
                        .update(cx, |workspace, cx| workspace.ceteris_open_settings(window, cx));
                }))
    };
    let build: Rc<dyn Fn(PopupMenu) -> PopupMenu> = Rc::new(build);
    button
        .on_click(move |_, window, cx| open_menu(&me, Rc::clone(&build), window, cx))
        .into_any_element()
}

/// The open badge menu of one window.
struct BadgeMenu {
    menu: Entity<PopupMenu>,
    position: Point<Pixels>,
    _subscription: Subscription,
}

#[derive(Default)]
struct BadgeMenus(HashMap<EntityId, BadgeMenu>);
impl Global for BadgeMenus {}

/// Opens the menu under the pointer. The workspace hosts it
/// ([`render_menu`]) instead of a `dropdown_menu` popover: a popover asks for
/// one animation frame each time it is mounted, which the title bar does on
/// every layout switch and sidebar toggle.
fn open_menu(
    owner: &Entity<NebulaWorkspace>,
    build: Rc<dyn Fn(PopupMenu) -> PopupMenu>,
    window: &mut Window,
    cx: &mut App,
) {
    let position = window.mouse_position() + point(px(0.0), px(10.0));
    let menu = PopupMenu::build(window, cx, move |menu, _, _| build(menu));
    menu.focus_handle(cx).focus(window, cx);
    let key = owner.entity_id();
    let subscription = owner.update(cx, |_, cx| {
        cx.subscribe_in(&menu, window, move |_, _, _: &DismissEvent, _, cx| {
            cx.default_global::<BadgeMenus>().0.remove(&key);
            cx.notify();
        })
    });
    cx.default_global::<BadgeMenus>().0.insert(key, BadgeMenu { menu, position, _subscription: subscription });
    owner.update(cx, |_, cx| cx.notify());
}

/// The open badge menu of this window, as a layer of the workspace root.
pub(crate) fn render_menu(cx: &Context<NebulaWorkspace>) -> Option<AnyElement> {
    let open = cx.try_global::<BadgeMenus>()?.0.get(&cx.entity_id())?;
    Some(
        deferred(
            anchored()
                .position(open.position)
                .anchor(Anchor::TopLeft)
                .snap_to_window_with_margin(px(8.0))
                .child(div().id("ceteris-link-badge-menu").child(open.menu.clone())),
        )
        .with_priority(3)
        .into_any_element(),
    )
}
