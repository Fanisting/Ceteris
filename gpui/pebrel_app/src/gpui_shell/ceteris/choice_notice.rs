//! Ceteris decision notice (ADR-035) on top of Pebrel's confirmation toast.
//!
//! Pebrel already raises an in-app card when an agent stops for approval or
//! a question, mirrors the choices as buttons and answers in the tab only
//! after re-reading the screen (it sends nothing when the prompt changed).
//! Ceteris adds:
//! - its wording, "<tab> is waiting for your decision";
//! - an explicit "Go to tab" button;
//! - the card leaves when the agent no longer waits or its tab is viewed,
//!   so a stale decision never stays on screen.
//!
//! The card's id lives in `toast.rs` (`AiToast`); this module only remembers
//! which requests of which pane have a card, in every window.
//!
//! Do not answer prompts here; `TerminalView::answer_choice` owns that.

use std::sync::Mutex;

use gpui::App;

/// Pane id and request id of every decision card on screen.
static SHOWN: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// `toast::confirmation_for_pane` records each card it pushes.
pub(crate) fn shown(pane_id: u64, request_id: u64) {
    let mut shown = SHOWN.lock().expect("choice notice registry lock poisoned");
    if !shown.contains(&(pane_id, request_id)) {
        shown.push((pane_id, request_id));
    }
}

/// Removes every decision card of `pane_id` from every window. Called when
/// the pane stops waiting, when its tab is shown and when it closes.
pub(crate) fn dismiss_pane(pane_id: u64, cx: &mut App) {
    let requests = take_pane(pane_id);
    if requests.is_empty() {
        return;
    }
    log::debug!("ceteris choice notice: pane={pane_id} dismissed {} card(s)", requests.len());
    for handle in cx.windows() {
        let _ = handle.update(cx, |_, window, cx| {
            for request in &requests {
                crate::gpui_shell::toast::remove_pane_confirmation(window, cx, pane_id, *request);
            }
        });
    }
}

/// Forgets and returns the cards of one pane.
fn take_pane(pane_id: u64) -> Vec<u64> {
    let mut shown = SHOWN.lock().expect("choice notice registry lock poisoned");
    let requests = shown.iter().filter(|(pane, _)| *pane == pane_id).map(|(_, id)| *id).collect();
    shown.retain(|(pane, _)| *pane != pane_id);
    requests
}

#[cfg(test)]
mod tests {
    #[test]
    fn registry_records_once_and_takes_one_pane_at_a_time() {
        super::shown(91_001, 1);
        super::shown(91_001, 1);
        super::shown(91_001, 2);
        super::shown(91_002, 3);
        assert_eq!(super::take_pane(91_001), vec![1, 2]);
        assert_eq!(super::take_pane(91_001), Vec::<u64>::new());
        assert_eq!(super::take_pane(91_002), vec![3]);
    }
}
