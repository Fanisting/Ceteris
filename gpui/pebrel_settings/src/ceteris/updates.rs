//! Settings of `ceteris-update-check` (ADR-018) and `agent-updates`: whether
//! Ceteris and the agent CLIs are checked for new versions, and whether
//! agent updates run on their own.

use crate::{RawSettings, UiValueKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateSettings {
    /// Check GitHub releases of Ceteris; notice only, never a download.
    pub check_ceteris: bool,
    /// Check installed agent CLIs for new versions.
    pub check_agents: bool,
    /// Update agents on their own after a 30 s countdown. Off by default.
    pub auto_update_agents: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self { check_ceteris: true, check_agents: true, auto_update_agents: false }
    }
}

impl UpdateSettings {
    pub const CHECK_CETERIS_KEY: &'static str = "ceteris_auto_check_updates";
    pub const CHECK_AGENTS_KEY: &'static str = "ceteris_auto_check_agents";
    pub const AUTO_UPDATE_AGENTS_KEY: &'static str = "ceteris_auto_update_agents";
    pub(crate) const KEYS: &'static [&'static str] =
        &[Self::CHECK_CETERIS_KEY, Self::CHECK_AGENTS_KEY, Self::AUTO_UPDATE_AGENTS_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self {
            check_ceteris: raw.bool_on(Self::CHECK_CETERIS_KEY).unwrap_or(true),
            check_agents: raw.bool_on(Self::CHECK_AGENTS_KEY).unwrap_or(true),
            auto_update_agents: raw.bool_on(Self::AUTO_UPDATE_AGENTS_KEY).unwrap_or(false),
        }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        Self::KEYS.contains(&key).then_some(UiValueKind::Boolean)
    }
}
