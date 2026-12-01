//! Release channel of this build (stable, beta or dev), chosen at compile
//! time with `CETERIS_CHANNEL`; unset means stable. Channels run side by side,
//! so each has its own data directory, display name and Windows app id.
//!
//! This is the only channel table; everything else reads it (Electron kept its
//! table in `src/shared/channel.ts`). `pebrel_terminal` cannot depend on this
//! crate and mirrors `DATA_DIR_NAME`; keep the two in step.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Beta,
    Dev,
}

/// The channel this binary was built for. A value other than stable, beta or
/// dev fails the build.
pub const CHANNEL: Channel = parse(option_env!("CETERIS_CHANNEL"));

impl Channel {
    /// Lower case id used in log file names.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Dev => "dev",
        }
    }

    /// Window titles, tray and taskbar.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Stable => "Ceteris",
            Self::Beta => "Ceteris Beta",
            Self::Dev => "Ceteris (dev)",
        }
    }

    /// Folder under `%APPDATA%`. Never `Ceteris`: that is the Electron app's.
    pub const fn data_dir_name(self) -> &'static str {
        match self {
            Self::Stable => "CeterisNext",
            Self::Beta => "CeterisNext Beta",
            Self::Dev => "CeterisNext (dev)",
        }
    }

    /// Windows AppUserModelID; the Electron build uses `com.fanisting.ceteris`.
    pub const fn windows_app_id(self) -> &'static str {
        match self {
            Self::Stable => "com.fanisting.ceteris.next",
            Self::Beta => "com.fanisting.ceteris.next.beta",
            Self::Dev => "com.fanisting.ceteris.next.dev",
        }
    }

    /// Whether the automatic Ceteris and agent update checks run. Beta and
    /// dev are local test builds: a notice to download the stable installer
    /// would be noise there. "Check now" still works in every channel.
    pub const fn checks_for_updates(self) -> bool {
        matches!(self, Self::Stable)
    }
}

const fn parse(value: Option<&str>) -> Channel {
    let Some(value) = value else { return Channel::Stable };
    if same(value, "stable") {
        Channel::Stable
    } else if same(value, "beta") {
        Channel::Beta
    } else if same(value, "dev") {
        Channel::Dev
    } else {
        panic!("CETERIS_CHANNEL must be stable, beta or dev; fix the build command")
    }
}

const fn same(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_never_share_a_data_dir_name_or_app_id() {
        let all = [Channel::Stable, Channel::Beta, Channel::Dev];
        for (index, channel) in all.iter().enumerate() {
            assert_eq!(parse(Some(channel.id())), *channel);
            assert_ne!(channel.data_dir_name(), "Ceteris", "the Electron app owns that folder");
            for other in &all[index + 1..] {
                assert_ne!(channel.data_dir_name(), other.data_dir_name());
                assert_ne!(channel.windows_app_id(), other.windows_app_id());
                assert_ne!(channel.display_name(), other.display_name());
            }
        }
        assert_eq!(parse(None), Channel::Stable);
    }

    #[test]
    fn only_stable_checks_for_updates_on_its_own() {
        assert!(Channel::Stable.checks_for_updates());
        assert!(!Channel::Beta.checks_for_updates());
        assert!(!Channel::Dev.checks_for_updates());
    }
}
