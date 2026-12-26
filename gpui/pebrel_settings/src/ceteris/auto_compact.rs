//! Setting of `auto-compact`: the context size, in tokens, at which Ceteris
//! sends `/compact` to a Claude Code or Codex tab that finished its turn.
//! 0 means never, which is the default.
//!
//! Tokens and not percent: Claude Code's transcript has no window size.

use crate::{RawSettings, UiValueKind};

/// Below this a compacted conversation could still be over the threshold and
/// would be compacted after every turn.
pub const MIN_TOKENS: u32 = 100_000;
pub const MAX_TOKENS: u32 = 950_000;
pub const STEP_TOKENS: u32 = 50_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoCompactSettings {
    /// `None` is off.
    pub threshold: Option<u32>,
}

impl AutoCompactSettings {
    pub const TOKENS_KEY: &'static str = "ceteris_auto_compact_tokens";
    #[cfg(test)]
    pub(crate) const KEYS: &'static [&'static str] = &[Self::TOKENS_KEY];

    /// A value outside the range is refused (off), so a typo in the file never
    /// compacts a conversation early.
    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self {
            threshold: raw
                .value(Self::TOKENS_KEY)
                .and_then(|value| value.trim().parse::<u32>().ok())
                .filter(|tokens| (MIN_TOKENS..=MAX_TOKENS).contains(tokens)),
        }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        (key == Self::TOKENS_KEY).then_some(UiValueKind::Number)
    }

    /// The next value of the settings row's plus and minus buttons; minus at
    /// the smallest threshold turns the feature off.
    pub fn stepped(self, up: bool) -> Self {
        let threshold = match (self.threshold, up) {
            (None, true) => Some(MIN_TOKENS),
            (None, false) => None,
            (Some(now), true) => Some((now + STEP_TOKENS).min(MAX_TOKENS)),
            (Some(now), false) => now.checked_sub(STEP_TOKENS).filter(|next| *next >= MIN_TOKENS),
        };
        Self { threshold }
    }

    pub fn settings_value(self) -> String {
        self.threshold.unwrap_or(0).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(value: &str) -> Option<u32> {
        let raw = RawSettings::from_text(&format!("ceteris_auto_compact_tokens={value}\n"));
        AutoCompactSettings::from_raw(&raw).threshold
    }

    #[test]
    fn only_values_in_range_turn_it_on() {
        assert_eq!(AutoCompactSettings::from_raw(&RawSettings::from_text("")).threshold, None);
        assert_eq!(parse("300000"), Some(300_000));
        for value in ["0", "300", "99999", "950001", "-1", "abc"] {
            assert_eq!(parse(value), None, "{value}");
        }
    }

    #[test]
    fn steps_go_from_off_to_the_maximum_and_back() {
        let at = |threshold| AutoCompactSettings { threshold };
        assert_eq!(at(None).stepped(true), at(Some(MIN_TOKENS)));
        assert_eq!(at(None).stepped(false), at(None));
        assert_eq!(at(Some(MIN_TOKENS)).stepped(false), at(None));
        assert_eq!(at(Some(200_000)).stepped(true), at(Some(250_000)));
        assert_eq!(at(Some(MAX_TOKENS)).stepped(true), at(Some(MAX_TOKENS)));
        assert_eq!(at(None).settings_value(), "0");
    }
}
