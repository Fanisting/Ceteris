//! Short agent tab titles (Ceteris feature `agent-titles`, ADR-029).
//!
//! An agent tab is named "New Tab" until the agent reports a task; a title
//! that only names the agent does not count. Agent titles lose leading
//! spinners and symbols and are cut to the user's limit (8..=60, default 24).
//! Optionally a model writes the title, following the user's guide: once when
//! the first prompt is sent, so "New Tab" goes at once, and after each turn from
//! the last prompt and the screen. It answers KEEP while the task is the same or
//! when no task was stated yet. Manual names are never overwritten (the workspace's custom
//! name wins before any of this runs).
//!
//! Pure rules plus [`ask_title`], which calls the prediction provider through
//! `next_prompt::client`. Do not touch GPUI here.

use crate::ai_agents::AgentStatus;
use crate::ceteris::next_prompt::client;

pub(crate) const DEFAULT_GUIDE: &str = "Two to four words naming the task, like a short \
commit subject. Start with a verb or the thing being worked on. Use the language the user \
writes in. No quotes, no ending punctuation, and no agent, app or folder names.";

const MAX_SCREEN_CHARS: usize = 4000;
const MAX_PROMPT_CHARS: usize = 2000;
const MAX_GUIDE_CHARS: usize = 2000;

/// What a change of agent status means for the tab's AI title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TitleStep {
    Nothing,
    /// A turn started: remember the screen, which shows the prompt.
    Remember,
    /// The first prompt of a tab without a title: remember it and ask now.
    NameFromPrompt,
    /// A turn ended: ask with the prompt and the screen now.
    NameFromTurn,
}

/// ```text
/// Idle/Done --prompt--> Working : NameFromPrompt without a title, else Remember
/// Unknown -----------> Working : Remember (a starting agent reads as Working
///                                before the user typed anything)
/// Blocked --answer---> Working : Nothing (same turn; the screen shows an approval,
///                                not the prompt)
/// Working -----------> Idle/Done : NameFromTurn
/// ```
pub(crate) fn title_step(previous: AgentStatus, status: AgentStatus, titled: bool) -> TitleStep {
    use AgentStatus::{Blocked, Done, Idle, Unknown, Working};
    match (previous, status) {
        (Idle | Done, Working) if !titled => TitleStep::NameFromPrompt,
        (Idle | Done | Unknown, Working) => TitleStep::Remember,
        (Working, Idle | Done) => TitleStep::NameFromTurn,
        (Blocked | Working, Working) | (_, Idle | Done | Blocked | Unknown) => TitleStep::Nothing,
    }
}

/// Product names an agent may put in its title before it has a task.
const AGENT_PRODUCT_TITLES: &[&str] = &[
    "claude code",
    "claude",
    "codex",
    "opencode",
    "gemini",
    "gemini cli",
    "github copilot",
    "copilot",
    "cursor",
    "cursor agent",
    "aider",
    "pi",
    "oh my pi",
    "omp",
    "qwen code",
    "qwen",
    "amp",
    "crush",
    "kimi",
    "kimi cli",
    "goose",
    "droid",
    "factory droid",
    "kiro",
    "kiro cli",
    "cline",
    "auggie",
    "kilo",
    "kilo code",
    "codebuddy",
    "codebuddy code",
    "qoder",
    "qoder cli",
    "letta",
    "letta code",
];

/// Whether a shortened title only names the agent.
pub(crate) fn is_agent_name_title(short: &str) -> bool {
    let lower = short.trim().to_lowercase();
    AGENT_PRODUCT_TITLES.contains(&lower.as_str())
}

/// Cuts `title` to `max_chars` characters, at a word boundary when one is in
/// the second half, ending with an ellipsis.
pub(crate) fn fit_title(title: &str, max_chars: usize) -> String {
    let chars: Vec<char> = title.chars().collect();
    if chars.len() <= max_chars {
        return title.to_owned();
    }
    let room = max_chars.saturating_sub(1).max(1);
    let mut cut: String = chars[..room].iter().collect();
    if let Some(space) = cut.rfind(' ')
        && cut[..space].chars().count() * 2 >= room
    {
        cut.truncate(space);
    }
    let trimmed = cut.trim_end_matches(|c: char| c.is_whitespace() || ",.;:·-".contains(c));
    format!("{trimmed}…")
}

/// An agent's own title made fit for a tab: leading spinners and symbols go,
/// spaces collapse, then [`fit_title`]. Empty when nothing is left.
pub(crate) fn shorten_agent_title(raw: &str, max_chars: usize) -> String {
    let start = raw.find(|c: char| c.is_alphanumeric()).unwrap_or(raw.len());
    let text = raw[start..].split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() { String::new() } else { fit_title(&text, max_chars) }
}

/// The tab label of an agent tab, from what the agent reported (`None` when
/// it has no task yet) and the AI title when there is one.
pub(crate) fn agent_tab_label(
    agent_title: Option<&str>,
    ai_title: Option<&str>,
    max_chars: usize,
    new_tab: &str,
) -> String {
    if let Some(title) = ai_title.filter(|t| !t.is_empty()) {
        return fit_title(title, max_chars);
    }
    let short = agent_title.map(|title| shorten_agent_title(title, max_chars)).unwrap_or_default();
    if short.is_empty() || is_agent_name_title(&short) { new_tab.to_owned() } else { short }
}

