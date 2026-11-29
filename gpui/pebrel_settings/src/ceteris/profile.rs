//! Settings of the `user-name` (ADR-052) and `main-agent` (ADR-042)
//! features: what to call the user and which agent comes first. Both are
//! asked once; the `*_asked` flags remember that.

use crate::{RawSettings, UiValueKind};

pub const MAX_USER_NAME_CHARS: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileSettings {
    /// Empty when the user skipped or was not asked yet.
    pub user_name: String,
    pub user_name_asked: bool,
    /// Launch template id of the main agent, empty when none was chosen.
    pub main_agent: String,
    pub main_agent_asked: bool,
}

/// A name fit to show: trimmed, no control characters, at most 40 chars.
/// `None` when nothing is left.
pub fn clean_user_name(raw: &str) -> Option<String> {
    let name: String = raw.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some(name.chars().take(MAX_USER_NAME_CHARS).collect::<String>().trim_end().to_owned())
}

impl ProfileSettings {
    pub const USER_NAME_KEY: &'static str = "ceteris_user_name";
    pub const USER_NAME_ASKED_KEY: &'static str = "ceteris_user_name_asked";
    pub const MAIN_AGENT_KEY: &'static str = "ceteris_main_agent";
    pub const MAIN_AGENT_ASKED_KEY: &'static str = "ceteris_main_agent_asked";
    #[cfg(test)]
    pub(crate) const KEYS: &'static [&'static str] = &[
        Self::USER_NAME_KEY,
        Self::USER_NAME_ASKED_KEY,
        Self::MAIN_AGENT_KEY,
        Self::MAIN_AGENT_ASKED_KEY,
    ];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self {
            user_name: raw.value(Self::USER_NAME_KEY).and_then(clean_user_name).unwrap_or_default(),
            user_name_asked: raw.bool_on(Self::USER_NAME_ASKED_KEY).unwrap_or(false),
            main_agent: raw
                .value(Self::MAIN_AGENT_KEY)
                .filter(|id| id.chars().all(|c| c.is_ascii_graphic()))
                .unwrap_or("")
                .to_owned(),
            main_agent_asked: raw.bool_on(Self::MAIN_AGENT_ASKED_KEY).unwrap_or(false),
        }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        match key {
            Self::USER_NAME_KEY | Self::MAIN_AGENT_KEY => Some(UiValueKind::String),
            Self::USER_NAME_ASKED_KEY | Self::MAIN_AGENT_ASKED_KEY => Some(UiValueKind::Boolean),
            _ => None,
        }
    }
}
