//! Settings of the `agent-titles` feature (ADR-029): optional AI written tab
//! titles, the user's guide for them, and the title length limit.

use crate::{RawSettings, UiValueKind};

pub const DEFAULT_MAX_CHARS: u32 = 24;
pub const MIN_MAX_CHARS: u32 = 8;
pub const MAX_MAX_CHARS: u32 = 60;
pub const MAX_GUIDE_CHARS: usize = 2000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentTitleSettings {
    /// A model writes the title after each turn. Off by default.
    pub ai: bool,
    /// The user's rules for titles; empty means the built in guide.
    pub guide: String,
    /// Titles are cut to this many characters (8..=60).
    pub max_chars: u32,
}

impl Default for AgentTitleSettings {
    fn default() -> Self {
        Self { ai: false, guide: String::new(), max_chars: DEFAULT_MAX_CHARS }
    }
}

impl AgentTitleSettings {
    pub const AI_KEY: &'static str = "ceteris_tab_titles_ai";
    pub const GUIDE_KEY: &'static str = "ceteris_tab_titles_guide";
    pub const MAX_CHARS_KEY: &'static str = "ceteris_tab_titles_max_chars";
    #[cfg(test)]
    pub(crate) const KEYS: &'static [&'static str] =
        &[Self::AI_KEY, Self::GUIDE_KEY, Self::MAX_CHARS_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        let max_chars =
            raw.f32(Self::MAX_CHARS_KEY).filter(|n| n.is_finite()).map_or(DEFAULT_MAX_CHARS, |n| {
                (n.round() as i64).clamp(i64::from(MIN_MAX_CHARS), i64::from(MAX_MAX_CHARS)) as u32
            });
        Self {
            ai: raw.bool_on(Self::AI_KEY).unwrap_or(false),
            guide: raw
                .value(Self::GUIDE_KEY)
                .map(|guide| guide.chars().take(MAX_GUIDE_CHARS).collect())
                .unwrap_or_default(),
            max_chars,
        }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        match key {
            Self::AI_KEY => Some(UiValueKind::Boolean),
            Self::GUIDE_KEY => Some(UiValueKind::String),
            Self::MAX_CHARS_KEY => Some(UiValueKind::Number),
            _ => None,
        }
    }
}
