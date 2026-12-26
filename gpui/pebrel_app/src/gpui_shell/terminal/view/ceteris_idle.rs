//! Activity clock read by the Ceteris idle shelf (ADR-036), plus the
//! session facts the Ceteris tab menu copies (initial folder, shell PID).
//!
//! The cursor blink clock already restarts on PTY output, keys and focus,
//! which is exactly "no output or keys" for the shelf, so it is shared
//! instead of keeping a second timestamp in the output path.
//!
//! Do not reset the clock from here.

use super::TerminalView;

impl TerminalView {
    /// Time since the last output, key or focus in this pane.
    pub(crate) fn ceteris_idle_for(&self) -> std::time::Duration {
        self.cursor_blink_last_activity.elapsed()
    }

    /// Folder the session started in, before any `cd`.
    pub(crate) fn ceteris_initial_cwd(&self) -> &str {
        &self.ceteris_initial_cwd
    }

    /// PID of the shell or agent the PTY started; `None` before it runs.
    pub(crate) fn ceteris_shell_pid(&self) -> Option<u32> {
        self.session.as_ref().map(|session| session.shell_pid).filter(|&pid| pid != 0)
    }

    /// The session ended (shown with a solid underline cursor).
    pub(crate) fn ceteris_exited(&self) -> bool {
        self.exited.is_some()
    }

    /// Right-click "Clear": drop the scrollback and the lines above the
    /// cursor, keeping the prompt line (xterm.js `clear()` in Electron).
    /// Nothing is sent to the PTY.
    pub(crate) fn ceteris_clear(&mut self, cx: &mut gpui::Context<Self>) {
        use pebrel_terminal::vte::ansi::{ClearMode, Handler as _};
        let Some(session) = self.session.as_ref() else { return };
        let mut term = session.term.lock();
        term.clear_screen(ClearMode::Above);
        term.clear_screen(ClearMode::Saved);
        drop(term);
        cx.notify();
    }
}
