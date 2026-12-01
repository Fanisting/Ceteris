//! Full reload of an agent (`agent-full-reload`, ADR-037), offered on its
//! update notice while it has tabs: close the tabs running it (Windows
//! locks a running exe), run the update in a visible tab, reopen each tab in
//! its folder and window with the agent's resume flags, restore the tab
//! names, and send `continue` to tabs that were working once their prompt
//! is back and quiet. A failed update reopens the tabs on the old version.
//!
//! Rules (resume flags, lines) live in `crate::ceteris::agent_reload`; the
//! update itself in `agent_updates::run_update_then`.

use gpui::{AnyWindowHandle, App, Entity, IntoElement as _, ParentElement as _, Styled as _};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::notification::Notification;
use gpui_component::{Sizable as _, h_flex};

use crate::ai_agents::AgentStatus;
use crate::ceteris::agent_reload::{self as rules, CONTINUE_TEXT, ClosedTab};
use crate::ceteris::agent_versions::{self, Spec};
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

struct Marker;

/// Asks first: Full reload, Update only, or Cancel.
pub(crate) fn ask(id: &'static str, cx: &mut App) {
    let Some(spec) = agent_versions::find_spec(id) else { return };
    let language = crate::gpui_shell::config::ui_language(cx);
    let tabs = super::agent_updates::agent_panes(spec, cx).len().to_string();
    let mut text =
        language.format(Message::CeterisAgentReloadAsk, &[("agent", spec.name), ("tabs", &tabs)]);
    if rules::resume_args(id).is_none() {
        text.push(' ');
        text.push_str(language.text(Message::CeterisAgentReloadFresh));
    }
    let Some((handle, _)) = super::agent_updates::active_workspace(cx) else { return };
    let _ = handle.update(cx, |_, window, cx| {
        let note = Notification::warning(text)
            .id1::<Marker>(format!("agent-reload-{id}"))
            .autohide(false)
            .content(move |_, _, cx| {
                let reload = Button::new("ceteris-agent-reload-go")
                    .small()
                    .primary()
                    .label(language.text(Message::CeterisAgentUpdateFullReload))
                    .on_click(cx.listener(move |note, _, window, cx| {
                        note.dismiss(window, cx);
                        cx.defer(move |cx| reload(id, cx));
                    }));
                let update = Button::new("ceteris-agent-reload-update-only")
                    .small()
                    .ghost()
                    .label(language.text(Message::CeterisAgentReloadUpdateOnly))
                    .on_click(cx.listener(move |note, _, window, cx| {
                        note.dismiss(window, cx);
                        cx.defer(move |cx| super::agent_updates::run_update(id, cx));
                    }));
                let cancel = Button::new("ceteris-agent-reload-cancel")
                    .small()
                    .ghost()
                    .label(language.text(Message::CommonCancel))
                    .on_click(cx.listener(|note, _, window, cx| note.dismiss(window, cx)));
                // The message line shows the text; content holds only the buttons.
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(cancel)
                    .child(update)
                    .child(reload)
                    .into_any_element()
            });
        crate::gpui_shell::toast::push_notification(window, cx, note, None);
    });
}

/// Closes, updates, reopens.
pub(crate) fn reload(id: &'static str, cx: &mut App) {
    let Some(spec) = agent_versions::find_spec(id) else { return };
    let closed = close_agent_tabs(spec, cx);
    log::info!("agent_reload: {id}: closed {} tabs, updating", closed.len());
    super::agent_updates::run_update_then(
        id,
        Box::new(move |ok, cx| {
            if !ok {
                log::warn!("agent_reload: {id}: update failed; reopening on the old version");
            }
            reopen(spec, closed, cx);
        }),
        cx,
    );
}

fn close_agent_tabs(
    spec: &Spec,
    cx: &mut App,
) -> Vec<(AnyWindowHandle, Entity<NebulaWorkspace>, ClosedTab)> {
    let Some(kind) = crate::ai_agents::AgentKind::parse_command(spec.command) else {
        return Vec::new();
    };
    let mut closed = Vec::new();
    for (handle, workspace) in NebulaWorkspace::ceteris_all(cx) {
        let mut panes = Vec::new();
        for (index, view) in workspace.read(cx).ceteris_terminal_views() {
            let view = view.read(cx);
            if view.session_agent().is_some_and(|agent| agent.source == kind.slug()) {
                let tab = ClosedTab {
                    folder: view.local_cwd(),
                    name: workspace.read(cx).ceteris_tab_name(index),
                    was_working: view.agent_activity_status() == AgentStatus::Working,
                };
                panes.push((view.pane_id, tab));
            }
        }
        for (pane_id, tab) in panes {
            let _ = handle.update(cx, |_, window, cx| {
                workspace.update(cx, |w, cx| w.ceteris_close_pane_tab(pane_id, window, cx))
            });
            closed.push((handle, workspace.clone(), tab));
        }
    }
    closed
}

fn reopen(
    spec: &'static Spec,
    closed: Vec<(AnyWindowHandle, Entity<NebulaWorkspace>, ClosedTab)>,
    cx: &mut App,
) {
    let line = rules::reopen_line(spec.id, spec.command);
    let count = closed.len();
    for (handle, workspace, tab) in closed {
        let line = line.clone();
        let _ = handle.update(cx, |_, window, cx| {
            let opened = workspace.update(cx, |w, cx| {
                w.ceteris_open_terminal(tab.folder.clone(), Some(line.clone()), window, cx)
            });
            match opened {
                Ok(view) => {
                    if let Some(name) = tab.name.clone() {
                        let pane_id = view.read(cx).pane_id;
                        workspace.update(cx, |w, cx| w.ceteris_name_pane_tab(pane_id, name, cx));
                    }
                    if tab.was_working {
                        view.update(cx, |view, cx| {
                            view.type_when_agent_ready(
                                line.clone(),
                                CONTINUE_TEXT.to_owned(),
                                true,
                                window,
                                cx,
                            )
                        });
                    }
                },
                Err(error) => {
                    log::warn!("agent_reload: {}: reopen in {:?}: {error}", spec.id, tab.folder)
                },
            }
        });
    }
    let check = cx.background_executor().spawn(async move { agent_versions::System::check(spec) });
    cx.spawn(async move |cx| {
        let version = check.await;
        cx.update(|cx| {
            let language = crate::gpui_shell::config::ui_language(cx);
            let text = language.format(
                Message::CeterisAgentReloadDone,
                &[
                    ("agent", spec.name),
                    ("version", version.installed.as_deref().unwrap_or("?")),
                    ("tabs", &count.to_string()),
                ],
            );
            for handle in cx.windows() {
                let text = text.clone();
                let _ = handle.update(cx, |_, window, cx| {
                    crate::gpui_shell::toast::toast(
                        window,
                        cx,
                        crate::gpui_shell::toast::ToastKind::Success,
                        text,
                    )
                });
            }
        });
    })
    .detach();
}
