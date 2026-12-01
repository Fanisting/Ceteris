//! The prompt an agent stopped at, read from the end of its screen (ADR-035):
//! approval boxes, single and multi-select AskUserQuestion with descriptions
//! and previews, its "Type something" field, "Chat about this", the pages of a
//! several-question prompt and its review page. Ported from Electron
//! `src/shared/agent-phase.ts` (`readChoicePrompt`, `moveKeys`).
//!
//! Rules: option rows count 1, 2, 3 in order, and a new "1." starts the set
//! over, so the last numbered run on screen wins and a numbered list in the
//! agent's prose above the prompt cannot pass for it. The pointer must sit on
//! an option or on multi-select's Submit row; only a live prompt draws it.
//! Every row the arrow keys stop on gets a position, the Submit row included,
//! so moving the pointer is a plain count.
//!
//! Pure text in, model out. The GPUI panel lives in
//! `gpui_shell/ceteris/choice_panel.rs`; do not read terminals here.

use std::sync::LazyLock;

use regex::Regex;

/// Non-empty rows the reader looks at: a prompt with long descriptions is tall.
const READ_ROWS: usize = 40;
/// Rows after the last option searched for the footer.
const TAIL_ROWS: usize = 4;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| panic!("choice prompt regex {pattern}: {error}"))
}

static OPTION_ROW: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*[│|]?\s*([❯›>])?\s*(\d+)\.\s+(.*?)\s*[│|]?\s*$"));
static SUBMIT_ROW: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*([❯›>])?\s+Submit\s*$"));
/// "Chat about this" without a number (options with previews, Claude Code 2.1.322).
static CHAT_ROW: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*([❯›>])?\s+Chat about this\s*$"));
/// The preview box Claude Code draws right of the options, cut off their labels.
static PREVIEW_COLUMN: LazyLock<Regex> = LazyLock::new(|| re(r"\s{2,}[│┌└├].*$"));
static CHECKBOX: LazyLock<Regex> = LazyLock::new(|| re(r"^\[([✔✓xX ])\]\s*"));
/// The mark after the answer already given, when the user steps back a page.
static CHOSEN_MARK: LazyLock<Regex> = LazyLock::new(|| re(r"\s+[✔✓]$"));
/// The tab strip of a paged AskUserQuestion: "←  ☐ Colour  ☒ Size  ✔ Submit  →".
static STEP_STRIP: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*←\s+(.*?)\s+→\s*$"));
static REVIEW_TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*Review your answers\s*$"));
static REVIEW_QUESTION: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*Ready to submit your answers\?\s*$"));
static ENDS_DESCRIPTION: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*[│|]?\s*(?:[─━╌═╭╮╰╯]|.*\bEsc to cancel\b|.*\bEnter to select\b)"));
/// Indented under its option, inside box edges if any; checked separately that
/// it does not start with a preview box edge (the regex crate has no lookahead).
static DESCRIPTION_ROW: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*[│|]?\s{3,}(\S.*?)\s*[│|]?\s*$"));
static NOT_A_QUESTION: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*[│|]?\s*(?:[─━╭╮╰╯┃═←]|☐|☑|☒|$)"));
/// The top edge of a prompt: the rule above an approval or AskUserQuestion, or
/// an older approval box top. The dashed rules around a diff (╌) do not count.
static PROMPT_TOP: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(?:╭[─━]|[─━]{8,})"));
static PROMPT_TAIL: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*╰|\bEsc to cancel\b|\bEnter to select\b"));
static QUESTION_EDGES: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*[│|]\s*|\s*[│|]\s*$"));
/// Options that open a text field in place: typing replaces the label.
static TYPE_OPTION: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:Type something|Other\b)"));
/// Options that leave the prompt so the user writes in the agent's own input.
static CHAT_OPTION: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:Chat about this|No, and tell (?:Claude|Codex)\b)"));

/// What answering an option needs besides choosing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChoiceInput {
    None,
    /// A text field in place ("Type something"): text is required.
    Type,
    /// Leaves the prompt for the agent's own input; text is optional.
    Chat,
}

