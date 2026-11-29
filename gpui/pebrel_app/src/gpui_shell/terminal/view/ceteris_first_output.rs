//! Shape loader over a new tab until its first output (ADR-054): a new agent
//! tab, a tab reopened at launch or after an agent update. It sits in the
//! middle of the empty terminal, takes no clicks and no layout (layout would
//! resize the PTY), and goes away for good with the first output.
//!
//! Hook: `ceteris_prompting::ceteris_overlay` appends
//! [`TerminalView::ceteris_first_output_loader`]; the sticky flag lives in
//! `ceteris_prompting::State::first_output`.
//!
//! Output counts once a visible cell holds a character or scrollback exists.
//! The cursor is no signal: ConPTY's first paint moves it over blank lines
//! before the program prints anything. The scan locks the terminal once per
//! render only until the first output. Do not hook PTY events here: `view.rs`
//! is a hotspot near its line budget.

use gpui::{AnyElement, Context};
use pebrel_terminal::grid::Dimensions as _;

use super::TerminalView;
use crate::gpui_shell::ceteris::shape_loader::{ShapeLoader, centered_overlay};
use crate::i18n::Message;

impl TerminalView {
    pub(super) fn ceteris_first_output_loader(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let seen = &self.ceteris_prompting.first_output;
        if seen.get() || self.exited.is_some() || self.ssh_connect.is_some() {
            return None;
        }
        let session = self.session.as_ref()?;
        let output = {
            let term = session.term.lock();
            let grid = term.grid();
            grid.history_size() > 0
                || grid.display_iter().any(|cell| !matches!(cell.c, ' ' | '\t' | '\0'))
        };
        if output {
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
