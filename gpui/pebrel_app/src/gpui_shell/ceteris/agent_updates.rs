//! Agent CLI update notices (`agent-updates`): one process wide loop checks
//! the installed built-in agents 30 s after start and every 6 hours while
//! `ceteris_auto_check_agents` is on, on the stable channel only (Check now
//! on the settings page any time, in every channel). A newer version raises
//! a notice in every window: Update, Skip this version, and Full reload when
//! the agent has tabs open (`agent_reload.rs`).
//!
//! Update runs the installer's command (`crate::ceteris::agent_versions`) in
//! a visible terminal tab of the active window; the tab closes when the
//! command exits 0 and stays open on failure. With automatic updates on, a
//! notice counts down 30 s (Cancel skips the version) and the update waits
//! while the agent still has tabs: Windows locks a running exe.
//!
//! Never runs anything without a notice first, never an OS notification.
//! Version checks and HTTP run on the background executor.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Entity, Global, IntoElement as _, ParentElement as _, Styled as _,
    WeakEntity, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::notification::Notification;
use gpui_component::{Disableable as _, Sizable as _, h_flex, v_flex};

use crate::ceteris::agent_versions::{self, AgentVersion, Spec, Status};
use crate::gpui_shell::terminal::view::TerminalView;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

pub(crate) const FIRST_CHECK_AFTER: Duration = Duration::from_secs(30);
pub(crate) const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
pub(crate) const AUTO_UPDATE_DELAY: Duration = Duration::from_secs(30);
const RUN_POLL: Duration = Duration::from_millis(500);
/// An update that runs longer than this is reported as failed; its tab stays.
const RUN_TIMEOUT: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
struct State {
    started: bool,
    checking: bool,
    /// Last full check, for the settings page and the new tab page dots.
    versions: Vec<AgentVersion>,
    /// Versions the user skipped this run (Electron kept them in memory too).
    skipped: HashMap<&'static str, String>,
    notified: HashMap<&'static str, String>,
    /// Agents with an update running now; one at a time (npm and bun lock).
    updating: Option<&'static str>,
    /// Auto update countdowns that the user cancelled.
    cancelled: HashMap<&'static str, String>,
    /// The new tab page asked for its first check (`ensure_checked`).
    page_asked: bool,
}
impl Global for State {}

fn state(cx: &mut App) -> &mut State {
    if !cx.has_global::<State>() {
        cx.set_global(State::default());
    }
    cx.global_mut::<State>()
}

fn settings(cx: &App) -> (bool, bool) {
    crate::gpui_shell::config::ceteris(cx)
        .map_or((false, false), |c| (c.updates.check_agents, c.updates.auto_update_agents))
}

/// Whether the automatic checks run: the setting is on and this is the
/// stable channel (`release-channels`). Check now ignores the channel.
fn periodic(cx: &App) -> bool {
    crate::ceteris::channel::current().checks_for_updates() && settings(cx).0
}

/// The last check's result for `id` (the new tab page's yellow dot).
pub(crate) fn version_of(id: &str, cx: &App) -> Option<AgentVersion> {
    cx.try_global::<State>()?.versions.iter().find(|v| v.id == id).cloned()
}

fn name_of(id: &str) -> &'static str {
    agent_versions::find_spec(id).map_or("agent", |spec| spec.name)
}

/// Panes running `spec`'s agent, in every window, in tab order.
pub(crate) fn agent_panes(spec: &Spec, cx: &mut App) -> Vec<Entity<TerminalView>> {
    let Some(kind) = crate::ai_agents::AgentKind::parse_command(spec.command) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (_, workspace) in NebulaWorkspace::ceteris_all(cx) {
        for (_, view) in workspace.read(cx).ceteris_terminal_views() {
            let runs =
                view.read(cx).session_agent().is_some_and(|agent| agent.source == kind.slug());
            if runs {
                out.push(view);
            }
        }
    }
    out
}

/// Starts the check loop once per process.
pub(crate) fn start(cx: &mut App) {
    if std::mem::replace(&mut state(cx).started, true) {
        return;
    }
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        executor.timer(FIRST_CHECK_AFTER).await;
        loop {
            if cx.update(|cx| periodic(cx)) {
                cx.update(check_now);
            }
            executor.timer(CHECK_EVERY).await;
        }
    })
    .detach();
}

