//! Ceteris behaviour preferences wired into Pebrel code paths: right click in
//! terminals, bracketed paste, confirm on quit and the shell of new terminals.
//! The settings themselves live in `pebrel_settings::ceteris::behavior`.
//!
//! Do not put UI here; the rows are in `settings.rs`.

use std::sync::Mutex;

use gpui::App;
use pebrel_settings::ceteris::behavior::{LAST_USED_SHELL_KEY, NewTerminalShell, RightClickAction};

/// Shell id of the last terminal the user opened from the launcher, kept in
/// memory so new tabs see it without rereading the settings file.
static LAST_USED_SHELL: Mutex<Option<String>> = Mutex::new(None);

pub(crate) fn right_click(cx: &App) -> RightClickAction {
    crate::gpui_shell::config::ceteris(cx).behavior.right_click
}

pub(crate) fn bracketed_paste(cx: &App) -> bool {
    crate::gpui_shell::config::ceteris(cx).behavior.bracketed_paste
}

pub(crate) fn confirm_on_quit(cx: &App) -> bool {
    crate::gpui_shell::config::ceteris(cx).behavior.confirm_on_quit
}

/// Record the shell the user just launched. Persisted only while the
/// "last used shell" policy is on, so the default policy never writes the
/// settings file on every new tab.
///
/// # Errors
/// When the settings file cannot be written; the caller logs and continues.
pub(crate) fn remember_shell(shell_id: &str, cx: &App) -> std::io::Result<()> {
    let shell_id = shell_id.trim();
    if shell_id.is_empty() {
        return Ok(());
    }
    *LAST_USED_SHELL.lock().unwrap_or_else(|poison| poison.into_inner()) =
        Some(shell_id.to_owned());
    if crate::gpui_shell::config::ceteris(cx).behavior.new_terminal_shell
        != NewTerminalShell::LastUsed
    {
        return Ok(());
    }
    pebrel_settings::persist_keys(&[(LAST_USED_SHELL_KEY, shell_id.to_owned())])
}

/// Shell id for a new terminal: the last used one under the "last used"
/// policy, else the configured default (`None` = system default shell).
pub(crate) fn new_terminal_shell_id(cx: &App) -> Option<String> {
    let settings = cx.try_global::<crate::gpui_shell::config::Settings>()?;
    let configured = settings.shell_id.clone();
    if settings.ceteris.behavior.new_terminal_shell != NewTerminalShell::LastUsed {
        return configured;
    }
    let remembered = LAST_USED_SHELL.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    remembered.or_else(|| settings.ceteris.behavior.last_used_shell.clone()).or(configured)
}
