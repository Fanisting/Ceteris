//! Ceteris agent input helpers on one terminal pane: the next prompt chip
//! (`next-prompt`), `name:` commands (`name-commands`) and typing a saved
//! prompt (`preset-prompts`). Domain rules live in `crate::ceteris`.
//!
//! Every helper types text and never presses Enter: the user reads it and
//! sends it (Ceteris red line). The one exception is `/compact` at a
//! threshold the user set (`ceteris_auto_compact.rs`).
//!
//! Hooks into `TerminalView` (each one line in a Pebrel file):
//! - field `ceteris_prompting` and its default in `startup.rs`;
//! - `write_editor_input` passes outgoing bytes through [`TerminalView::ceteris_filter_input`];
//! - `render` appends [`TerminalView::ceteris_overlay`];
//! - the workspace's 1 Hz agent watchdog calls [`TerminalView::ceteris_tick`].
//!
//! Do not add agent lifecycle rules here; read `agent_activity.status()`.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Task, div, px,
};
use gpui_component::{ActiveTheme as _, Icon, IconName};
use pebrel_terminal::grid::Dimensions as _;
use pebrel_terminal::index::{Column, Line, Point};
use pebrel_terminal::term::TermMode;

use crate::ai_agents::AgentStatus;
use crate::ceteris::{name_commands, next_prompt};

use super::TerminalView;

#[derive(Default)]
pub(crate) struct State {
    suggestion: Option<String>,
    /// Screen sent with the last request, so the same screen is never paid twice.
    last_screen: String,
    last_status: AgentStatus,
    /// Bumped whenever a pending answer must be dropped (typing, new turn).
    generation: u64,
    task: Option<Task<()>>,
    names: name_commands::Tracker,
    /// AI written tab title (`ceteris_titles.rs`); `None` uses the agent's own.
    pub(super) ai_title: Option<String>,
    /// Screen when the current turn started, for the title model.
    pub(super) prompt_screen: Option<String>,
    pub(super) title_task: Option<Task<()>>,
    /// Model and effort of the pane (`ceteris_model.rs`).
    pub(super) model: super::ceteris_model::PaneModel,
    /// Automatic `/compact` (`ceteris_auto_compact.rs`).
    pub(super) compact: crate::ceteris::auto_compact::Tracker,
    /// A decision panel answer is typing into this pane (`ceteris_choice.rs`).
    pub(super) choice_busy: bool,
    /// The pane printed something (`ceteris_first_output.rs`); sticky.
    pub(super) first_output: std::cell::Cell<bool>,
}

impl TerminalView {
    /// The agent this pane runs, when it is one next prompt and name
    /// commands work for (Claude Code, Codex).
    fn ceteris_agent(&self, screen: &str) -> Option<next_prompt::SuggestAgent> {
        next_prompt::detect_agent(self.running_program.as_deref(), screen)
    }

    fn ceteris_screen_tail(&self) -> Option<String> {
        let session = self.session.as_ref()?;
        let term = session.term.lock();
        if term.mode().contains(TermMode::ALT_SCREEN) {
            return None;
        }
        let lines = term.screen_lines();
        if lines == 0 || term.columns() == 0 {
            return None;
        }
        let start =
            Point::new(Line((lines - lines.min(next_prompt::SCREEN_LINES)) as i32), Column(0));
        let end = Point::new(Line(lines as i32 - 1), Column(term.columns() - 1));
        Some(term.bounds_to_string(start, end).trim().to_owned())
    }

