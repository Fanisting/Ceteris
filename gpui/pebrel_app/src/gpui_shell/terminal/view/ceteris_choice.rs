//! The prompt an agent stopped at, for the Ceteris decision panel (ADR-035,
//! fix/choice-panel-wide option A): read it off this pane's screen as styled
//! rows, and answer it by typing into the pane.
//!
//! Key design:
//! - The pane owns its screen. The panel shows what [`TerminalView::ceteris_choice_view`]
//!   returns and asks [`TerminalView::ceteris_answer_choice`] to act; the
//!   answer re-reads the screen before every keystroke stage, so a stale panel
//!   cannot type into whatever the agent does next.
//! - Rows keep the agent's colours, resolved through this pane's palette, so
//!   the copy matches the tab whatever the theme.
//! - Stages of a pick (Electron `session-manager.ts::typeChoice`):
//!
//!   ```text
//!   arrows ──(pointer on target)──┬─ none ── Enter (multi-select: Enter ticks)
//!                                 ├─ type ── clear old text, text ─(shown)─ Enter
//!                                 │          (multi-select: no Enter, typing ticks it)
//!                                 └─ chat ── Enter ─(prompt gone)─ message, Enter
//!   ```
//!
//! Do not draw the panel here; `gpui_shell/ceteris/choice_panel.rs` does.

use std::time::{Duration, Instant};

use gpui::{Context, Hsla, Rgba, Task};
use pebrel_terminal::grid::Dimensions as _;
use pebrel_terminal::index::{Column, Line};
use pebrel_terminal::term::TermMode;
use pebrel_terminal::term::cell::Flags;
use pebrel_terminal::vte::ansi::{Color, NamedColor};

use super::TerminalView;
use crate::ceteris::agent_phase::AgentPhase;
use crate::ceteris::choice_prompt::{
    ChoiceInput, ChoicePrompt, move_keys, one_line_answer, read_choice_prompt,
};

/// Rows of the screen bottom the prompt is read from.
const SCREEN_ROWS: usize = 60;
const POLL: Duration = Duration::from_millis(50);
const STEP_TIMEOUT: Duration = Duration::from_millis(1500);
const LEAVE_TIMEOUT: Duration = Duration::from_millis(4000);
const SUBMIT_DELAY: Duration = Duration::from_millis(150);
const MAX_TEXT: usize = 4000;

/// One run of equally styled cells.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StyledRun {
    pub(crate) text: String,
    pub(crate) fg: Hsla,
    pub(crate) bg: Option<Hsla>,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) underline: bool,
}

/// The prompt plus its rows as drawn: `rows[k]` is screen text row
/// `prompt.region.from + k`.
#[derive(Clone, Debug)]
pub(crate) struct ChoiceView {
    pub(crate) prompt: ChoicePrompt,
    pub(crate) rows: Vec<Vec<StyledRun>>,
    /// The pane's own background, for the panel's copy of the screen.
    pub(crate) background: Hsla,
}

/// What the panel asks for.
#[derive(Clone, Debug)]
pub(crate) enum ChoiceAction {
    /// Pick the option with this printed number; `text` for type and chat options.
    Pick { index: usize, text: String },
    /// Tab: the next page of a paged prompt.
    NextPage,
}

/// Why an answer was not sent; the panel shows it and offers the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChoiceRefusal {
    NoPrompt,
    OptionGone,
    TextNeeded,
    NotPaged,
    PointerStuck,
    PromptStuck,
    Busy,
}

fn hsla(color: Rgba) -> Hsla {
    color.into()
}

impl TerminalView {
    /// The screen rows the prompt reader looks at, as text, oldest first.
    fn ceteris_choice_text(&self) -> Option<(Vec<String>, usize)> {
        let session = self.session.as_ref()?;
        let term = session.term.lock();
        let (lines, columns) = (term.screen_lines(), term.columns());
        if lines == 0 || columns == 0 {
            return None;
        }
        let first = lines - lines.min(SCREEN_ROWS);
        let grid = term.grid();
        let rows = (first..lines)
            .map(|line| {
                let row = &grid[Line(line as i32)];
                let mut text: String = (0..columns)
                    .map(|column| &row[Column(column)])
                    .filter(|cell| {
                        !cell
                            .flags
                            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                    })
                    .map(|cell| cell.c)
                    .collect();
                text.truncate(text.trim_end().len());
                text
            })
            .collect();
        Some((rows, first))
    }