pub(crate) fn system_prompt(guide: &str, max_chars: usize) -> String {
    let guide: String = guide.trim().chars().take(MAX_GUIDE_CHARS).collect();
    let rules = if guide.is_empty() { DEFAULT_GUIDE.to_owned() } else { guide };
    [
        "You name terminal tabs in which a coding agent (Claude Code, Codex, Gemini, OpenCode \
         and others) works for a user."
            .to_owned(),
        "You get the screen at the moment the user sent their last prompt, the title the agent \
         set itself, and the end of the tab screen now."
            .to_owned(),
        format!(
            "Write a tab title of at most {max_chars} characters that says what the user is \
             working on."
        ),
        "Name the task the user asked for. The user's prompt is the best evidence, then the \
         agent's own title."
            .to_owned(),
        "Tool output, shell commands, logs, errors and warnings on the screen show how the agent \
         works, not the task. Do not name the tab after them unless the user asked about them."
            .to_owned(),
        format!("The user's rules for titles: {rules}"),
        "If the current title still fits the task, answer exactly KEEP.".to_owned(),
        "If the user has not stated a task yet (only a greeting, a slash command or a welcome \
         screen), answer exactly KEEP."
            .to_owned(),
        "Answer with the title alone on one line.".to_owned(),
    ]
    .join("\n")
}

fn tail(text: &str, max: usize) -> &str {
    let count = text.chars().count();
    if count <= max {
        return text;
    }
    let start = text.char_indices().nth(count - max).map_or(text.len(), |(index, _)| index);
    &text[start..]
}

pub(crate) fn user_prompt(
    screen: Option<&str>,
    prompt_screen: Option<&str>,
    current_title: &str,
    agent_title: Option<&str>,
) -> String {
    let current = if current_title.is_empty() { "(none)" } else { current_title };
    let mut lines = vec![format!("Current title: {current}")];
    if let Some(agent) = agent_title.filter(|t| !t.is_empty()) {
        lines.push(format!("Title the agent set itself: {agent}"));
    }
    if let Some(prompt) = prompt_screen.map(str::trim).filter(|p| !p.is_empty()) {
        lines.push("Screen when the user sent their last prompt:".to_owned());
        lines.push(tail(prompt, MAX_PROMPT_CHARS).to_owned());
    }
    if let Some(screen) = screen {
        lines.push("Screen now:".to_owned());
        lines.push(tail(screen, MAX_SCREEN_CHARS).to_owned());
    }
    lines.join("\n")
}

fn is_unsafe_title_char(c: char) -> bool {
    let code = c as u32;
    code < 0x20
        || code == 0x7f
        || matches!(code, 0x200b | 0x200e | 0x200f)
        || (0x202a..=0x202e).contains(&code)
        || (0x2066..=0x2069).contains(&code)
}

/// A model reply as a title, or `None` for KEEP or an empty answer.
pub(crate) fn clean_title(reply: &str, max_chars: usize) -> Option<String> {
    let first = reply.trim().lines().next().unwrap_or("");
    let lower = first.to_lowercase();
    let mut text = first;
    for prefix in ["tab title:", "tab title：", "title:", "title："] {
        if lower.starts_with(prefix) {
            text = first[prefix.len()..].trim_start();
            break;
        }
    }
    let text = text
        .trim_start_matches(['"', '\'', '“', '‘', '`', '「', '《'])
        .trim_end_matches(['"', '\'', '”', '’', '`', '」', '》'])
        .trim_end_matches(['.', '。', '!', '！']);
    let clean: String =
        text.chars().map(|c| if is_unsafe_title_char(c) { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() || clean.trim_end_matches('.').eq_ignore_ascii_case("keep") {
        return None;
    }
    Some(fit_title(&clean, max_chars))
}

/// What the tab knows when a title is asked for.
pub(crate) struct TitleInput {
    /// The screen after the turn; `None` when the prompt was only just sent.
    pub screen: Option<String>,
    pub prompt_screen: Option<String>,
    pub current_title: String,
    pub agent_title: Option<String>,
    pub guide: String,
    pub max_chars: usize,
}

/// Asks the prediction provider for a title. Blocking; background thread.
/// `Ok(None)` means keep the current title.
///
/// # Errors
/// Predictions are not configured or the call failed.
pub(crate) fn ask_title(input: &TitleInput) -> Result<Option<String>, String> {
    let provider = client::configured_provider()?;
    let system = system_prompt(&input.guide, input.max_chars);
    let user = user_prompt(
        input.screen.as_deref(),
        input.prompt_screen.as_deref(),
        &input.current_title,
        input.agent_title.as_deref(),
    );
    let reply = client::complete(
        &provider,
        &client::Ask {
            system: &system,
            user: &user,
            // A title needs about 10, but newer models think first and answer nothing
            // when 40 runs out (Mistral 5, GLM 5.3 and Kimi K3.2, tested 2026-12-26).
            max_tokens: 600,
            temperature: 0.2,
            timeout: std::time::Duration::from_secs(10),
        },
    )?;
    let store = crate::ceteris::next_prompt::usage::store_path();
    if let Err(error) =
        crate::ceteris::next_prompt::usage::record(&store, reply.usage.as_ref(), &reply.model)
    {
        log::warn!("agent_titles: {error}");
    }
    Ok(clean_title(&reply.text, input.max_chars))
}

#[cfg(test)]
#[path = "agent_titles_tests.rs"]
mod tests;
