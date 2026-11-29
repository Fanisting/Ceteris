//! Done and "needs you" notifications for Link tabs, fired on this machine
//! (`link-notify-local`, ADR-048). They follow this machine's notification
//! switch, and stay quiet while the host's window is the active window: the
//! user is already looking.
//!
//! The rule of which change notifies is in `crate::ceteris::link::notices`.

use gpui::App;

use crate::ceteris::link::message::LinkTab;
use crate::ceteris::link::notices::{NoticeKind, notices};
use crate::i18n::Message;

pub(crate) fn tabs_changed(host: &str, before: &[LinkTab], after: &[LinkTab], cx: &mut App) {
    let found = notices(before, after);
    if found.is_empty() {
        return;
    }
    let enabled = crate::gpui_shell::config::ceteris(cx).is_some_and(|c| c.agent_notices.notify_enabled);
    if !enabled {
        return;
    }
    let service = super::link_service::service(cx);
    let window = service.host_window_entity(host);
    let in_front = window
        .as_ref()
        .is_some_and(|w| cx.active_window() == Some(w.read(cx).ceteris_window_handle()));
    if in_front {
        return;
    }
    let local_of = |remote: u64| service.local_pane(host, remote).unwrap_or(0);
    let name = crate::gpui_shell::config::ceteris(cx)
        .and_then(|c| c.link.hosts.iter().find(|h| h.id == host).map(|h| h.label.clone()))
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| host.to_owned());
    let language = crate::gpui_shell::config::ui_language(cx);
    for notice in found {
        let key = match notice.kind {
            NoticeKind::Done => Message::CeterisLinkNotifyDone,
            NoticeKind::NeedsYou => Message::CeterisLinkNotifyAttention,
        };
        let text = language.format(key, &[("title", &notice.title), ("host", &name)]);
        log::info!("link notice: host={host} pane={} kind={:?}", notice.pane, notice.kind);
        crate::notify::deliver_gpui(
            &crate::notify::Notification::Runtime { title: Some(notice.agent.clone()), message: text },
            local_of(notice.pane),
        );
    }
}