/// Runs the first check at once when the new tab page needs its version
/// dots and none ran yet, instead of waiting for [`FIRST_CHECK_AFTER`].
/// Does nothing while checks are off or on beta and dev.
pub(crate) fn ensure_checked(cx: &mut App) {
    let enabled = periodic(cx);
    let shared = state(cx);
    if !enabled || shared.page_asked || shared.checking || !shared.versions.is_empty() {
        return;
    }
    shared.page_asked = true;
    check_now(cx);
}

/// Checks every installed built-in agent now (settings page button).
pub(crate) fn check_now(cx: &mut App) {
    if std::mem::replace(&mut state(cx).checking, true) {
        return;
    }
    let work = cx.background_executor().spawn(async {
        let installed: Vec<_> =
            agent_versions::System::installed().into_iter().filter(|(_, on)| *on).collect();
        installed
            .into_iter()
            .filter_map(|(id, _)| agent_versions::find_spec(id))
            .map(agent_versions::System::check)
            .collect::<Vec<_>>()
    });
    cx.spawn(async move |cx| {
        let versions = work.await;
        cx.update(|cx| {
            let shared = state(cx);
            shared.checking = false;
            shared.versions.clone_from(&versions);
            for version in versions.iter().filter(|v| v.status == Status::Outdated) {
                let latest = version.latest.clone().expect("outdated has a latest version");
                let shared = state(cx);
                if shared.skipped.get(version.id) == Some(&latest)
                    || shared.notified.get(version.id) == Some(&latest)
                {
                    continue;
                }
                shared.notified.insert(version.id, latest);
                if settings(cx).1 {
                    schedule_auto_update(version.clone(), cx);
                } else {
                    notify(version, cx);
                }
            }
            log::info!("agent_updates: checked {} installed agents", versions.len());
            cx.refresh_windows();
        });
    })
    .detach();
}

fn available_text(version: &AgentVersion, cx: &App) -> String {
    let language = crate::gpui_shell::config::ui_language(cx);
    let text = language.format(
        Message::CeterisAgentUpdateAvailable,
        &[
            ("agent", name_of(version.id)),
            ("from", version.installed.as_deref().unwrap_or("?")),
            ("to", version.latest.as_deref().unwrap_or("?")),
        ],
    );
    with_user_name(text, cx)
}

fn with_user_name(text: String, cx: &App) -> String {
    let name = crate::gpui_shell::config::ceteris(cx)
        .map(|c| c.profile.user_name.clone())
        .unwrap_or_default();
    if name.is_empty() { text } else { format!("{text} {name}") }
}

/// One notice per window with Update, Skip and (with tabs open) Full reload.
fn notify(version: &AgentVersion, cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let text = available_text(version, cx);
    let id = version.id;
    let latest = version.latest.clone().unwrap_or_default();
    let has_tabs =
        agent_versions::find_spec(id).is_some_and(|spec| !agent_panes(spec, cx).is_empty());
    let has_plan = version.plan.is_some();
    for handle in cx.windows() {
        let (text, latest) = (text.clone(), latest.clone());
        let _ = handle.update(cx, |_, window, cx| {
            let note = Notification::info(text.clone())
                .id1::<State>(format!("agent-update-{id}"))
                .autohide(false)
                .content(move |_, _, cx| {
                    let latest = latest.clone();
                    let update = Button::new("ceteris-agent-update")
                        .small()
                        .primary()
                        .label(language.text(Message::CeterisAgentUpdateUpdate))
                        .disabled(!has_plan)
                        .on_click(cx.listener(move |note, _, window, cx| {
                            note.dismiss(window, cx);
                            cx.defer(move |cx| run_update(id, cx));
                        }));
                    let skip = Button::new("ceteris-agent-skip")
                        .small()
                        .ghost()
                        .label(language.text(Message::CeterisAgentUpdateSkip))
                        .on_click(cx.listener(move |note, _, window, cx| {
                            note.dismiss(window, cx);
                            let latest = latest.clone();
                            cx.defer(move |cx| {
                                state(cx).skipped.insert(id, latest);
                            });
                        }));
                    let reload = has_tabs.then(|| {
                        Button::new("ceteris-agent-reload")
                            .small()
                            .ghost()
                            .label(language.text(Message::CeterisAgentUpdateFullReload))
                            .on_click(cx.listener(move |note, _, window, cx| {
                                note.dismiss(window, cx);
                                cx.defer(move |cx| super::agent_reload::ask(id, cx));
                            }))
                    });
                    v_flex()
                        .gap_2()
                        .child(div().text_sm().child(text.clone()))
                        .child(
                            h_flex()
                                .gap_2()
                                .justify_end()
                                .children(reload)
                                .child(skip)
                                .child(update),
                        )
                        .into_any_element()
                });
            crate::gpui_shell::toast::push_notification(window, cx, note, None);
        });
    }
}

