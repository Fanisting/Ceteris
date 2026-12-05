//! Local echo for Link shell panes (`link-local-ui`, Electron
//! `local-echo-model.ts`): typed characters show at the cursor before the
//! host echoes them, so typing does not wait a round trip per key.
//!
//! The prediction never enters the terminal grid; the view draws it over the
//! cursor. A wrong guess therefore cannot corrupt the screen, it just goes.
//!
//! Trust rules, which keep secrets off the screen:
//! - After Enter or any control key nothing is predicted; the next key is a
//!   probe.
//! - A probe earns trust only when that same character comes back in the
//!   output. Output alone proves nothing: a masked prompt answers each key
//!   with `*`, so password prompts never earn trust and nothing is drawn.
//! - A predicted character whose echo does not come in time withdraws trust.
//!
//! This build has no per key acknowledgement from the host, so a key counts
//! as accepted when it is sent and its echo may take [`ECHO_WAIT_MS`] plus
//! the last heartbeat round trip.
//!
//! Pure; time is passed in. The registry at the bottom connects the view
//! (input, drawing) and the connection's reader thread (output).

use std::collections::HashMap;
use std::sync::Mutex;

/// How long an echo may take beyond the round trip.
pub(crate) const ECHO_WAIT_MS: u64 = 400;
const MAX_PREDICTED_INPUT: usize = 8;
/// Enough to hold a redraw of the input line that contains the echoed key.
const MAX_PROBE_OUTPUT: usize = 8 * 1024;

struct Entry {
    text: String,
    sent_at: u64,
}

#[derive(Default)]
pub(crate) struct LocalEcho {
    entries: Vec<Entry>,
    probe: Option<Entry>,
    /// Output seen since the probe was sent.
    probe_output: String,
    trusted: bool,
}

/// Printable input short enough to be typing, not a paste.
pub(crate) fn predictable(data: &str) -> bool {
    !data.is_empty()
        && data.chars().count() <= MAX_PREDICTED_INPUT
        && !data.chars().any(char::is_control)
}

impl LocalEcho {
    /// What to draw at the cursor now.
    pub(crate) fn text(&self) -> String {
        self.entries.iter().map(|entry| entry.text.as_str()).collect()
    }

    /// True while keys wait for their echo, so the caller keeps a timer.
    pub(crate) fn busy(&self) -> bool {
        !self.entries.is_empty() || self.probe.is_some()
    }

    /// A key the user typed, on its way to the host.
    pub(crate) fn note_input(&mut self, data: &str, now: u64) {
        if data == "\x7f" || data == "\x08" {
            self.entries.pop();
            return;
        }
        if !predictable(data) {
            self.reset();
            return;
        }
        let entry = Entry { text: data.to_owned(), sent_at: now };
        if self.trusted {
            self.entries.push(entry);
        } else if self.probe.is_none() {
            self.probe = Some(entry);
            self.probe_output.clear();
        }
    }

    /// Host output reached the terminal. Whatever was predicted before it is
    /// now on the screen for real (or was wrong), so the overlay clears.
    pub(crate) fn note_output(&mut self, text: &str) {
        self.entries.clear();
        if let Some(probe) = &self.probe {
            self.probe_output.push_str(text);
            if self.probe_output.len() > MAX_PROBE_OUTPUT {
                let cut = self.probe_output.len() - MAX_PROBE_OUTPUT;
                let cut = (cut..=self.probe_output.len())
                    .find(|i| self.probe_output.is_char_boundary(*i))
                    .unwrap_or(0);
                self.probe_output.drain(..cut);
            }
            if self.probe_output.contains(&probe.text) {
                self.trusted = true;
                self.probe = None;
            }
        }
    }

    /// Drops keys whose echo did not come within `ECHO_WAIT_MS + round_trip_ms`
    /// and withdraws trust. Returns true when the overlay changed.
    pub(crate) fn tick(&mut self, now: u64, round_trip_ms: u64) -> bool {
        let limit = ECHO_WAIT_MS + round_trip_ms;
        let silent = |entry: &Entry| now.saturating_sub(entry.sent_at) >= limit;
        let before = self.entries.len();
        if self.entries.iter().any(silent) {
            self.entries.clear();
            self.trusted = false;
        }
        if self.probe.as_ref().is_some_and(silent) {
            self.probe = None;
        }
        self.entries.len() != before
    }

