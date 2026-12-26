//! "Show last answer" on an agent pane (ADR-064): writes the agent's newest
//! answer as `last-answer.md` in a temp folder and opens it beside the pane
//! in the Ceteris viewer, where Markdown, tables and math render.
//!
//! Which text:
//! - Fast path: the final answer the agent reported in its Stop hook
//!   (`self.answers`), when the turn is over (the pane is not working). No
//!   file is read.
//! - Otherwise the agent's transcript (`ceteris::last_answer`): while the
//!   agent works it gives its newest text so far, and a page note says so;
//!   after a new prompt without text yet it gives the answer before it.
//! - A working pane with no transcript to read (SSH, WSL) falls back to the
//!   Stop hook answer marked as the answer to the prompt before.
//!
//! Do not send anything to the agent here: this is a reader (13.2). Do not
//! write anywhere but the temp folder of `last_answer::page_dir`.

use gpui::{Context, Window};

use super::TerminalView;
use crate::ai_agents::AgentStatus;
use crate::ceteris::agent_model::ModelAgent;
use crate::ceteris::last_answer::{self, LastAnswer, PageSource};
use crate::ceteris::last_answer_lookup;
use crate::gpui_shell::toast::ToastKind;
use crate::i18n::Message;

/// What the transcript lookup needs from the pane.
struct TranscriptTarget {
    agent: ModelAgent,
    cwd: std::path::PathBuf,
    /// The conversation id the agent's hooks gave this pane, when known.
    id: Option<String>,
}

impl TerminalView {
    /// The Stop hook answer of this pane: its agent and text.
    fn hook_answer(&self) -> Option<(ModelAgent, String)> {
        let snapshot = self.answers.latest.as_ref()?;
        let text = snapshot.content.source()?;
        Some((ModelAgent::parse(&snapshot.provider)?, text.to_string()))
    }

    /// A local Claude Code or Codex pane whose transcript can be looked up.
    fn transcript_target(&self) -> Option<TranscriptTarget> {
        if self.ssh_destination.is_some() || self.wsl_distro().is_some() {
            return None;
        }
        let agent = ModelAgent::parse(&self.session_agent()?.source)?;
        let cwd = self.local_cwd()?;
        let id = self
            .ai_session
            .as_ref()
            .filter(|identity| ModelAgent::parse(&identity.source) == Some(agent))
            .map(|identity| identity.session_id.clone());
        Some(TranscriptTarget { agent, cwd, id })
    }

    /// Whether the tab menu offers "Show last answer".
    pub(crate) fn has_last_answer(&self) -> bool {
        self.hook_answer().is_some() || self.transcript_target().is_some()
    }

    /// Writes the newest answer as a page and opens it beside this pane.
    /// The transcript is read on the background executor; failures become a
    /// toast and a log line naming the file.
    pub(crate) fn show_last_answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let language = crate::gpui_shell::config::ui_language(cx);
        let pane_id = self.pane_id;
        let working = self.agent_activity.status() == AgentStatus::Working;
        let hook = self.hook_answer();
        let target = self.transcript_target();
        let dir = last_answer::page_dir(&std::env::temp_dir(), pane_id);
        let work = cx.background_executor().spawn(async move {
            let (agent, answer, source) = match (hook, target) {
                (Some((agent, text)), target) if !working || target.is_none() => {
                    let answer = LastAnswer {
                        text,
                        at: None,
                        earlier_turn: working,
                        in_progress: false,
                        complete: true,
                    };
                    (agent, Some(answer), PageSource::StopHook)
                },
                (_, Some(target)) => {
                    let dirs = crate::ceteris::agent_skills::Dirs::from_env();
                    let cwds = [target.cwd.clone()];
                    let Some((file, how)) =
                        last_answer_lookup::find(target.agent, &dirs, &cwds, target.id.as_deref())
                    else {
                        return Ok(None);
                    };
                    let answer = last_answer::read(&file, target.agent).map_err(|error| {
                        format!(
                            "reading {} failed: {error}. The file may have moved; try again \
                             once the agent has written",
                            file.display()
                        )
                    })?;
                    let by_folder = how == last_answer_lookup::How::Folder;
                    (target.agent, answer, PageSource::Transcript { file, by_folder })
                },
                // Only (None, None) gets here: a hook answer without a target took the first arm.
                (_, None) => return Ok(None),
            };
            log::info!(
                "ceteris last answer: pane={pane_id} source={source:?} working={working} \
                 found={}",
                answer.is_some()
            );
            let page = last_answer::page(agent, answer.as_ref(), &source, language);
            last_answer::write_page(&dir, &page).map(Some).map_err(|error| {
                format!(
                    "writing {} failed: {error}. The temp folder may be full or read only",
                    dir.display()
                )
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |_, window, cx| match result {
                Ok(Some(path)) => {
                    crate::gpui_shell::ceteris::viewer::open_beside(
                        pane_id,
                        vec![path],
                        window,
                        cx,
                    );
                    window.refresh();
                },
                Ok(None) => crate::gpui_shell::toast::toast(
                    window,
                    cx,
                    ToastKind::Info,
                    language.text(Message::CeterisLastAnswerNoTranscript),
                ),
                Err(error) => {
                    log::warn!("ceteris last answer: pane={pane_id}: {error}");
                    crate::gpui_shell::toast::toast(
                        window,
                        cx,
                        ToastKind::Warning,
                        language.format(Message::CeterisLastAnswerFailed, &[("error", &error)]),
                    );
                },
            });
        })
        .detach();
    }
}