fn plain_notice(kind: crate::gpui_shell::toast::ToastKind, text: String, cx: &mut App) {
    for handle in cx.windows() {
        let text = text.clone();
        let _ = handle
            .update(cx, |_, window, cx| crate::gpui_shell::toast::toast(window, cx, kind, text));
    }
}

/// Auto update: notice first, then the update after [`AUTO_UPDATE_DELAY`]
/// unless cancelled; waits while the agent has tabs open.
fn schedule_auto_update(version: AgentVersion, cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let text = with_user_name(
        language.format(
            Message::CeterisAgentUpdateScheduled,
            &[("agent", name_of(version.id)), ("to", version.latest.as_deref().unwrap_or("?"))],
        ),
        cx,
    );
    plain_notice(crate::gpui_shell::toast::ToastKind::Info, text, cx);
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        executor.timer(AUTO_UPDATE_DELAY).await;
        loop {
            let latest = version.latest.clone().unwrap_or_default();
            let (go, give_up) = cx.update(|cx| {
                let auto = settings(cx).1;
                let skipped = state(cx).skipped.get(version.id) == Some(&latest)
                    || state(cx).cancelled.get(version.id) == Some(&latest);
                let busy = agent_versions::find_spec(version.id)
                    .is_some_and(|spec| !agent_panes(spec, cx).is_empty());
                let windowless = NebulaWorkspace::ceteris_all(cx).is_empty();
                (auto && !skipped && !busy && !windowless, !auto || skipped)
            });
            if give_up {
                return;
            }
            if go {
                cx.update(|cx| run_update(version.id, cx));
                return;
            }
            executor.timer(Duration::from_secs(30)).await;
        }
    })
    .detach();
}

/// The active window's workspace, else the first window's.
pub(crate) fn active_workspace(
    cx: &mut App,
) -> Option<(gpui::AnyWindowHandle, Entity<NebulaWorkspace>)> {
    let active = cx.active_window();
    let all = NebulaWorkspace::ceteris_all(cx);
    let first = all.first().cloned();
    all.into_iter().find(|(handle, _)| Some(*handle) == active).or(first)
}

/// Runs `id`'s update in a visible terminal tab. `then` gets whether it
/// exited 0. The tab closes on success.
pub(crate) fn run_update_then(
    id: &'static str,
    then: Box<dyn FnOnce(bool, &mut App)>,
    cx: &mut App,
) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let plan = state(cx).versions.iter().find(|v| v.id == id).and_then(|v| v.plan.clone());
    let Some(plan) = plan else {
        plain_notice(
            crate::gpui_shell::toast::ToastKind::Warning,
            language.format(Message::CeterisAgentUpdateNoCommand, &[("agent", name_of(id))]),
            cx,
        );
        return then(false, cx);
    };
    if state(cx).updating.is_some() {
        plain_notice(
            crate::gpui_shell::toast::ToastKind::Info,
            language.text(Message::CeterisAgentUpdateBusy).to_owned(),
            cx,
        );
        return then(false, cx);
    }
    let Some((handle, workspace)) = active_workspace(cx) else { return then(false, cx) };
    let opened = handle
        .update(cx, |_, window, cx| {
            workspace
                .update(cx, |workspace, cx| workspace.ceteris_open_terminal(None, None, window, cx))
        })
        .ok();
    let view = match opened {
        Some(Ok(view)) => view,
        Some(Err(error)) => {
            log::warn!("agent_updates: {id}: {error}");
            plain_notice(crate::gpui_shell::toast::ToastKind::Warning, error, cx);
            return then(false, cx);
        },
        None => return then(false, cx),
    };
    state(cx).updating = Some(id);
    let line = plan.line();
    log::info!("agent_updates: {id}: running {line:?} ({})", plan.method);
    let weak = view.downgrade();
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        let ok = watch_run(&weak, &line, &executor, cx).await;
        cx.update(|cx| {
            state(cx).updating = None;
            let name = name_of(id);
            let language = crate::gpui_shell::config::ui_language(cx);
            if ok {
                if let Some(pane_id) = weak.upgrade().map(|view| view.read(cx).pane_id) {
                    for (handle, workspace) in NebulaWorkspace::ceteris_all(cx) {
                        let _ = handle.update(cx, |_, window, cx| {
                            workspace
                                .update(cx, |w, cx| w.ceteris_close_pane_tab(pane_id, window, cx))
                        });
                    }
                }
                state(cx).versions.retain(|v| v.id != id);
                let text = with_user_name(
                    language.format(Message::CeterisAgentUpdateDone, &[("agent", name)]),
                    cx,
                );
                plain_notice(crate::gpui_shell::toast::ToastKind::Success, text, cx);
            } else {
                let text = with_user_name(
                    language.format(Message::CeterisAgentUpdateFailed, &[("agent", name)]),
                    cx,
                );
                plain_notice(crate::gpui_shell::toast::ToastKind::Warning, text, cx);
            }
            then(ok, cx);
        });
    })
    .detach();
}