    pub(crate) fn reset(&mut self) {
        self.entries.clear();
        self.probe = None;
        self.trusted = false;
    }
}

/// Milliseconds on one process wide clock, for the `now` arguments.
pub(crate) fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// Models by local pane id: the view writes input, the reader thread output.
static ECHOES: Mutex<Option<HashMap<u64, LocalEcho>>> = Mutex::new(None);

/// Runs `f` on the model of local pane `pane`, creating it.
pub(crate) fn with<R>(pane: u64, f: impl FnOnce(&mut LocalEcho) -> R) -> R {
    let mut echoes = ECHOES.lock().unwrap_or_else(|p| p.into_inner());
    f(echoes.get_or_insert_with(HashMap::new).entry(pane).or_default())
}

/// Output for local pane `pane`; a no-op for panes nobody typed into.
pub(crate) fn note_output(pane: u64, bytes: &[u8]) {
    let mut echoes = ECHOES.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(echo) = echoes.as_mut().and_then(|map| map.get_mut(&pane)) {
        echo.note_output(&String::from_utf8_lossy(bytes));
    }
}

pub(crate) fn forget(pane: u64) {
    if let Some(map) = ECHOES.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
        map.remove(&pane);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trusted() -> LocalEcho {
        let mut echo = LocalEcho::default();
        echo.note_input("l", 0);
        echo.note_output("l");
        echo
    }

    #[test]
    fn the_first_key_is_a_probe_and_is_not_drawn() {
        let mut echo = LocalEcho::default();
        echo.note_input("l", 0);
        assert_eq!(echo.text(), "");
        echo.note_input("s", 1);
        assert_eq!(echo.text(), "", "nothing is predicted before the probe echoes");
    }

    #[test]
    fn an_echoed_probe_earns_trust_and_later_keys_show_until_output() {
        let mut echo = trusted();
        echo.note_input("s", 10);
        echo.note_input(" ", 11);
        assert_eq!(echo.text(), "s ");
        echo.note_output("s ");
        assert_eq!(echo.text(), "");
    }

    #[test]
    fn a_masked_prompt_never_earns_trust() {
        let mut echo = LocalEcho::default();
        echo.note_input("p", 0);
        echo.note_output("*");
        echo.note_input("w", 1);
        assert_eq!(echo.text(), "");
        assert!(!echo.trusted);
    }

    #[test]
    fn enter_and_control_keys_reset_trust() {
        let mut echo = trusted();
        echo.note_input("\r", 5);
        echo.note_input("x", 6);
        assert_eq!(echo.text(), "", "after Enter the next key probes again");
        let mut echo = trusted();
        echo.note_input("\x1b[A", 5);
        assert!(!echo.trusted);
    }

    #[test]
    fn backspace_takes_back_the_last_prediction() {
        let mut echo = trusted();
        echo.note_input("a", 1);
        echo.note_input("b", 2);
        echo.note_input("\x7f", 3);
        assert_eq!(echo.text(), "a");
    }

    #[test]
    fn a_missing_echo_expires_after_the_wait_plus_round_trip_and_withdraws_trust() {
        let mut echo = trusted();
        echo.note_input("a", 100);
        assert!(!echo.tick(100 + ECHO_WAIT_MS + 199, 200));
        assert!(echo.tick(100 + ECHO_WAIT_MS + 200, 200));
        assert_eq!(echo.text(), "");
        echo.note_input("b", 1_000);
        assert_eq!(echo.text(), "", "trust was withdrawn");
    }

    #[test]
    fn pastes_and_long_input_are_not_predicted() {
        assert!(predictable("abc"));
        assert!(!predictable(""));
        assert!(!predictable("a much longer paste"));
        assert!(!predictable("a\tb"));
        assert!(predictable("中文"));
    }
}
