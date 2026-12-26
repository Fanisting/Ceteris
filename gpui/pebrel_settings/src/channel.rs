//! Release channel of this build (stable, beta or dev), chosen at compile
//! time with `CETERIS_CHANNEL`; unset means stable. Channels run side by side,
//! so each has its own data directory, display name and Windows app id.
//!
//! This is the only channel table; everything else reads it (Electron kept its
//! table in `src/shared/channel.ts`). `pebrel_terminal` cannot depend on this
//! crate and mirrors `DATA_DIR_NAME`; keep the two in step. The packaging
//! scripts mirror the package names (`scripts/channel.ps1`,
//! `scripts/installer.iss`); a test in `pebrel_app/src/ceteris/channel.rs`
//! checks them.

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

    /// Window titles, tray, taskbar, Start menu, Installed apps and the
    /// Explorer menu. Never plain "Ceteris": the Electron app keeps that name
    /// and both are installed side by side (user, 2026-12-07).
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Stable => "Ceteris Next",
            Self::Beta => "Ceteris Next Beta",
            Self::Dev => "Ceteris Next (dev)",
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

    /// The app exe as installed and zipped. Cargo always builds
    /// `ceteris.exe`; packaging renames it. Separate names matter because
    /// Windows tools match processes by image name (`taskkill /im`), so a
    /// beta install could otherwise close the stable app.
    pub const fn exe_name(self) -> &'static str {
        match self {
            Self::Stable => "ceteris.exe",
            Self::Beta => "ceteris-beta.exe",
            Self::Dev => "ceteris-dev.exe",
        }
    }

    /// The console launcher (`ceteris-cli.exe` renamed) that sits next to
    /// [`Self::exe_name`] and on PATH; two channels on PATH must not shadow
    /// each other.
    pub const fn cli_name(self) -> &'static str {
        match self {
            Self::Stable => "ceteris.com",
            Self::Beta => "ceteris-beta.com",
            Self::Dev => "ceteris-dev.com",
        }
    }

    /// File name prefix of the installer and zip:
    /// `<brand>-v<version>-windows-<arch>-setup.exe`. The update check skips
    /// the other channels' files by it.
    pub const fn package_brand(self) -> &'static str {
        match self {
            Self::Stable => "Ceteris",
            Self::Beta => "CeterisBeta",
            Self::Dev => "CeterisDev",
        }
    }

    /// HKCU key name of the Explorer "Open in Ceteris" verbs and the
    /// installer's own settings (`Software\<key>`). The Electron app owns
    /// `Ceteris`.
    pub const fn registry_key(self) -> &'static str {
        match self {
            Self::Stable => "CeterisNext",
            Self::Beta => "CeterisNextBeta",
            Self::Dev => "CeterisNextDev",
        }
    }

    /// File stem of the agent hook helper (`<stem>.exe` under `runtime\`).
    /// Agent configs are shared by every installed channel, so each channel
    /// writes entries that run its own helper and owns only those: stable
    /// never edits or removes a beta entry and the reverse.
    pub const fn hook_helper(self) -> &'static str {
        match self {
            Self::Stable => "ceteris-hook",
            Self::Beta => "ceteris-beta-hook",
            Self::Dev => "ceteris-dev-hook",
        }
    }

    /// Stem of the hook files Ceteris writes into agent config folders
    /// (`plugins/<stem>.js`, `extensions/<stem>.ts`, `hooks/<stem>.json`) and
    /// of its Antigravity hook group, for the same reason as
    /// [`Self::hook_helper`].
    pub const fn hook_file_stem(self) -> &'static str {
        match self {
            Self::Stable => "ceteris",
            Self::Beta => "ceteris-beta",
            Self::Dev => "ceteris-dev",
        }
    }

    /// tmux server name on remote hosts (`tmux -L`). Every build reaches the
    /// same tmux on a host, so with one socket a beta test could attach to a
    /// real session and type into it. Electron used `ceteris`,
    /// `ceteris-beta` and `ceteris-dev`; these never meet those.
    pub const fn tmux_socket(self) -> &'static str {
        match self {
            Self::Stable => "ceteris-next",
            Self::Beta => "ceteris-next-beta",
            Self::Dev => "ceteris-next-dev",
        }
    }

    /// Default Ceteris Link host port for a new data folder; a saved port is
    /// left alone. Electron's channels use 38787 to 38789, so these sit ten
    /// above them and both apps can host at once.
    pub const fn link_port(self) -> u16 {
        match self {
            Self::Stable => 38797,
            Self::Beta => 38798,
            Self::Dev => 38799,
        }
    }
}

/// Every channel, for checks that compare them.
pub const ALL: [Channel; 3] = [Channel::Stable, Channel::Beta, Channel::Dev];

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
    fn channels_never_share_package_names() {
        for (index, channel) in ALL.iter().enumerate() {
            assert!(channel.exe_name().ends_with(".exe"));
            assert!(channel.cli_name().ends_with(".com"));
            assert_ne!(channel.registry_key(), "Ceteris", "the Electron app owns that key");
            for other in &ALL[index + 1..] {
                assert_ne!(channel.exe_name(), other.exe_name());
                assert_ne!(channel.cli_name(), other.cli_name());
                assert_ne!(channel.package_brand(), other.package_brand());
                assert_ne!(channel.registry_key(), other.registry_key());
                assert_ne!(channel.hook_helper(), other.hook_helper());
                assert_ne!(channel.hook_file_stem(), other.hook_file_stem());
            }
        }
    }

    #[test]
    fn channels_never_share_a_remote_session_or_link_port() {
        let electron_sockets = ["ceteris", "ceteris-beta", "ceteris-dev"];
        for (index, channel) in ALL.iter().enumerate() {
            assert!(
                !electron_sockets.contains(&channel.tmux_socket()),
                "Electron owns that socket"
            );
            assert!(!(38787..=38789).contains(&channel.link_port()), "Electron owns that port");
            for other in &ALL[index + 1..] {
                assert_ne!(channel.tmux_socket(), other.tmux_socket());
                assert_ne!(channel.link_port(), other.link_port());
            }
        }
    }

    #[test]
    fn only_stable_checks_for_updates_on_its_own() {
        assert!(Channel::Stable.checks_for_updates());
        assert!(!Channel::Beta.checks_for_updates());
        assert!(!Channel::Dev.checks_for_updates());
    }
}