pub(crate) fn run_update(id: &'static str, cx: &mut App) {
    run_update_then(id, Box::new(|_, _| {}), cx);
}

/// Types `line` once the shell can take it and waits for its exit code.
async fn watch_run(
    view: &WeakEntity<TerminalView>,
    line: &str,
    executor: &gpui::BackgroundExecutor,
    cx: &mut gpui::AsyncApp,
) -> bool {
    let mut waited = Duration::ZERO;
    let mut run_id = None;
    while waited < RUN_TIMEOUT {
        executor.timer(RUN_POLL).await;
        waited += RUN_POLL;
        let step = view.update(cx, |view, cx| match run_id {
            None => match view.runtime_run(line.to_owned(), cx) {
                Ok(id) => Ok(Some(id)),
                // The shell is still starting; try again on the next poll.
                Err(_) => Ok(None),
            },
            Some(id) => match view.runtime_last_run() {
                Some(outcome) if outcome.run_id == id => Err(outcome.exit_code == Some(0)),
                _ => Ok(Some(id)),
            },
        });
        match step {
            Ok(Ok(id)) => run_id = id.or(run_id),
            Ok(Err(ok)) => return ok,
            Err(_) => return false,
        }
    }
    false
}

/// Settings rows: check switch, automatic updates switch, Check now.
pub(crate) fn rows(
    pane: &mut crate::gpui_shell::settings_pane::SettingsPane,
    _window: &mut gpui::Window,
    cx: &mut gpui::Context<crate::gpui_shell::settings_pane::SettingsPane>,
) -> Vec<gpui::AnyElement> {
    use pebrel_settings::ceteris::updates::UpdateSettings;
    let language = crate::gpui_shell::config::ui_language(cx);
    let updates = pane.runtime.ceteris.updates.clone();
    let check = pane
        .switch_row(
            UpdateSettings::CHECK_AGENTS_KEY,
            language.text(Message::CeterisAgentUpdateCheckLabel),
            language.text(Message::CeterisAgentUpdateCheckDescription),
            updates.check_agents,
            cx,
        )
        .into_any_element();
    let auto = pane
        .switch_row(
            UpdateSettings::AUTO_UPDATE_AGENTS_KEY,
            language.text(Message::CeterisAgentUpdateAutoLabel),
            language.text(Message::CeterisAgentUpdateAutoDescription),
            updates.auto_update_agents,
            cx,
        )
        .into_any_element();
    let checking = cx.try_global::<State>().is_some_and(|state| state.checking);
    let now = Button::new("ceteris-agent-check-now")
        .small()
        .outline()
        .loading(checking)
        .label(language.text(Message::CeterisAgentUpdateCheckNow))
        .on_click(|_, _, cx| check_now(cx));
    let now = pane
        .row(
            language.text(Message::CeterisAgentUpdateCheckNowLabel),
            language.text(Message::CeterisAgentUpdateCheckNowDescription),
            now,
            cx,
        )
        .into_any_element();
    vec![
        pane.group(language.text(Message::CeterisAgentUpdateRowsTitle), cx)
            .child(check)
            .child(auto)
            .child(now)
            .into_any_element(),
    ]
}
