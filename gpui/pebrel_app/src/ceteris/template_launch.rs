//! How a launch template starts and what happens when its command exits
//! (Electron `Template.shellFirst` and `postExitAction`).
//!
//! | Launch mode | After exit    | Tab runs                         | When the command exits |
//! |-------------|---------------|----------------------------------|------------------------|
//! | shell first | keep_shell    | the shell, command typed         | the shell stays        |
//! | shell first | close_session | the shell, `command; exit` typed | the tab closes         |
//! | shell first | hold          | the shell, `command; exit` typed | the tab stays, ended   |
//! | direct      | close_session | the command itself               | the tab closes         |
//! | direct      | hold, keep    | the command itself               | the tab stays, ended   |
//!
//! "Keep shell" has no shell to keep when the command runs directly, so it
//! holds the ended tab like "hold" (the Electron label says it only applies
//! with Shell first). A held tab keeps its last screen and the exit message
//! until the user closes it.
//!
//! Do not spawn here; the workspace opens the tab with the plan.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use super::templates::Template;

pub(crate) const KEEP_SHELL: &str = "keep_shell";
pub(crate) const CLOSE_SESSION: &str = "close_session";
pub(crate) const HOLD: &str = "hold";

/// What the workspace does for one template launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LaunchPlan {
    /// Run the command as the tab's process instead of typing it in a shell.
    pub direct: bool,
    /// The line typed into the shell (shell first only).
    pub typed: Option<String>,
    /// Keep the tab open after its process ends.
    pub hold: bool,
}

/// The plan for `template`. A template without a command is a plain shell.
pub(crate) fn plan(template: &Template) -> LaunchPlan {
    let Some(line) = template.command_line() else {
        return LaunchPlan { direct: false, typed: None, hold: false };
    };
    let action = template.post_exit_action.as_str();
    if template.shell_first {
        let typed = if action == KEEP_SHELL { line } else { format!("{line}; exit") };
        return LaunchPlan { direct: false, typed: Some(typed), hold: action == HOLD };
    }
    LaunchPlan { direct: true, typed: None, hold: action != CLOSE_SESSION }
}

/// Why a command cannot run directly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DirectError {
    NotFound(String),
    /// A PowerShell script runs only inside PowerShell.
    Script(PathBuf),
}

impl std::fmt::Display for DirectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(command) => write!(
                f,
                "{command:?} was not found on PATH; use Shell first or write its full path"
            ),
            Self::Script(path) => {
                write!(f, "{} is a PowerShell script; use Shell first to run it", path.display())
            },
        }
    }
}

/// The file `command` runs from `dirs` (a full path is checked as is), with
/// the Windows executable extensions, the way a shell would find it. Blocking
/// file system probes; a launch click is a fine place for a few of them.
///
/// # Errors
/// Not found, or found only as a `.ps1` script.
pub(crate) fn resolve_direct(command: &str, dirs: &[PathBuf]) -> Result<PathBuf, DirectError> {
    let command = command.trim();
    // Like CreateProcess and PowerShell: a name with an extension is taken as
    // is; a bare name never matches an extensionless file (npm puts a bash
    // shim named `codex` beside `codex.cmd`).
    let extensions: &[&str] = if Path::new(command).extension().is_some() {
        &[""]
    } else {
        &[".exe", ".com", ".cmd", ".bat", ".ps1"]
    };
    let candidates: Vec<PathBuf> = if Path::new(command).is_absolute() {
        extensions.iter().map(|ext| PathBuf::from(format!("{command}{ext}"))).collect()
    } else {
        dirs.iter()
            .flat_map(|dir| extensions.iter().map(move |ext| dir.join(format!("{command}{ext}"))))
            .collect()
    };
    let found = candidates.into_iter().find(|path| path.is_file());
    match found {
        Some(path) if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ps1")) => {
            Err(DirectError::Script(path))
        },
        Some(path) => Ok(path),
        None => Err(DirectError::NotFound(command.to_owned())),
    }
}

/// Panes whose tab stays open after the process ends.
static HELD: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(Default::default);

pub(crate) fn hold_on_exit(pane_id: u64) {
    HELD.lock().expect("held panes lock").insert(pane_id);
}

/// Whether `pane_id` was held; the pane is forgotten, since a process ends
/// once.
pub(crate) fn take_hold(pane_id: u64) -> bool {
    HELD.lock().expect("held panes lock").remove(&pane_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ceteris::templates::builtins;

    fn codex(shell_first: bool, action: &str) -> Template {
        let mut template = builtins().into_iter().find(|t| t.id == "codex").unwrap();
        template.shell_first = shell_first;
        template.post_exit_action = action.into();
        template
    }

    #[test]
    fn shell_first_types_the_command_and_exits_unless_the_shell_stays() {
        let keep = plan(&codex(true, KEEP_SHELL));
        assert_eq!(keep, LaunchPlan { direct: false, typed: Some("codex".into()), hold: false });
        let close = plan(&codex(true, CLOSE_SESSION));
        assert_eq!(close.typed.as_deref(), Some("codex; exit"));
        assert!(!close.hold);
        let hold = plan(&codex(true, HOLD));
        assert_eq!(hold.typed.as_deref(), Some("codex; exit"));
        assert!(hold.hold);
    }

    #[test]
    fn direct_runs_the_command_and_holds_unless_it_closes() {
        assert_eq!(
            plan(&codex(false, CLOSE_SESSION)),
            LaunchPlan { direct: true, typed: None, hold: false }
        );
        assert!(plan(&codex(false, HOLD)).hold);
        assert!(plan(&codex(false, KEEP_SHELL)).hold, "no shell to keep: the tab is held");
        let shell = builtins().into_iter().next().unwrap();
        assert_eq!(plan(&shell), LaunchPlan { direct: false, typed: None, hold: false });
    }

    #[test]
    fn direct_commands_resolve_with_windows_extensions_and_refuse_scripts() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("tool"), "#!/bin/sh").unwrap();
        std::fs::write(dir.path().join("tool.cmd"), "").unwrap();
        std::fs::write(dir.path().join("only.ps1"), "").unwrap();
        let dirs = vec![dir.path().to_path_buf()];
        assert_eq!(resolve_direct("tool", &dirs).unwrap(), dir.path().join("tool.cmd"));
        assert!(matches!(resolve_direct("only", &dirs), Err(DirectError::Script(_))));
        assert_eq!(resolve_direct("gone", &dirs), Err(DirectError::NotFound("gone".into())));
        assert_eq!(resolve_direct("tool.cmd", &dirs).unwrap(), dir.path().join("tool.cmd"));
    }

    #[test]
    fn a_held_pane_is_taken_once() {
        hold_on_exit(9_000_001);
        assert!(take_hold(9_000_001));
        assert!(!take_hold(9_000_001));
    }
}
