//! Automatic `/compact` on one terminal pane (`auto-compact`). The rules and
//! the typing sequence are `crate::ceteris::auto_compact`; the context reading
//! is the transcript read of `ceteris_model.rs`, which calls
//! [`TerminalView::ceteris_auto_compact_reading`] with each result.
//!
//! Do not read files or add status rules here.

use std::time::Instant;

use gpui::{AppContext as _, Context};

use crate::ceteris::auto_compact::{self, Outcome};

use super::TerminalView;
use super::ceteris_model::LivePane;

fn threshold(cx: &gpui::App) -> Option<u32> {
    crate::gpui_shell::config::ceteris(cx)?.auto_compact.threshold
}

impl TerminalView {
    /// Once a second, before the transcript tick. Returns the instant after
    /// which a reading is needed now, so the decision does not wait for the
    /// regular 15 second read.
    pub(super) fn ceteris_auto_compact_tick(&mut self, cx: &gpui::App) -> Option<Instant> {
        let now = Instant::now();
        let status = self.ceteris_agent_status();
        self.ceteris_prompting.compact.observe(status, now);
        threshold(cx)?;
        self.ceteris_prompting.compact.due(now)
    }

    /// A context reading started at `read_at`: sends `/compact` when the rules
    /// say so and nothing else is typing into the pane.
    pub(super) fn ceteris_auto_compact_reading(
        &mut self,
        tokens: u64,
        read_at: Instant,
        cx: &mut Context<Self>,
    ) {
        let Some(threshold) = threshold(cx) else { return };
        let state = &mut self.ceteris_prompting;
        if state.model.switching.is_some() || state.choice_busy {
            return;
        }
        if !state.compact.reading(tokens, threshold, read_at, Instant::now()) {
            return;
        }
        let pane = self.pane_id;
        // Kept in the model switch's slot: a switch started now drops this
        // task, so the two never type into the pane together.
        self.ceteris_prompting.model.task = Some(cx.spawn(async move |this, cx| {
            let outcome = auto_compact::send(&mut LivePane { view: this.clone(), cx }).await;
            log::info!(
                "auto_compact: pane={pane} context={tokens} threshold={threshold}: {outcome:?}"
            );
            if outcome == Outcome::Sent {
                let _ = this.update(cx, |view, _| view.ceteris_prompting.compact.mark_sent());
            }
        }));
    }
}
