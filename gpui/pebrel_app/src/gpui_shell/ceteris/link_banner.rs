//! The banner of a host window (`link-views`, Electron `LinkConnectionBanner`):
//! a pill at the top while the window waits for its host (connecting,
//! reconnecting after a drop) or the link is slow, with the shape loader
//! while it waits (ADR-054). With the host connected and no tab open there,
//! the window says so in its middle instead of staying blank.
//!
//! Local windows never show it. Do not keep state here; the service has it.

use gpui::{AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, div, px};
use gpui_component::ActiveTheme as _;

use super::link_service;
use super::shape_loader::{ShapeLoader, centered_overlay};
use crate::ceteris::link::client::ClientState;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

/// What the banner shows, from the host view's state.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Banner {
    Connecting,
    Reconnecting,
    Slow,
    NoTabs,
}

/// `state` and `laggy` of a host view, and whether the host has tabs.
pub(crate) fn banner(state: &ClientState, laggy: bool, has_tabs: bool) -> Option<Banner> {
    match state {
        ClientState::Connecting { attempt: 0 } => Some(Banner::Connecting),
        ClientState::Connecting { .. } | ClientState::Retrying { .. } => Some(Banner::Reconnecting),
        ClientState::Connected { .. } if laggy => Some(Banner::Slow),
        ClientState::Connected { .. } if !has_tabs => Some(Banner::NoTabs),
        _ => None,
    }
}

pub(crate) fn render_layer(cx: &mut Context<NebulaWorkspace>) -> Option<AnyElement> {
    let me = cx.entity();
    // Workspace tests render without the Link service; no service, no host window.
    let service = cx.try_global::<link_service::LinkService>()?;
    let host = service.view_of(&me)?.to_owned();
    let view = service.hosts.get(&host)?;
    let shown = banner(&view.state, view.laggy, !view.tabs.is_empty())?;
    let name = crate::gpui_shell::config::ceteris(cx)
        .and_then(|c| c.link.hosts.iter().find(|h| h.id == host).cloned())
        .map(|h| if h.label.is_empty() { h.host } else { h.label })
        .unwrap_or_else(|| host.clone());
    let language = crate::gpui_shell::config::ui_language(cx);
    let text = match shown {
        Banner::Connecting => {
            language.format(Message::CeterisLinkBannerConnecting, &[("host", &name)])
        },
        Banner::Reconnecting => {
            language.format(Message::CeterisLinkBannerReconnecting, &[("host", &name)])
        },
        Banner::Slow => language.text(Message::CeterisLinkBannerSlow).to_owned(),
        Banner::NoTabs => language.format(Message::CeterisLinkNoTabs, &[("host", &name)]),
    };
    if shown == Banner::NoTabs {
        let theme = cx.theme();
        return Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text)
                .into_any_element(),
        );
    }
    let waiting = shown != Banner::Slow;
    if waiting && view.tabs.is_empty() {
        // Nothing to cover yet: the loader sits in the middle of the window.
        let loader = ShapeLoader::new("ceteris-link-wait", 48.0).contained().label(text);
        return Some(centered_overlay(loader.delay(std::time::Duration::ZERO)));
    }
    let theme = cx.theme();
    let content = if waiting {
        ShapeLoader::new("ceteris-link-banner", 16.0)
            .delay(std::time::Duration::ZERO)
            .label(text)
            .into_any_element()
    } else {
        div().child(text).into_any_element()
    };
    Some(
        div()
            .absolute()
            .top(px(44.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    // A floating layer with text: the menu and popover radius.
                    .rounded(px(super::look::MENU_RADIUS))
                    .bg(if waiting { theme.secondary } else { theme.warning })
                    .text_color(if waiting {
                        theme.secondary_foreground
                    } else {
                        theme.warning_foreground
                    })
                    .text_sm()
                    .shadow_md()
                    .child(content),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected() -> ClientState {
        ClientState::Connected { host_name: "h".into(), version: "v".into() }
    }

    #[test]
    fn the_first_attempt_connects_and_later_ones_reconnect() {
        assert_eq!(
            banner(&ClientState::Connecting { attempt: 0 }, false, false),
            Some(Banner::Connecting)
        );
        assert_eq!(
            banner(&ClientState::Connecting { attempt: 2 }, false, true),
            Some(Banner::Reconnecting)
        );
        let retrying = ClientState::Retrying { attempt: 0, delay_ms: 500, error: "x".into() };
        assert_eq!(banner(&retrying, false, true), Some(Banner::Reconnecting));
    }

    #[test]
    fn a_connected_host_shows_slow_or_no_tabs_or_nothing() {
        assert_eq!(banner(&connected(), true, true), Some(Banner::Slow));
        assert_eq!(banner(&connected(), false, false), Some(Banner::NoTabs));
        assert_eq!(banner(&connected(), false, true), None);
        assert_eq!(banner(&ClientState::Closed, false, false), None);
    }
}
