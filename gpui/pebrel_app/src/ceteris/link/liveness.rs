//! Heartbeat verdicts and reconnect timing (ADR-050), ported from the
//! Electron `link-liveness.ts` with the same thresholds.
//!
//! - Laggy: 3 s after a ping, or 1 s after terminal input, with nothing
//!   received since. Only a hint for the "Link slow" bar; the next inbound
//!   frame clears it. Both timers start at the first send after the last
//!   inbound frame, so steady typing does not push them back.
//! - Dead: 15 s without any inbound frame; the client drops the socket and
//!   reconnects.
//!
//! Times are milliseconds on any monotonic clock the caller picks; nothing
//! here reads a clock, so the rules are testable.

pub(crate) const HEARTBEAT_INTERVAL_MS: u64 = 5_000;
pub(crate) const DEAD_AFTER_MS: u64 = 15_000;
pub(crate) const LAGGY_AFTER_PING_MS: u64 = 3_000;
pub(crate) const LAGGY_AFTER_INPUT_MS: u64 = 1_000;
pub(crate) const RECONNECT_BASE_MS: u64 = 500;
pub(crate) const RECONNECT_MAX_MS: u64 = 30_000;
const RECONNECT_JITTER: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Verdict {
    pub laggy: bool,
    pub dead: bool,
}

#[derive(Debug)]
pub(crate) struct Liveness {
    last_inbound: u64,
    ping_pending_since: Option<u64>,
    input_pending_since: Option<u64>,
}

impl Liveness {
    pub(crate) fn new(now: u64) -> Self {
        Self { last_inbound: now, ping_pending_since: None, input_pending_since: None }
    }

    pub(crate) fn note_inbound(&mut self, now: u64) {
        self.last_inbound = now;
        self.ping_pending_since = None;
        self.input_pending_since = None;
    }

    pub(crate) fn note_ping_sent(&mut self, now: u64) {
        self.ping_pending_since.get_or_insert(now);
    }

    pub(crate) fn note_input_sent(&mut self, now: u64) {
        self.input_pending_since.get_or_insert(now);
    }

    pub(crate) fn verdict(&self, now: u64) -> Verdict {
        let waited = |since: Option<u64>, limit| since.is_some_and(|at| now.saturating_sub(at) >= limit);
        Verdict {
            laggy: waited(self.ping_pending_since, LAGGY_AFTER_PING_MS)
                || waited(self.input_pending_since, LAGGY_AFTER_INPUT_MS),
            dead: now.saturating_sub(self.last_inbound) >= DEAD_AFTER_MS,
        }
    }

    /// The next moment a verdict can change; `now` when one is already due.
    pub(crate) fn next_check_at(&self, now: u64) -> u64 {
        [
            Some(self.last_inbound + DEAD_AFTER_MS),
            self.ping_pending_since.map(|at| at + LAGGY_AFTER_PING_MS),
            self.input_pending_since.map(|at| at + LAGGY_AFTER_INPUT_MS),
        ]
        .into_iter()
        .flatten()
        .filter(|at| *at > now)
        .min()
        .unwrap_or(now)
    }
}

/// Delay before reconnect attempt `attempt` (0 based): 0.5 s doubling, times a
/// factor in [0.8, 1.2] from `random` in [0, 1], capped at 30 s after the
/// jitter so the top retries land between 24 and 30 s.
pub(crate) fn reconnect_delay_ms(attempt: u32, random: f64) -> u64 {
    let exp = RECONNECT_BASE_MS
        .saturating_mul(1u64.checked_shl(attempt.min(32)).unwrap_or(u64::MAX))
        .min(RECONNECT_MAX_MS);
    let factor = 1.0 + (random.clamp(0.0, 1.0) * 2.0 - 1.0) * RECONNECT_JITTER;
    ((exp as f64 * factor).round() as u64).min(RECONNECT_MAX_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_after_a_ping_turns_laggy_at_three_seconds() {
        let mut live = Liveness::new(0);
        live.note_ping_sent(1_000);
        assert!(!live.verdict(3_999).laggy);
        assert!(live.verdict(4_000).laggy);
        live.note_inbound(4_100);
        assert!(!live.verdict(4_100).laggy);
    }

    #[test]
    fn input_waits_only_one_second_and_typing_does_not_reset_it() {
        let mut live = Liveness::new(0);
        live.note_input_sent(100);
        live.note_input_sent(900);
        assert!(live.verdict(1_100).laggy);
    }

    #[test]
    fn fifteen_silent_seconds_are_dead() {
        let live = Liveness::new(0);
        assert!(!live.verdict(14_999).dead);
        assert!(live.verdict(15_000).dead);
    }

    #[test]
    fn the_next_check_is_the_nearest_future_threshold() {
        let mut live = Liveness::new(0);
        assert_eq!(live.next_check_at(0), 15_000);
        live.note_ping_sent(5_000);
        live.note_input_sent(6_000);
        assert_eq!(live.next_check_at(6_000), 7_000);
        assert_eq!(live.next_check_at(7_000), 8_000);
        assert_eq!(live.next_check_at(20_000), 20_000);
    }

    #[test]
    fn reconnect_doubles_with_jitter_and_caps_at_thirty_seconds() {
        assert_eq!(reconnect_delay_ms(0, 0.5), 500);
        assert_eq!(reconnect_delay_ms(1, 0.5), 1_000);
        assert_eq!(reconnect_delay_ms(0, 0.0), 400);
        assert_eq!(reconnect_delay_ms(0, 1.0), 600);
        assert_eq!(reconnect_delay_ms(10, 1.0), 30_000);
        assert_eq!(reconnect_delay_ms(10, 0.0), 24_000);
        assert_eq!(reconnect_delay_ms(u32::MAX, 0.5), 30_000);
    }
}
