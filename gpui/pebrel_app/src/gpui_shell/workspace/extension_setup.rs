//! Workspace side of the Ceteris extension setup (`gpui_shell/ceteris/extensions.rs`):
//! the window a first-start card opens in, and a new PowerShell tab with the setup line
//! typed at its prompt.
//!
//! Do not press Enter here. The line changes Claude Code's own files; the user reads it
//! and runs it.

use gpui::{AnyWindowHandle, Context, Window};

use super::{NebulaWorkspace, WorkspaceTab};

impl NebulaWorkspace {
    /// The OS window this workspace lives in.
    pub(crate) fn ceteris_window_handle(&self) -> AnyWindowHandle {
        self.window_handle
    }

    /// Opens a PowerShell tab (PowerShell 7 when installed, else Windows PowerShell) and
    /// types `line` at its prompt once the shell is ready, without Enter. PowerShell is
    /// fixed because the line is quoted for it.
    ///
    /// # Errors
    /// No PowerShell could be resolved, or the new pane is missing right after opening.
    pub(crate) fn type_into_new_powershell(
        &mut self,
        line: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        let launch = super::shell_launch::resolve_shell_at("pwsh", None)
            .or_else(|_| super::shell_launch::resolve_shell_at("powershell", None))
            .map_err(|error| format!("Cannot open PowerShell for the setup commands: {error}"))?;
        let pane_id = self.add_terminal_with(launch, None, None, window, cx);
        let view = self.tab_of_pane(pane_id).and_then(|tab| match self.tabs.get(tab) {
            Some(WorkspaceTab::Terminal { panes, .. }) => {
                panes.iter().find(|pane| pane.id == pane_id).map(|pane| pane.view.clone())
            },
            _ => None,
        });
        let Some(view) = view else {
            return Err(format!(
                "The new terminal pane {pane_id} closed before the line was typed"
            ));
        };
        view.update(cx, |view, cx| view.type_command(line, cx));
        Ok(pane_id)
    }
}
