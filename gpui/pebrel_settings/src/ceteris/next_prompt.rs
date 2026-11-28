//! Settings of the `next-prompt` feature. Provider and model are Pebrel's
//! `prompt_suggestions_*` keys; this only chooses the delivery.

use crate::{RawSettings, UiValueKind};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NextPromptSettings {
    /// Pebrel's native composer adapters (launch wrapper `ceteris predict`).
    /// Off by default: Ceteris shows a chip instead, and both at once would
    /// pay twice for the same turn.
    pub native: bool,
}

impl NextPromptSettings {
    pub const NATIVE_KEY: &'static str = "ceteris_next_prompt_native";
    #[cfg(test)]
    pub(crate) const KEYS: &'static [&'static str] = &[Self::NATIVE_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self { native: raw.bool_on(Self::NATIVE_KEY).unwrap_or(false) }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        (key == Self::NATIVE_KEY).then_some(UiValueKind::Boolean)
    }
}
