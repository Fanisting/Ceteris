//! Read accessors the Ceteris file viewer (`gpui_shell/ceteris/viewer.rs`)
//! needs from the editor. Keep behaviour out of this file; it only exposes
//! state the editor already owns.

use super::TextFileView;

impl TextFileView {
    /// Whether the loaded text is only the first part of a file too large to
    /// edit. Copying it would copy a fragment, so the viewer refuses.
    pub(in crate::gpui_shell) fn is_truncated(&self) -> bool {
        self.document.as_ref().is_some_and(|document| document.truncated)
    }

    /// Whether the text is still loading (nothing to copy yet).
    pub(in crate::gpui_shell) fn is_loading(&self) -> bool {
        self.loading
    }
}

impl TextFileView {
    /// The editor buffer, for lint diagnostics and jumping to a problem.
    pub(in crate::gpui_shell) fn editor_input(&self) -> &gpui::Entity<super::InputState> {
        &self.input
    }
}

impl TextFileView {
    /// Start without the outline panel: beside a terminal the viewer has half
    /// a pane, and the outline button still opens it on request.
    pub(in crate::gpui_shell) fn without_outline(mut self) -> Self {
        self.show_details = false;
        self
    }
}
