//! Shape loader over a new tab until its first output (ADR-054): a new agent
//! tab, a tab reopened at launch or after an agent update. It sits in the
//! middle of the empty terminal, takes no clicks and no layout (layout would
//! resize the PTY), and goes away for good with the first output.
//!
//! Hook: `ceteris_prompting::ceteris_overlay` appends
//! [`TerminalView::ceteris_first_output_loader`]; the sticky flag lives in
//! `ceteris_prompting::State::first_output`.
//!
//! Output counts once any cell holds a character (see
//! [`TerminalView::ceteris_saw_output`]). The scan locks the terminal once per
//! render only until the first output. Do not hook PTY events here: `view.rs`
//! is a hotspot near its line budget.

use gpui::{AnyElement, Context};
use pebrel_terminal::grid::Dimensions as _;
use pebrel_terminal::index::{Column, Line, Point};

use super::TerminalView;
use crate::gpui_shell::ceteris::shape_loader::{ShapeLoader, centered_overlay};
use crate::i18n::Message;

fn blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\0')
}

impl TerminalView {
    /// Whether any cell, on screen or in scrollback, holds a character.
    /// `None` while the pane has no session yet.
    ///
    /// Neither the cursor nor scrollback is a signal on its own: ConPTY's
    /// first paint moves the cursor over blank lines and its clear can push
    /// attributed blanks into history before the program prints anything.
    fn ceteris_saw_output(&self) -> Option<bool> {
        let term = self.session.as_ref()?.term.lock();
        let grid = term.grid();
        let top = Point::new(Line(-(grid.history_size() as i32)), Column(0));
        let first = !blank(grid[top].c);
        let mut rest = grid.iter_from(top);
        Some(first || rest.any(|cell| !blank(cell.c)))
    }

    pub(super) fn ceteris_first_output_loader(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let seen = &self.ceteris_prompting.first_output;
        if seen.get() || self.exited.is_some() || self.ssh_connect.is_some() {
            return None;
        }
        if self.ceteris_saw_output()? {
            seen.set(true);
            return None;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        Some(centered_overlay(
            ShapeLoader::new(("ceteris-first-output", self.pane_id), 48.0)
                .contained()
                .label(language.text(Message::CeterisLookStarting)),
        ))
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::super::startup_tests::{feed, open};

    #[gpui::test]
    fn conpty_start_sequences_are_not_output_but_text_is(cx: &mut gpui::TestAppContext) {
        let (view, window, _receiver) = open(cx);
        view.update(window, |view, _| {
            assert_eq!(view.ceteris_saw_output(), Some(false));
            // What ConPTY sends before the program prints: modes, attributed
            // blanks, a clear, home and a title.
            feed(
                view,
                b"\x1b[?9001h\x1b[?1004h\x1b[?25l\x1b[44m   \r\n\x1b[2J\x1b[m\x1b[H\x1b]0;pwsh\x07\x1b[?25h",
            );
            assert_eq!(view.ceteris_saw_output(), Some(false));
            feed(view, b"PS> ");
            assert_eq!(view.ceteris_saw_output(), Some(true));
        });
    }
}
