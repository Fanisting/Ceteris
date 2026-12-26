//! Model and effort launch rules (`model-effort`, ADR-038) and the agent
//! ready checks shared by everything that types into a new or relaunched
//! agent (`agent-wait-helpers`): the tour, model switching, open_tab with a
//! prompt, and the full reload `continue`.
//!
//! Pure screen and argument rules ported from Electron `S:agent-model.ts`.
//! Never type `/model` into an agent: switching relaunches the agent with
//! flags instead.

use std::sync::LazyLock;

use regex::Regex;

/// Agents whose model and effort Ceteris sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModelAgent {
    Claude,
    Codex,
}

impl ModelAgent {
    /// From a launch template id or a running program name.
    pub(crate) fn parse(id: &str) -> Option<Self> {
        match id {
            "claude-code" | "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

/// Claude Code aliases for the latest model of each family.
pub(crate) const CLAUDE_MODELS: &[&str] = &["fable", "opus", "sonnet", "haiku"];
pub(crate) const CLAUDE_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];
/// Codex levels when its model cache cannot be read.
pub(crate) const CODEX_FALLBACK_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh"];
/// Rows read from the bottom when looking for the input line.
pub(crate) const INPUT_LINE_ROWS: usize = 20;

/// Letters, digits and `. _ - [ ]` only, 1..=64: safe to type into any shell.
pub(crate) fn is_safe_value(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value.chars().all(|c| c.is_ascii_alphanumeric() || "._-[]".contains(c))
}

/// Launch flags for a model and effort; unsafe values are left out.
pub(crate) fn launch_args(agent: ModelAgent, model: &str, effort: &str) -> Vec<String> {
    let model = is_safe_value(model).then_some(model);
    let effort = is_safe_value(effort).then_some(effort);
    let mut args = Vec::new();
    match agent {
        ModelAgent::Claude => {
            if let Some(model) = model {
                args.extend(["--model".to_owned(), model.to_owned()]);
            }
            if let Some(effort) = effort {
                args.extend(["--effort".to_owned(), effort.to_owned()]);
            }
        },
        ModelAgent::Codex => {
            if let Some(model) = model {
                args.extend(["-m".to_owned(), model.to_owned()]);
            }
            // No quotes: Codex reads a non TOML value as a plain string, and
            // the same text survives pwsh, cmd and bash unchanged.
            if let Some(effort) = effort {
                args.extend(["-c".to_owned(), format!("model_reasoning_effort={effort}")]);
            }
        },
    }
    args
}

/// Arguments that reopen the conversation `resume_id` (or start `new_id`
/// for Claude Code) with the new choice.
///
/// # Errors
/// The resume id is not a plain id; the tab is left as it is.
pub(crate) fn relaunch_args(
    agent: ModelAgent,
    model: &str,
    effort: &str,
    resume_id: Option<&str>,
    new_id: &str,
) -> Result<Vec<String>, String> {
    if let Some(id) = resume_id
        && !is_safe_value(id)
    {
        return Err(format!(
            "relaunch: session id {id:?} is not a plain id; the tab is left as it is"
        ));
    }
    let flags = launch_args(agent, model, effort);
    let mut args: Vec<String> = match (agent, resume_id) {
        (ModelAgent::Claude, Some(id)) => vec!["--resume".into(), id.into()],
        (ModelAgent::Claude, None) => vec!["--session-id".into(), new_id.into()],
        (ModelAgent::Codex, Some(id)) => vec!["resume".into(), id.into()],
        (ModelAgent::Codex, None) => Vec::new(),
    };
    args.extend(flags);
    Ok(args)
}

/// The words typed into the shell to start the agent.
///
/// # Errors
/// A word is not plain, so it cannot be typed into every shell the same way.
pub(crate) fn shell_command_line(command: &str, args: &[String]) -> Result<String, String> {
    let mut words = vec![command];
    words.extend(args.iter().map(String::as_str));
    if let Some(word) = words.iter().find(|w| {
        w.is_empty() || !w.chars().all(|c| c.is_ascii_alphanumeric() || "._=-".contains(c))
    }) {
        return Err(format!(
            "{word:?} is not a plain word, so it cannot be typed into every shell the same way; \
             use a template with plain words or restart the tab by hand"
        ));
    }
    Ok(words.join(" "))
}

/// Claude Code draws `❯` and a no-break space, Codex `›` and a space.
pub(crate) fn is_input_row(row: &str) -> bool {
    let mut chars = row.chars();
    matches!(chars.next(), Some('❯' | '›')) && matches!(chars.next(), Some(' ' | '\u{a0}'))
}

/// Whether the agent's input line shows exactly `text` (used before Enter:
/// Enter only when the screen shows exactly `/exit`).
pub(crate) fn input_line_reads(screen: &str, text: &str) -> bool {
    let rows: Vec<&str> = screen.lines().collect();
    rows[rows.len().saturating_sub(INPUT_LINE_ROWS)..]
        .iter()
        .any(|row| is_input_row(row) && row.chars().skip(2).collect::<String>().trim_end() == text)
}

/// Whether an agent input box is drawn below the last row containing the
/// start of `typed_line` (the command that started the agent), i.e. the new
/// agent is ready for typing.
pub(crate) fn agent_input_after(screen: &str, typed_line: &str) -> bool {
    let rows: Vec<&str> = screen.lines().collect();
    let head: String = typed_line.chars().take(24).collect();
    let from = if head.is_empty() {
        0
    } else {
        rows.iter().rposition(|row| row.contains(&head)).map_or(0, |index| index + 1)
    };
    rows[from..].iter().any(|row| is_input_row(row))
}

/// The conversation id the agent printed on `/exit`, for resuming.
pub(crate) fn exit_resume_id(agent: ModelAgent, screen: &str) -> Option<String> {
    static CLAUDE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)--resume\s+([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})")
            .expect("claude resume pattern compiles")
    });
    static CODEX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)codex\s+resume\s+([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})",
        )
        .expect("codex resume pattern compiles")
    });
    let pattern = match agent {
        ModelAgent::Claude => &*CLAUDE,
        ModelAgent::Codex => &*CODEX,
    };
    pattern.captures_iter(screen).last().map(|c| c[1].to_lowercase())
}

#[cfg(test)]
#[path = "agent_model_tests.rs"]
mod tests;
