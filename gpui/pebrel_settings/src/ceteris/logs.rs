//! Log level of the persistent daily log (Electron `advanced.logLevel`).

use crate::RawSettings;

pub const LOG_LEVEL_KEY: &str = "ceteris_log_level";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogLevel {
    /// State changes, warnings and errors.
    #[default]
    Info,
    /// Also IPC payloads and PTY bytes; large and may contain secrets typed
    /// into terminals.
    Debug,
}

impl LogLevel {
    pub const VALUES: &'static [&'static str] = &["info", "debug"];

    pub fn from_settings(value: &str) -> Option<Self> {
        match value.trim() {
            value if value.eq_ignore_ascii_case("info") => Some(Self::Info),
            value if value.eq_ignore_ascii_case("debug") => Some(Self::Debug),
            _ => None,
        }
    }

    pub fn settings_value(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Debug => "debug",
        }
    }

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        raw.value(LOG_LEVEL_KEY).and_then(Self::from_settings).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electron_spellings_parse_and_default_is_info() {
        assert_eq!(LogLevel::from_raw(&RawSettings::from_text("")), LogLevel::Info);
        let debug = RawSettings::from_text("ceteris_log_level=DEBUG\n");
        assert_eq!(LogLevel::from_raw(&debug), LogLevel::Debug);
        let invalid = RawSettings::from_text("ceteris_log_level=trace\n");
        assert_eq!(LogLevel::from_raw(&invalid), LogLevel::Info);
    }
}
