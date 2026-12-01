//! Activity clock read by the Ceteris idle shelf (ADR-036).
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
}
