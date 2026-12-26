//! Model and effort of one Claude Code or Codex pane (`model-effort`,
//! ADR-038): the two buttons at the bottom left of the pane, on the split
//! layout buttons' row, the veil while the agent is relaunched, and the
//! folder's flags on a new agent tab.
//!
//! The switch sequence itself is `crate::ceteris::agent_model_switch`; this
//! file only adapts the pane to its `SwitchPane` trait and drives it on a
//! window task. The veil covers the pane from the first key until the
//! relaunched agent shows its input box, so `/exit` and the relaunch line
//! never flash on screen.
//!
//! Hooks into `TerminalView` (each one line in a Pebrel file):
//! - state in `ceteris_prompting::State::model`;
//! - `ceteris_prompting::ceteris_overlay` adds the buttons and the veil;
//! - `startup_command::flush_pending_shell_command` passes a new agent's
//!   start line through [`TerminalView::ceteris_launch_line`].
//!
//! Never type `/model`. Do not read agent files here (that is
//! `gpui_shell/ceteris/model_effort.rs`, on the background executor).

use std::rc::Rc;
use std::time::Duration;

use crate::gpui_shell::ceteris::shape_loader::ShapeLoader;
use gpui::{
    AnyElement, AsyncApp, Context, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Styled as _, Task, WeakEntity, Window, div, px,
};
use gpui_component::ActiveTheme as _;

use crate::ai_agents::AgentStatus;
use crate::ceteris::agent_model::ModelAgent;
use crate::ceteris::agent_model_options::{ModelEffort, model_label};
use crate::ceteris::agent_model_switch::{self, Outcome, Plan, SwitchPane};
use crate::gpui_shell::ceteris::model_effort::{self, Field};
use crate::gpui_shell::toast::{self, ToastKind};
use crate::i18n::Message;

use super::TerminalView;

#[derive(Default)]
pub(crate) struct PaneModel {
    /// What Ceteris started the agent with; empty values follow the agent.
    pick: ModelEffort,
    /// Veil text while a switch runs.
    pub(super) switching: Option<String>,
    /// The running switch, or an automatic `/compact`: one typist at a time.
    pub(super) task: Option<Task<()>>,
    /// What the agent last reported it runs (`agent-usage-snapshot`), shown
    /// where `pick` is empty. Read every [`USAGE_EVERY`].
    reported: ModelEffort,
    usage_read_at: Option<std::time::Instant>,
    usage_task: Option<Task<()>>,
}

/// How often the transcript is read for the reported model (Electron: 15 s).
const USAGE_EVERY: Duration = Duration::from_secs(15);

pub(super) struct LivePane<'a> {
    pub(super) view: WeakEntity<TerminalView>,
    pub(super) cx: &'a mut AsyncApp,
}

impl LivePane<'_> {
    fn with<R>(
        &mut self,
        f: impl FnOnce(&mut TerminalView, &mut Context<TerminalView>) -> R,
    ) -> Option<R> {
        self.view.update(self.cx, f).ok()
    }
}

impl SwitchPane for LivePane<'_> {
    fn write(&mut self, text: &str) -> bool {
        let bytes = text.as_bytes().to_vec();
        self.with(|view, cx| {
            let alive = view.exited.is_none();
            if alive {
                view.write_input(bytes, cx);
            }
            alive
        })
        .unwrap_or(false)
    }

    fn enter(&mut self) -> bool {
        self.with(|view, cx| {
            view.runtime_send_key(
                crate::runtime_api::RuntimeKey::Enter,
                crate::runtime_api::RuntimeKeyModifiers::default(),
                1,
                cx,
            )
            .is_ok()
        })
        .unwrap_or(false)
    }

    fn screen(&mut self) -> Option<String> {
        self.with(|view, _| {
            view.exited
                .is_none()
                .then(|| view.runtime_screen_state().map(|(screen, _)| screen))
                .flatten()
        })
        .flatten()
    }

    fn shell_prompt(&mut self) -> bool {
        self.with(|view, _| {
            view.session.as_ref().is_some_and(|session| session.term.lock().nebula_prompt_active())
        })
        .unwrap_or(false)
    }

    fn blocked(&mut self) -> bool {
        self.with(|view, _| view.agent_activity.status() == AgentStatus::Blocked).unwrap_or(false)
    }

    fn run(&mut self, line: &str) -> bool {
        let line = line.to_owned();
        self.with(|view, cx| {
            let alive = view.exited.is_none();
            if alive {
                view.run_command(line, cx);
            }
            alive
        })
        .unwrap_or(false)
    }

    fn sleep(&mut self, ms: u64) -> impl std::future::Future<Output = ()> {
        self.cx.background_executor().timer(Duration::from_millis(ms))
    }
}