    fn ceteris_read_prompt(&self) -> Option<ChoicePrompt> {
        let (rows, _) = self.ceteris_choice_text()?;
        read_choice_prompt(&rows.join("\n"))
    }

    /// The prompt this pane's agent waits at, with its rows as drawn. `None`
    /// while the agent does not wait or the screen does not read as a prompt.
    pub(crate) fn ceteris_choice_view(&self) -> Option<ChoiceView> {
        if self.ceteris_phase().phase() != Some(AgentPhase::Blocked) {
            return None;
        }
        let (text, first) = self.ceteris_choice_text()?;
        let prompt = read_choice_prompt(&text.join("\n"))?;
        let session = self.session.as_ref()?;
        let term = session.term.lock();
        let grid = term.grid();
        let columns = term.columns();
        let overrides = term.colors();
        let rows = (prompt.region.from..=prompt.region.to)
            .map(|row| {
                let line = &grid[Line((first + row) as i32)];
                let cells: Vec<_> = (0..columns).map(|column| &line[Column(column)]).collect();
                // Last cell worth drawing: a character, or a blank with a background.
                let end = cells
                    .iter()
                    .rposition(|cell| {
                        cell.c != ' ' || !matches!(cell.bg, Color::Named(NamedColor::Background))
                    })
                    .map_or(0, |at| at + 1);
                let mut runs: Vec<StyledRun> = Vec::new();
                for cell in &cells[..end] {
                    if cell
                        .flags
                        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                    {
                        continue;
                    }
                    let bold = cell.flags.contains(Flags::BOLD);
                    let dim = cell.flags.contains(Flags::DIM);
                    let mut fg = hsla(self.palette.resolve_styled(cell.fg, overrides, bold, dim));
                    let mut bg = (!matches!(cell.bg, Color::Named(NamedColor::Background)))
                        .then(|| hsla(self.palette.resolve(cell.bg, overrides, false)));
                    if cell.flags.contains(Flags::INVERSE) {
                        let back = bg.unwrap_or_else(|| hsla(self.palette.background));
                        bg = Some(fg);
                        fg = back;
                    }
                    let run = StyledRun {
                        text: cell.c.to_string(),
                        fg,
                        bg,
                        bold,
                        italic: cell.flags.contains(Flags::ITALIC),
                        underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
                    };
                    match runs.last_mut() {
                        Some(last)
                            if (last.fg, last.bg, last.bold, last.italic, last.underline)
                                == (run.fg, run.bg, run.bold, run.italic, run.underline) =>
                        {
                            last.text.push(cell.c);
                        },
                        _ => runs.push(run),
                    }
                }
                runs
            })
            .collect();
        Some(ChoiceView { prompt, rows, background: hsla(self.palette.background) })
    }

    /// Answers the prompt on screen. Runs in stages, re-reading the screen
    /// before each; the task resolves once the last keys are sent.
    pub(crate) fn ceteris_answer_choice(
        &mut self,
        action: ChoiceAction,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), ChoiceRefusal>> {
        if self.ceteris_prompting.choice_busy {
            return Task::ready(Err(ChoiceRefusal::Busy));
        }
        let Some(prompt) = self.ceteris_read_prompt() else {
            return Task::ready(Err(ChoiceRefusal::NoPrompt));
        };
        let pane = self.pane_id;
        let (index, raw) = match action {
            ChoiceAction::NextPage => {
                if prompt.steps.is_empty() || prompt.reviewing {
                    return Task::ready(Err(ChoiceRefusal::NotPaged));
                }
                log::info!("ceteris choice: pane={pane} next page");
                self.write_bytes(b"\t".to_vec());
                return Task::ready(Ok(()));
            },
            ChoiceAction::Pick { index, text } => (index, text),
        };
        let Some(target) = prompt.options.iter().find(|o| o.index == index).cloned() else {
            return Task::ready(Err(ChoiceRefusal::OptionGone));
        };
        let raw: String = raw.chars().take(MAX_TEXT).collect();
        let text = if target.input == ChoiceInput::Type {
            one_line_answer(&raw)
        } else {
            raw.trim().to_owned()
        };
        if target.input == ChoiceInput::Type && text.is_empty() {
            return Task::ready(Err(ChoiceRefusal::TextNeeded));
        }
        log::info!(
            "ceteris choice: pane={pane} option {} {:?} input={:?} from pos {} to {} chars={}",
            target.index,
            target.label,
            target.input,
            prompt.pointer,
            target.pos,
            text.chars().count()
        );
        self.ceteris_prompting.choice_busy = true;
        let multi_select = prompt.multi_select;
        let from = prompt.pointer;
        cx.spawn(async move |view, cx| {
            let result = answer(view.clone(), cx, target, text, from, multi_select).await;
            let _ = view.update(cx, |view, _| view.ceteris_prompting.choice_busy = false);
            if let Err(reason) = result {
                log::warn!("ceteris choice: pane={pane} answer stopped: {reason:?}");
            }
            result
        })
    }
}

