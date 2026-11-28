//! Full reload of one agent (`agent-full-reload`, ADR-037): close the tabs
//! started from that agent, update it, reopen each tab in its folder with
//! the agent's resume flags, and send `continue` to tabs that were working.
//! Windows locks a running exe, which is why the tabs must close first.
//!
//! Pure rules here; the orchestration is `gpui_shell/ceteris/agent_reload.rs`.

/// Flags that reopen the folder's latest conversation, per agent id
/// (`crate::ceteris::agent_versions::SPECS`). `None`: the agent has no
/// verified flag and reopens fresh (the user is told before).
pub(crate) fn resume_args(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "claude-code" => &["--continue"],
        "codex" => &["resume", "--last"],
        "opencode" => &["--continue"],
        "gemini-cli" => &["--resume", "latest"],
        "omp" => &["--continue"],
        "kiro" => &["chat", "--resume"],
        _ => return None,
    })
}

/// The shell line that reopens a tab of agent `id` started by `command`.
pub(crate) fn reopen_line(id: &str, command: &str) -> String {
    match resume_args(id) {
        Some(args) => format!("{command} {}", args.join(" ")),
        None => command.to_owned(),
    }
}

/// What a closed tab needs to come back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClosedTab {
    pub folder: Option<std::path::PathBuf>,
    pub name: Option<String>,
    /// The agent was mid turn: it gets `continue` once its prompt is quiet.
    pub was_working: bool,
}

/// The text sent to a reopened tab that was working; blocked tabs get none.
pub(crate) const CONTINUE_TEXT: &str = "continue";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopen_lines_resume_where_a_flag_is_known() {
        assert_eq!(reopen_line("claude-code", "claude"), "claude --continue");
        assert_eq!(reopen_line("codex", "codex"), "codex resume --last");
        assert_eq!(reopen_line("kiro", "kiro-cli"), "kiro-cli chat --resume");
        assert_eq!(reopen_line("aider", "aider"), "aider");
        assert!(resume_args("goose").is_none());
    }
}