impl TerminalView {
    /// Reads the agent's transcript for the model and effort it reports,
    /// every [`USAGE_EVERY`], on the background executor. Only the file of
    /// the session id the agent's hooks gave this pane is read.
    pub(super) fn ceteris_model_tick(&mut self, cx: &mut Context<Self>) {
        let wanted_after = self.ceteris_auto_compact_tick(cx);
        let Some(agent) = self.ceteris_model_agent() else { return };
        let state = &self.ceteris_prompting.model;
        if state.usage_task.is_some()
            || state.usage_read_at.is_some_and(|at| {
                at.elapsed() < USAGE_EVERY && wanted_after.is_none_or(|after| at >= after)
            })
        {
            return;
        }
        let Some(id) = self
            .ai_session
            .as_ref()
            .filter(|identity| ModelAgent::parse(&identity.source) == Some(agent))
            .map(|identity| identity.session_id.clone())
        else {
            return;
        };
        let Some(cwd) = self.local_cwd() else { return };
        let pane = self.pane_id;
        let read = cx.background_executor().spawn(async move {
            let dirs = crate::ceteris::agent_skills::Dirs::from_env();
            crate::ceteris::agent_usage::read(agent, &cwd, &id, &dirs)
        });
        let read_at = std::time::Instant::now();
        self.ceteris_prompting.model.usage_read_at = Some(read_at);
        self.ceteris_prompting.model.usage_task = Some(cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |view, cx| {
                let state = &mut view.ceteris_prompting.model;
                state.usage_task = None;
                match result {
                    Ok(Some(usage)) => {
                        let context = usage.context_tokens;
                        let reported = ModelEffort {
                            model: usage.model.unwrap_or_default(),
                            effort: usage.effort.unwrap_or_default(),
                        };
                        if reported != state.reported {
                            state.reported = reported;
                            cx.notify();
                        }
                        if let Some(tokens) = context {
                            view.ceteris_auto_compact_reading(tokens, read_at, cx);
                        }
                    },
                    Ok(None) => {},
                    Err(error) => log::warn!("agent_usage: pane={pane}: {error}"),
                }
            });
        }));
    }

    /// The pane's agent state, for Ceteris features outside this module.
    /// What the agent's screen shows at this moment, by the same rules the
    /// 1 Hz check uses, read up to the last non-blank row. `None` when no rule
    /// matches or no agent runs.
    fn screen_status_now(&self) -> Option<AgentStatus> {
        let program = self.running_program.as_deref()?;
        let (screen, _) = self.runtime_screen_state()?;
        let tail = super::ceteris_phase::content_tail(&screen, 24);
        crate::ai_agents::detect(program, &tail).map(|detection| detection.status)
    }

    pub(crate) fn agent_activity_status(&self) -> AgentStatus {
        self.agent_activity.status()
    }

    /// Claude Code or Codex running in this local pane.
    pub(crate) fn ceteris_model_agent(&self) -> Option<ModelAgent> {
        if self.ssh_destination.is_some() || self.exited.is_some() {
            return None;
        }
        ModelAgent::parse(&self.session_agent()?.source)
    }

    /// A new agent tab's start line with the folder's flags (bare `claude`
    /// or `codex` only); remembers the pick for the tab's buttons.
    pub(super) fn ceteris_launch_line(&mut self, line: String, cx: &mut Context<Self>) -> String {
        let Some(agent) = ModelAgent::parse(line.trim()) else { return line };
        let Some(folder) = self.local_cwd() else { return line };
        let folder = folder.to_string_lossy().into_owned();
        self.ceteris_prompting.model.pick = model_effort::folder_pick(&folder, agent, cx);
        match model_effort::folder_launch_line(&line, &folder, cx) {
            Some(with_flags) => {
                log::info!("model_effort: pane={} starts {with_flags:?}", self.pane_id);
                with_flags
            },
            None => line,
        }
    }

    /// Relaunches the agent with a new model or effort for `field` (the
    /// other field keeps the tab's value, `""` follows the agent). Refused while the agent
    /// works or waits on a question (its screen right now decides; the tracked state only
    /// when no screen rule matches), or while a switch runs.
    pub(crate) fn switch_agent_model(
        &mut self,
        field: Field,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language = crate::gpui_shell::config::ui_language(cx);
        let Some(agent) = self.ceteris_model_agent() else { return };
        let status = self.ceteris_agent_status();
        // The agent's own report decides first. Without one, the screen right
        // now decides over the tracked state: an input box with no spinner and
        // no question is idle even when the tracked state still says Working.
        let reported = self.effective_program_status().is_some();
        let on_screen = self.screen_status_now();
        let busy_status = |status| matches!(status, AgentStatus::Working | AgentStatus::Blocked);
        let busy = match on_screen {
            _ if reported => busy_status(status),
            Some(AgentStatus::Idle | AgentStatus::Done) => false,
            Some(AgentStatus::Working | AgentStatus::Blocked) => true,
            _ => busy_status(status),
        };
        if busy || self.ceteris_prompting.model.switching.is_some() {
            // The lifecycle fields and the screen rows the rules saw show why
            // the agent counts as busy when it looks idle.
            let rows = self.ceteris_screen_text().unwrap_or_default();
            let rows = rows.lines().rev().take(8).collect::<Vec<_>>();
            log::info!(
                "model_effort: pane={} {field:?} pick refused: agent={status:?} reported={reported} \
                 screen={on_screen:?} \
                 switching={} \
                 activity={:?} last rows (bottom first)={rows:?}",
                self.pane_id,
                self.ceteris_prompting.model.switching.is_some(),
                self.agent_activity,
            );
            toast::toast(window, cx, ToastKind::Info, language.text(Message::CeterisModelBusy));
            return;
        }
        let mut pick = self.ceteris_prompting.model.pick.clone();
        match field {
            Field::Model => pick.model = value,
            Field::Effort => pick.effort = value,
        }
        let new_id = match agent_model_switch::new_session_id() {
            Ok(id) => id,
            Err(error) => {
                toast::toast(window, cx, ToastKind::Warning, error);
                return;
            },
        };
        let known_id = self
            .ai_session
            .as_ref()
            .filter(|identity| ModelAgent::parse(&identity.source) == Some(agent))
            .map(|identity| identity.session_id.clone());
        let plan = Plan {
            agent,
            model: pick.model.clone(),
            effort: pick.effort.clone(),
            known_id,
            new_id,
        };
        let target = target_label(agent, &pick, cx);
        self.ceteris_prompting.model.switching =
            Some(language.format(Message::CeterisModelSwitching, &[("target", &target)]));
        cx.notify();
        let pane = self.pane_id;
        self.ceteris_prompting.model.task = Some(cx.spawn_in(window, async move |this, cx| {
            let outcome = {
                let mut live = LivePane { view: this.clone(), cx };
                agent_model_switch::relaunch(&mut live, &plan).await
            };
            log::info!("model_effort: pane={pane} {} switch: {outcome:?}", agent.command());
            let _ = this.update_in(cx, |view, window, cx| {
                let state = &mut view.ceteris_prompting.model;
                state.switching = None;
                state.task = None;
                let (kind, text) = match &outcome {
                    Outcome::Relaunched { resumed, .. } => {
                        state.pick = pick.clone();
                        // A relaunch writes a new transcript; read it afresh.
                        state.reported = ModelEffort::default();
                        state.usage_read_at = None;
                        let message = if *resumed {
                            Message::CeterisModelSwitched
                        } else {
                            Message::CeterisModelSwitchedNew
                        };
                        (ToastKind::Success, language.format(message, &[("target", &target)]))
                    },
                    Outcome::CannotRestart(error) => (
                        ToastKind::Warning,
                        language.format(Message::CeterisModelCannotRestart, &[("error", error)]),
                    ),
                    Outcome::InputNotClear => (
                        ToastKind::Warning,
                        language.text(Message::CeterisModelInputNotClear).to_owned(),
                    ),
                    Outcome::ExitTimeout => (
                        ToastKind::Warning,
                        language.text(Message::CeterisModelExitTimeout).to_owned(),
                    ),
                    Outcome::Exited => return cx.notify(),
                };
                toast::toast(window, cx, kind, text);
                cx.notify();
            });
        }));
    }

    /// Once the agent started by `line` shows its input box on a quiet
    /// screen, types `text`, and presses Enter when `submit` (full reload
    /// `continue`; the Fintuner brief is typed only). Nothing is typed when
    /// the agent stops at a question or does not start.
    pub(crate) fn type_when_agent_ready(
        &mut self,
        line: String,
        text: String,
        submit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = self.pane_id;
        cx.spawn_in(window, async move |this, cx| {
            let mut live = LivePane { view: this, cx };
            let ready = agent_model_switch::wait_for_agent(&mut live, &line).await;
            log::info!("agent_reload: pane={pane} agent after reopen: {ready:?}");
            if ready == agent_model_switch::Ready::Ready && live.write(&text) && submit {
                live.sleep(agent_model_switch::SUBMIT_DELAY_MS).await;
                live.enter();
            }
        })
        .detach();
    }

    /// Like [`Self::type_when_agent_ready`] for a brief the user must not
    /// lose (the Fintuner shortcut): when the agent never becomes ready, the
    /// brief goes to the clipboard and a notice says so (Electron tour).
    pub(crate) fn type_brief_when_agent_ready(
        &mut self,
        line: String,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = self.pane_id;
        cx.spawn_in(window, async move |this, cx| {
            let ready = {
                let mut live = LivePane { view: this, cx: &mut *cx };
                let ready = agent_model_switch::wait_for_agent(&mut live, &line).await;
                if ready == agent_model_switch::Ready::Ready && live.write(&text) {
                    return;
                }
                ready
            };
            log::warn!(
                "fintuner brief: pane={pane} agent not ready ({ready:?}); the brief goes to the \
                 clipboard"
            );
            let shown = cx.update(|window, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                let language = crate::gpui_shell::config::ui_language(cx);
                toast::toast(
                    window,
                    cx,
                    ToastKind::Info,
                    language.text(Message::CeterisProfileFintunerBriefCopied),
                );
            });
            if let Err(error) = shown {
                log::warn!("fintuner brief: pane={pane} window closed before the copy: {error}");
            }
        })
        .detach();
    }

    /// The bracket buttons (bottom left, across from the split layout
    /// buttons, as in Electron's split view row) with the done bell right of
    /// them and, during a switch, the veil. Agents without model buttons still
    /// get the bell.
    pub(super) fn ceteris_model_overlay(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = &self.ceteris_prompting.model;
        // The veil comes before the agent check: between `/exit` and the
        // relaunch the pane runs no agent, and the shell must stay hidden.
        if let Some(text) = state.switching.clone() {
            let theme = cx.theme();
            let veil = div()
                .id("ceteris-model-veil")
                .debug_selector(|| "ceteris-model-veil".to_owned())
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .bg(theme.background)
                .text_color(theme.muted_foreground)
                // The veil takes the clicks: nothing may reach the agent mid switch.
                .occlude()
                .child(
                    // Shows at once: a switch always takes seconds (ADR-054 option A).
                    ShapeLoader::new("ceteris-model-veil-loader", 48.0)
                        .contained()
                        .delay(std::time::Duration::ZERO),
                )
                .child(div().text_sm().child(text));
            return vec![veil.into_any_element()];
        }
        let Some(agent) = self.ceteris_model_agent() else {
            return self.ceteris_bell_button(cx).map(bottom_left).into_iter().collect();
        };
        let options = model_effort::options(agent, cx);
        // Never disabled: a disabled button swallows the press and opens no
        // menu, which reads as broken. A pick while the agent works is
        // refused with a notice in `switch_agent_model` (Electron did the same).
        let weak = cx.entity().downgrade();
        let on_pick: model_effort::OnPick = Rc::new(move |field, value, window, cx| {
            let _ = weak.update(cx, |view, cx| view.switch_agent_model(field, value, window, cx));
        });
        let id = format!("ceteris-tab-model-{}", self.pane_id).into();
        let buttons = model_effort::pick_buttons(
            id,
            agent,
            &state.pick,
            &state.reported,
            &options,
            model_effort::PickLook::Bar,
            on_pick,
            cx,
        );
        let bell = self.ceteris_bell_button(cx);
        let (pane, status) = (self.pane_id, self.ceteris_agent_status());
        let buttons = div()
            // Capture runs before the buttons: one line per press, so a press
            // that opens no menu can be told apart from one that never arrives.
            .capture_any_mouse_down(move |event, _, _| {
                log::info!(
                    "model_effort: pane={pane} button press {:?} agent={status:?}",
                    event.button
                );
            })
            .flex()
            .items_center()
            .gap_2()
            .child(buttons)
            .children(bell)
            .into_any_element();
        vec![bottom_left(buttons)]
    }
}

/// On the split layout buttons' row, in the opposite corner
/// (`workspace/ceteris_layout.rs`, sizes in `ceteris::look`).
fn bottom_left(element: AnyElement) -> AnyElement {
    use crate::gpui_shell::ceteris::look;
    div()
        .absolute()
        .bottom(px(look::BAR_INSET_BOTTOM))
        .left(px(look::BAR_INSET_X))
        // The full row, so the lower outlines share the drawings' centre line.
        .h(px(look::BAR_BUTTON))
        .flex()
        .items_center()
        .debug_selector(|| "ceteris-model-buttons".to_owned())
        .child(element)
        .into_any_element()
}

fn target_label(agent: ModelAgent, pick: &ModelEffort, cx: &gpui::App) -> String {
    let language = crate::gpui_shell::config::ui_language(cx);
    let model = if pick.model.is_empty() {
        language.text(Message::CeterisModelDefault).to_owned()
    } else {
        model_label(agent, &pick.model)
    };
    if pick.effort.is_empty() { model } else { format!("{model} · {}", pick.effort) }
}
