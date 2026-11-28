//! Whether a pane still runs a process; used by Ceteris "ask before quitting".

use super::*;

impl TerminalView {
    /// True while the pane has a session whose process has not exited.
    pub(crate) fn is_running(&self) -> bool {
        self.session.is_some() && self.exited.is_none()
    }
}