type View = gpui::WeakEntity<TerminalView>;

fn write(view: &View, cx: &mut gpui::AsyncApp, bytes: Vec<u8>) -> Result<(), ChoiceRefusal> {
    view.update(cx, |view, _| view.write_bytes(bytes)).map_err(|_| ChoiceRefusal::NoPrompt)
}

/// Polls the screen until `ok` holds for the prompt on it (`None`: no prompt).
async fn wait_for(
    view: &View,
    cx: &mut gpui::AsyncApp,
    timeout: Duration,
    ok: impl Fn(Option<&ChoicePrompt>) -> bool,
) -> bool {
    let until = Instant::now() + timeout;
    loop {
        let Ok(prompt) = view.update(cx, |view, _| view.ceteris_read_prompt()) else {
            return false;
        };
        if ok(prompt.as_ref()) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        cx.background_executor().timer(POLL).await;
    }
}

async fn answer(
    view: View,
    cx: &mut gpui::AsyncApp,
    target: crate::ceteris::choice_prompt::ChoiceOption,
    text: String,
    from: usize,
    multi_select: bool,
) -> Result<(), ChoiceRefusal> {
    if from != target.pos {
        write(&view, cx, move_keys(from, target.pos).into_bytes())?;
        let pos = target.pos;
        if !wait_for(&view, cx, STEP_TIMEOUT, |p| p.is_some_and(|p| p.pointer == pos)).await {
            return Err(ChoiceRefusal::PointerStuck);
        }
    }
    match target.input {
        ChoiceInput::Type => {
            // Text typed there earlier is still in the field; the row shows it.
            let old = if target.label.starts_with("Type something")
                || target.label.starts_with("Other")
            {
                0
            } else {
                target.label.chars().count()
            };
            let mut bytes = vec![0x7f; old];
            bytes.extend_from_slice(text.as_bytes());
            write(&view, cx, bytes)?;
            let head: String = text.chars().take(8).collect();
            let pos = target.pos;
            let shown = wait_for(&view, cx, STEP_TIMEOUT, |p| {
                p.and_then(|p| p.options.iter().find(|o| o.pos == pos))
                    .is_some_and(|o| o.label.starts_with(&head))
            })
            .await;
            if !shown {
                return Err(ChoiceRefusal::PointerStuck);
            }
            // In a multi-select list the typed row is ticked already; Enter
            // would untick it. The user pages on.
            if multi_select {
                return Ok(());
            }
            cx.background_executor().timer(SUBMIT_DELAY).await;
            write(&view, cx, b"\r".to_vec())
        },
        ChoiceInput::None => write(&view, cx, b"\r".to_vec()),
        ChoiceInput::Chat => {
            write(&view, cx, b"\r".to_vec())?;
            if text.is_empty() {
                return Ok(());
            }
            // The message goes to the agent's normal input once the prompt left.
            if !wait_for(&view, cx, LEAVE_TIMEOUT, |p| p.is_none()).await {
                return Err(ChoiceRefusal::PromptStuck);
            }
            let multiline = text.contains(['\r', '\n']);
            let bracketed = view
                .update(cx, |view, _| view.term_mode().contains(TermMode::BRACKETED_PASTE))
                .map_err(|_| ChoiceRefusal::NoPrompt)?;
            let body = match (multiline, bracketed) {
                (true, true) => format!("\x1b[200~{text}\x1b[201~"),
                (true, false) => one_line_answer(&text),
                (false, _) => text,
            };
            write(&view, cx, body.into_bytes())?;
            cx.background_executor().timer(SUBMIT_DELAY).await;
            write(&view, cx, b"\r".to_vec())
        },
    }
}
