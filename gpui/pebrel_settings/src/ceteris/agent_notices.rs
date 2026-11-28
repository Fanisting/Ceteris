//! Settings of the Ceteris agent notices: done notifications (ADR-048), the
//! AI-written voice (ADR-057), celebrations and the title bar pebble (ADR-027),
//! and the switch that keeps Pebrel's broader system notifications.
//!
//! Every key is new (prefix `ceteris_`); nothing is read from Pebrel keys.
//! Do not put provider keys here: the OpenRouter key lives in the credential
//! store, not in the settings file.

use crate::{RawSettings, UiValueKind};

/// Default model of the AI voice, chosen on 2026-11-22 (cheap, about 1 s).
pub const DEFAULT_VOICE_MODEL: &str = "z-ai/glm-5.3-flash";

/// The five voices of ADR-057, letters A to E on the settings page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoticeVoice {
    #[default]
    Mascot,
    Nudge,
    Cat,
    Quest,
    Stickers,
}

impl NoticeVoice {
    pub const ALL: [Self; 5] = [Self::Mascot, Self::Nudge, Self::Cat, Self::Quest, Self::Stickers];

    pub fn id(self) -> &'static str {
        match self {
            Self::Mascot => "mascot",
            Self::Nudge => "nudge",
            Self::Cat => "cat",
            Self::Quest => "quest",
            Self::Stickers => "stickers",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|voice| voice.id().eq_ignore_ascii_case(value.trim()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentNoticeSettings {
    /// Master switch of done notifications (a tab's bell must be on too).
    pub notify_enabled: bool,
    /// Pebrel's system notification for every agent turn and question, not
    /// only belled tabs. Off: Ceteris notifies only tabs whose bell is on.
    pub notify_all_agents: bool,
    pub voice_enabled: bool,
    pub voice: NoticeVoice,
    pub voice_model: String,
    /// Send the last characters of the answer to the model too.
    pub voice_include_answer: bool,
    pub celebrations: bool,
    pub pebble: bool,
}

impl Default for AgentNoticeSettings {
    fn default() -> Self {
        Self {
            notify_enabled: true,
            notify_all_agents: false,
            voice_enabled: false,
            voice: NoticeVoice::Mascot,
            voice_model: DEFAULT_VOICE_MODEL.to_owned(),
            voice_include_answer: true,
            celebrations: true,
            pebble: false,
        }
    }
}

pub const NOTIFY_ENABLED: &str = "ceteris_notify_enabled";
pub const NOTIFY_ALL_AGENTS: &str = "ceteris_notify_all_agents";
pub const VOICE_ENABLED: &str = "ceteris_notify_voice";
pub const VOICE: &str = "ceteris_notify_voice_id";
pub const VOICE_MODEL: &str = "ceteris_notify_voice_model";
pub const VOICE_INCLUDE_ANSWER: &str = "ceteris_notify_voice_include_answer";
pub const CELEBRATIONS: &str = "ceteris_celebrations";
pub const PEBBLE: &str = "ceteris_pebble";

pub(crate) const KEYS: &[&str] = &[
    NOTIFY_ENABLED,
    NOTIFY_ALL_AGENTS,
    VOICE_ENABLED,
    VOICE,
    VOICE_MODEL,
    VOICE_INCLUDE_ANSWER,
    CELEBRATIONS,
    PEBBLE,
];

impl AgentNoticeSettings {
    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        let defaults = Self::default();
        Self {
            notify_enabled: raw.bool_on(NOTIFY_ENABLED).unwrap_or(defaults.notify_enabled),
            notify_all_agents: raw.bool_on(NOTIFY_ALL_AGENTS).unwrap_or(defaults.notify_all_agents),
            voice_enabled: raw.bool_on(VOICE_ENABLED).unwrap_or(defaults.voice_enabled),
            voice: raw.value(VOICE).and_then(NoticeVoice::parse).unwrap_or(defaults.voice),
            voice_model: raw
                .value(VOICE_MODEL)
                .map(str::trim)
                .filter(|model| !model.is_empty())
                .map_or(defaults.voice_model, str::to_owned),
            voice_include_answer: raw
                .bool_on(VOICE_INCLUDE_ANSWER)
                .unwrap_or(defaults.voice_include_answer),
            celebrations: raw.bool_on(CELEBRATIONS).unwrap_or(defaults.celebrations),
            pebble: raw.bool_on(PEBBLE).unwrap_or(defaults.pebble),
        }
    }

    pub(crate) fn ui_value_kind(key: &str) -> Option<UiValueKind> {
        match key {
            VOICE | VOICE_MODEL => Some(UiValueKind::String),
            key if KEYS.contains(&key) => Some(UiValueKind::Boolean),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_electron_build() {
        let parsed = AgentNoticeSettings::from_raw(&RawSettings::from_text(""));
        assert_eq!(parsed, AgentNoticeSettings::default());
        assert!(parsed.notify_enabled && !parsed.voice_enabled && parsed.celebrations);
        assert!(!parsed.pebble && !parsed.notify_all_agents);
        assert_eq!(parsed.voice_model, "z-ai/glm-5.3-flash");
    }

    #[test]
    fn keys_round_trip_and_bad_values_fall_back() {
        let raw = RawSettings::from_text(
            "ceteris_notify_enabled=off\nceteris_notify_voice=on\nceteris_notify_voice_id=Cat\n\
             ceteris_notify_voice_model= openai/gpt-x \nceteris_pebble=yes\nceteris_celebrations=maybe\n",
        );
        let parsed = AgentNoticeSettings::from_raw(&raw);
        assert!(!parsed.notify_enabled && parsed.voice_enabled && parsed.pebble);
        assert_eq!(parsed.voice, NoticeVoice::Cat);
        assert_eq!(parsed.voice_model, "openai/gpt-x");
        assert!(parsed.celebrations, "an unreadable value keeps the default");
        let unknown = RawSettings::from_text("ceteris_notify_voice_id=parrot\n");
        assert_eq!(AgentNoticeSettings::from_raw(&unknown).voice, NoticeVoice::Mascot);
    }

    #[test]
    fn every_key_has_a_kind() {
        for key in KEYS {
            assert!(AgentNoticeSettings::ui_value_kind(key).is_some(), "{key}");
        }
        assert_eq!(AgentNoticeSettings::ui_value_kind("theme"), None);
    }
}