    /// Called about once a second. When the agent goes from working to done
    /// or idle, asks for a guess of the next prompt (once per screen).
    pub(crate) fn ceteris_tick(&mut self, cx: &mut Context<Self>) {
        self.ceteris_model_tick(cx);
        let status = self.agent_activity.status();
        let previous = std::mem::replace(&mut self.ceteris_prompting.last_status, status);
        if previous != status {
            self.ceteris_titles_on_status(previous, status, cx);
        }
        if matches!(status, AgentStatus::Working | AgentStatus::Blocked) {
            self.ceteris_clear_suggestion(cx);
            return;
        }
        let finished = previous == AgentStatus::Working
            && matches!(status, AgentStatus::Done | AgentStatus::Idle);
        let enabled = cx
            .try_global::<crate::gpui_shell::config::Settings>()
            .is_some_and(|s| s.prompt_suggestions_enabled && !s.ceteris.next_prompt.native);
        if !finished || !enabled || self.exited.is_some() {
            return;
        }
        let Some(screen) = self.ceteris_screen_tail() else { return };
        if self.ceteris_agent(&screen).is_none() || screen == self.ceteris_prompting.last_screen {
            return;
        }
        self.ceteris_prompting.last_screen.clone_from(&screen);
        let generation = self.ceteris_prompting.generation;
        let pane = self.pane_id;
        let request = cx.background_executor().spawn(async move { next_prompt::suggest(&screen) });
        self.ceteris_prompting.task = Some(cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |view, cx| {
                let state = &mut view.ceteris_prompting;
                state.task = None;
                match result {
                    Ok(suggestion) if state.generation == generation => {
                        state.suggestion = suggestion;
                        cx.notify();
                    },
                    Ok(_) => {},
                    Err(error) => log::warn!("next_prompt: pane={pane} {error}"),
                }
            });
        }));
    }

    fn ceteris_clear_suggestion(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.ceteris_prompting;
        state.generation = state.generation.wrapping_add(1);
        state.task = None;
        if state.suggestion.take().is_some() {
            cx.notify();
        }
    }

    /// Bytes on their way to the PTY. Typing hides the chip (focus reports
    /// do not count), and `name:` becomes its command in agent tabs.
    pub(super) fn ceteris_filter_input(
        &mut self,
        bytes: Vec<u8>,
        cx: &mut Context<Self>,
    ) -> Vec<u8> {
        if !next_prompt::is_focus_report(&bytes) {
            self.ceteris_prompting.compact.typed(std::time::Instant::now());
            if self.ceteris_prompting.suggestion.is_some() {
                self.ceteris_clear_suggestion(cx);
            }
        }
        if self.ceteris_link_pane() {
            return self.ceteris_link_filter(bytes, cx);
        }
        let Some(settings) = crate::gpui_shell::config::ceteris(cx) else { return bytes };
        let names = &settings.name_commands;
        if !names.enabled || self.ceteris_agent("").is_none() {
            return bytes;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else { return bytes };
        let commands = names.commands.clone();
        let out = self.ceteris_prompting.names.feed(text, &commands);
        if out != text {
            log::debug!("name_commands: pane={} expanded a name", self.pane_id);
        }
        out.into_bytes()
    }

    /// Types the chip's text (no Enter) and hides the chip.
    pub(crate) fn accept_next_prompt(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.ceteris_prompting.suggestion.clone() else { return };
        self.ceteris_clear_suggestion(cx);
        self.apply_broadcast_text(&text, false, cx);
    }

    /// Types a saved prompt into this pane without sending it (ADR-060).
    /// One line goes in as typed keys. Several lines go in as one bracketed
    /// paste only in an agent pane whose program asked for that mode, so a
    /// newline cannot send it; anywhere else lines are joined with spaces.
    /// Tabs become spaces, since typed they would trigger completion.
    pub(crate) fn type_saved_prompt(&mut self, raw: &str, cx: &mut Context<Self>) {
        let multi = raw.trim_end().contains('\n');
        let agent = self.agent_activity.status() != AgentStatus::Unknown;
        let as_paste = multi && agent && self.term_mode().contains(TermMode::BRACKETED_PASTE);
        let flat = raw.replace('\t', " ");
        self.ceteris_clear_suggestion(cx);
        if as_paste {
            self.apply_broadcast_text(flat.trim_end(), true, cx);
        } else {
            let joined: Vec<&str> =
                flat.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
            self.apply_broadcast_text(&joined.join(" "), false, cx);
        }
    }

    /// The chip floating over the terminal (bottom right). Floating, not in
    /// layout: taking space would resize the PTY and make the agent redraw.
    pub(super) fn ceteris_overlay(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // The model veil goes last so it covers the chip during a switch.
        // The pinned typing line goes first: every button draws over it.
        let mut out: Vec<AnyElement> = self.ceteris_type_line(cx).into_iter().collect();
        out.extend(self.next_prompt_chip(cx));
        out.extend(self.ceteris_first_output_loader(cx));
        out.extend(self.ceteris_model_overlay(cx));
        out.extend(self.ceteris_link_overlay(cx));
        out
    }

    fn next_prompt_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = self.ceteris_prompting.suggestion.clone()?;
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        let (bg, fg, hover) = (theme.secondary, theme.secondary_foreground, theme.secondary_hover);
        let accept = div()
            .id("ceteris-next-prompt-accept")
            .debug_selector(|| "ceteris-next-prompt-accept".to_owned())
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .h(px(32.0))
            .pl(px(12.0))
            .pr(px(4.0))
            .cursor_pointer()
            .tooltip({
                let tip = language.text(crate::i18n::Message::CeterisNextPromptAcceptTip);
                move |window, cx| gpui_component::tooltip::Tooltip::new(tip).build(window, cx)
            })
            // Mouse down must not move focus: Claude Code reports focus loss
            // and would redraw under the click.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(|view, _, _, cx| view.accept_next_prompt(cx)))
            .child(Icon::new(IconName::Bot).size_3p5())
            .child(div().text_sm().truncate().child(text));
        let dismiss = div()
            .id("ceteris-next-prompt-dismiss")
            .debug_selector(|| "ceteris-next-prompt-dismiss".to_owned())
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .mr(px(2.0))
            // 2 in from the chip's edge: chip corner minus 2 is the item corner.
            .rounded(crate::gpui_shell::ceteris::look::item_radius())
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(|view, _, _, cx| view.ceteris_clear_suggestion(cx)))
            .child(Icon::new(IconName::Close).size_3p5());
        Some(
            div()
                .absolute()
                .right(px(16.0))
                // Above the split layout buttons, which share the bottom right.
                .bottom(px(crate::gpui_shell::ceteris::look::ABOVE_BAR))
                .max_w(px(560.0))
                .flex()
                .items_center()
                .rounded(crate::gpui_shell::ceteris::look::block_radius())
                .bg(bg)
                .text_color(fg)
                .shadow_md()
                .child(accept)
                .child(dismiss)
                .into_any_element(),
        )
    }
}