/// Rows of the screen text, inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScreenRows {
    pub(crate) from: usize,
    pub(crate) to: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChoiceOption {
    /// The number the agent printed, 1-based.
    pub(crate) index: usize,
    /// The label without the agent's marks (box, the ✔ of an earlier answer).
    pub(crate) label: String,
    /// Where the arrow keys stop on this row, 0-based.
    pub(crate) pos: usize,
    pub(crate) description: String,
    pub(crate) pointed: bool,
    pub(crate) input: ChoiceInput,
    /// Multi-select: whether its box is ticked. `None` in a single-select list.
    pub(crate) checked: Option<bool>,
    /// A page the user stepped back into: this was the answer given before.
    pub(crate) chosen: bool,
    pub(crate) rows: ScreenRows,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChoiceStep {
    pub(crate) label: String,
    pub(crate) done: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChoicePrompt {
    pub(crate) question: String,
    pub(crate) options: Vec<ChoiceOption>,
    /// The arrow-key position the pointer is on.
    pub(crate) pointer: usize,
    pub(crate) multi_select: bool,
    /// Pages of a paged AskUserQuestion, without the final Submit page.
    pub(crate) steps: Vec<ChoiceStep>,
    pub(crate) reviewing: bool,
    pub(crate) review: Vec<String>,
    /// The rows the whole prompt takes, from its top rule to its footer.
    pub(crate) region: ScreenRows,
}

fn option_input(label: &str) -> ChoiceInput {
    if CHAT_OPTION.is_match(label) {
        ChoiceInput::Chat
    } else if TYPE_OPTION.is_match(label) {
        ChoiceInput::Type
    } else {
        ChoiceInput::None
    }
}

fn read_steps(row: &str) -> Vec<ChoiceStep> {
    let Some(captures) = STEP_STRIP.captures(row) else { return Vec::new() };
    static ITEM: LazyLock<Regex> = LazyLock::new(|| re(r"^([☐☒☑✔])\s+(.+)$"));
    static GAP: LazyLock<Regex> = LazyLock::new(|| re(r"\s{2,}"));
    GAP.split(&captures[1])
        .filter_map(|item| {
            let item = ITEM.captures(item.trim())?;
            (&item[1] != "✔")
                .then(|| ChoiceStep { label: item[2].trim().to_owned(), done: &item[1] != "☐" })
        })
        .collect()
}

/// The prompt at the end of `screen` (rows joined by `\n`), or `None` when the
/// rows do not read as a live prompt. The caller checks the agent waits first.
pub(crate) fn read_choice_prompt(screen: &str) -> Option<ChoicePrompt> {
    let all: Vec<&str> = screen.split('\n').collect();
    let mut line_of: Vec<usize> =
        all.iter().enumerate().filter(|(_, row)| !row.trim().is_empty()).map(|(i, _)| i).collect();
    if line_of.len() > READ_ROWS {
        line_of.drain(..line_of.len() - READ_ROWS);
    }
    let rows: Vec<&str> = line_of.iter().map(|&i| all[i]).collect();

    let mut options: Vec<ChoiceOption> = Vec::new();
    let mut first: Option<usize> = None;
    let mut pos = 0;
    let mut submit_pos: Option<usize> = None;
    let mut submit_pointed = false;
    let mut last: Option<usize> = None;
    let mut chat_row: Option<usize> = None;
    for (i, row) in rows.iter().enumerate() {
        if let Some(submit) = SUBMIT_ROW.captures(row)
            && !options.is_empty()
        {
            submit_pos = Some(pos);
            submit_pointed = submit.get(1).is_some();
            pos += 1;
            last = None;
            continue;
        }
        if let Some(chat) = CHAT_ROW.captures(row)
            && !options.is_empty()
            && chat_row.is_none()
        {
            chat_row = Some(options.len());
            options.push(ChoiceOption {
                index: options.len() + 1,
                label: "Chat about this".to_owned(),
                pos,
                description: String::new(),
                pointed: chat.get(1).is_some(),
                input: ChoiceInput::Chat,
                checked: None,
                chosen: false,
                rows: ScreenRows { from: line_of[i], to: line_of[i] },
            });
            pos += 1;
            last = None;
            continue;
        }
        let Some(m) = OPTION_ROW.captures(row) else {
            if last.is_some() && ENDS_DESCRIPTION.is_match(row) {
                last = None;
            }
            let description = last
                .and_then(|_| DESCRIPTION_ROW.captures(row))
                .filter(|d| !d[1].starts_with(['│', '┌', '└', '├', '┐', '┘']));
            match (last, description) {
                (Some(at), Some(d)) => {
                    let option = &mut options[at];
                    if option.description.is_empty() {
                        option.description = d[1].to_owned();
                    } else {
                        option.description = format!("{} {}", option.description, &d[1]);
                    }
                    option.rows.to = line_of[i];
                },
                // Descriptions sit right under their option; anything else ends them.
                _ => last = None,
            }
            continue;
        };
        let index: usize = m[2].parse().unwrap_or(0);
        if index == 1 {
            options.clear();
            first = Some(i);
            pos = 0;
            submit_pos = None;
            submit_pointed = false;
            chat_row = None;
        } else if index != options.len() + 1 {
            continue;
        }
        let mut label = PREVIEW_COLUMN.replace(m[3].trim(), "").into_owned();
        let mut checked = None;
        if let Some(found) = CHECKBOX.captures(&label) {
            checked = Some(&found[1] != " ");
            let skip = found[0].len();
            label = label[skip..].to_owned();
        }
        let chosen = CHOSEN_MARK.is_match(&label);
        if chosen {
            label = CHOSEN_MARK.replace(&label, "").into_owned();
        }
        options.push(ChoiceOption {
            index,
            input: option_input(&label),
            label,
            description: String::new(),
            pos,
            pointed: m.get(1).is_some(),
            checked,
            chosen,
            rows: ScreenRows { from: line_of[i], to: line_of[i] },
        });
        last = Some(options.len() - 1);
        pos += 1;
    }
    let first = first?;
    if options.is_empty() {
        return None;
    }
    // Text typed into AskUserQuestion's field replaces "Type something"; the
    // field is always the row just above "Chat about this".
    if let Some(chat_at) = options.iter().position(|o| o.label.starts_with("Chat about this"))
        && chat_at > 0
        && chat_row.is_none()
        && options[chat_at - 1].input == ChoiceInput::None
    {
        options[chat_at - 1].input = ChoiceInput::Type;
    }
    // With previews the option above keeps its ❯ while the pointer is on chat.
    if let Some(chat) = chat_row
        && options[chat].pointed
    {
        for (at, option) in options.iter_mut().enumerate() {
            option.pointed = at == chat;
        }
    }
    let pointer = match options.iter().find(|o| o.pointed) {
        Some(option) => option.pos,
        None if submit_pointed => submit_pos?,
        None => return None,
    };

    let question = rows[..first]
        .iter()
        .rev()
        .find(|row| !NOT_A_QUESTION.is_match(row))
        .map(|row| QUESTION_EDGES.replace_all(row, "").trim().to_owned())
        .unwrap_or_default();
    let steps = rows[..first]
        .iter()
        .rev()
        .map(|row| read_steps(row))
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let title_at = rows.iter().position(|r| REVIEW_TITLE.is_match(r));
    let ask_at = rows.iter().position(|r| REVIEW_QUESTION.is_match(r));
    let (reviewing, review) = match (title_at, ask_at) {
        (Some(title), Some(ask)) if ask > title && ask < first => (
            true,
            rows[title + 1..ask]
                .iter()
                .map(|r| r.trim().to_owned())
                .filter(|r| !r.is_empty())
                .collect(),
        ),
        _ => (false, Vec::new()),
    };
    let region = prompt_region(&rows, &line_of, first, &options);
    Some(ChoicePrompt {
        question,
        multi_select: options.iter().any(|o| o.checked.is_some()),
        options,
        pointer,
        steps,
        reviewing,
        review,
        region,
    })
}

/// The rows the whole prompt takes: from its top rule (or box top) down to its
/// footer. Without a top rule it starts at the tab strip or the question.
fn prompt_region(
    rows: &[&str],
    line_of: &[usize],
    first: usize,
    options: &[ChoiceOption],
) -> ScreenRows {
    let mut top = (0..first).rev().find(|&i| PROMPT_TOP.is_match(rows[i]));
    if top.is_none() {
        let mut at = first;
        for i in (0..first).rev() {
            if STEP_STRIP.is_match(rows[i]) {
                at = i;
                break;
            }
            if at == first && !NOT_A_QUESTION.is_match(rows[i]) {
                at = i;
            } else if at != first {
                break;
            }
        }
        top = Some(at);
    }
    let top = top.unwrap_or(first);
    let mut to = options.last().map_or(line_of[first], |o| o.rows.to);
    if let Some(last_at) = line_of.iter().position(|&line| line == to) {
        for i in last_at + 1..rows.len().min(last_at + 1 + TAIL_ROWS) {
            if PROMPT_TAIL.is_match(rows[i]) {
                to = line_of[i];
            }
        }
    }
    ScreenRows { from: line_of[top], to }
}

/// Arrow keys that move the pointer between two positions; no Enter.
pub(crate) fn move_keys(from: usize, to: usize) -> String {
    let step = if to > from { "\x1b[B" } else { "\x1b[A" };
    step.repeat(from.abs_diff(to))
}

/// Text for a prompt's one-line field: each run of line breaks becomes one
/// space, other control characters go.
pub(crate) fn one_line_answer(text: &str) -> String {
    static BREAKS: LazyLock<Regex> = LazyLock::new(|| re(r"[\r\n]+"));
    let spaced = BREAKS.replace_all(text, " ");
    spaced.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_owned()
}

#[cfg(test)]
#[path = "choice_prompt_tests.rs"]
mod tests;
