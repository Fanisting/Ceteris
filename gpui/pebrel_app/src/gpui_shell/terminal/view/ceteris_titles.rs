//! Agent tab titles on one pane (Ceteris feature `agent-titles`, ADR-029):
//! "New Tab" until the agent has a task, agent titles shortened to the
//! user's limit, and optional AI titles written when the first prompt is sent
//! and after each turn.
//!
//! The workspace's manual tab name wins before `tab_label` runs, so a name
//! the user typed is never replaced. Pebrel's "static tab titles" setting
//! keeps its own directory labels.
//!
//! State lives in `ceteris_prompting::State` (one field on `TerminalView`).

use gpui::{App, Context, EventEmitter as _};

use crate::ai_agents::AgentStatus;
use crate::ceteris::agent_titles::{self, TitleStep};
use crate::i18n::Message;

use super::{TerminalView, TerminalViewEvent};

impl TerminalView {
    /// The label of an agent tab, or `None` to keep Pebrel's label (no
    /// agent, exited, static titles chosen, or a remote tab still waiting
    /// for a task: it keeps its host name, as the Electron build names SSH
    /// sessions `profile:path`, never New Tab).
    pub(super) fn ceteris_tab_label(&self, cx: &App) -> Option<String> {
        let label = self.ceteris_agent_label(cx)?;
        let new_tab =
            crate::gpui_shell::config::ui_language(cx).text(Message::CeterisAgentTitlesNewTab);
        (label != new_tab || self.ssh_destination.is_none()).then_some(label)
    }

    /// The Ceteris label of an agent tab, or `None` when this is no running
    /// agent tab Ceteris names.
    fn ceteris_agent_label(&self, cx: &App) -> Option<String> {
        if crate::gpui_shell::config::static_tab_titles(cx) || self.exited.is_some() {
            return None;
        }
        let program = self
            .running_program
            .as_deref()
            .or_else(|| self.ai_session.as_ref().map(|session| session.source.as_str()))?;
        crate::ai_agents::AgentKind::parse(program)?;
        let settings = &crate::gpui_shell::config::ceteris(cx)?.agent_titles;
        let new_tab =
            crate::gpui_shell::config::ui_language(cx).text(Message::CeterisAgentTitlesNewTab);
        let ai = settings.ai.then(|| self.ceteris_prompting.ai_title.as_deref()).flatten();
        Some(agent_titles::agent_tab_label(
            self.reported_ai_task(),
            ai,
            settings.max_chars as usize,
            new_tab,
        ))
    }

    /// Follows the agent's turns (see [`agent_titles::title_step`]): remembers
    /// the screen when a turn starts, and asks for an AI title on the first
    /// prompt and after each turn if the user turned that on.
    ///
    /// Reads `ceteris_screen_text`, not the next prompt tail: a new Claude Code
    /// tab draws at the top of a tall pane, and full screen agents need titles too.
    pub(super) fn ceteris_titles_on_status(
        &mut self,
        previous: AgentStatus,
        status: AgentStatus,
        cx: &mut Context<Self>,
    ) {
        let titled = self.ceteris_prompting.ai_title.is_some();
        let step = agent_titles::title_step(previous, status, titled);
        if matches!(step, TitleStep::Remember | TitleStep::NameFromPrompt) {
            self.ceteris_prompting.prompt_screen = self.ceteris_screen_text();
        }
        let screen = match step {
            TitleStep::Nothing | TitleStep::Remember => return,
            TitleStep::NameFromPrompt => None,
            TitleStep::NameFromTurn => self.ceteris_screen_text(),
        };
        let Some(settings) = crate::gpui_shell::config::ceteris(cx) else { return };
        let settings = settings.agent_titles.clone();
        if !settings.ai || self.ceteris_agent_label(cx).is_none() {
            return;
        }
        let input = agent_titles::TitleInput {
            screen,
            prompt_screen: self.ceteris_prompting.prompt_screen.clone(),
            current_title: self.ceteris_prompting.ai_title.clone().unwrap_or_default(),
            agent_title: self.reported_ai_task().map(str::to_owned),
            guide: settings.guide,
            max_chars: settings.max_chars as usize,
        };
        let pane = self.pane_id;
        let request =
            cx.background_executor().spawn(async move { agent_titles::ask_title(&input) });
        self.ceteris_prompting.title_task = Some(cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |view, cx| {
                view.ceteris_prompting.title_task = None;
                match result {
                    Ok(Some(title)) => view.ceteris_prompting.ai_title = Some(title),
                    Ok(None) => return,
                    Err(error) => {
                        // Fall back to the agent's own title until the model answers again.
                        log::warn!("agent_titles: pane={pane} {error}");
                        view.ceteris_prompting.ai_title = None;
                    },
                }
                cx.emit(TerminalViewEvent::TitleChanged);
                cx.notify();
            });
        }));
    }
}
