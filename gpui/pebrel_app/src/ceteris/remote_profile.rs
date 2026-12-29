//! Ceteris fields of an SSH profile that Pebrel's host library does not have:
//! the profile id remote folders point at, the default remote folder and the
//! tmux launch policy (Electron `ssh-profiles.json`, `S:types.ts SshProfile`).
//!
//! Key design:
//! - Stored inside Pebrel's `SshProfileAuth` as one `ceteris` object in
//!   `ssh_profiles.json`, so a renamed destination keeps its Ceteris fields
//!   and there is one host library, not two that drift apart.
//! - A profile's id is the imported Electron id when it has one, else its
//!   Pebrel destination. Folder ids (`ssh:<profile>:<path>`) use that id, so
//!   bookmarks imported from the Electron build still find their server.
//! - `tmuxSessionName` and `tmuxSessionPolicy` are kept for import and export
//!   only. The Electron build stopped reading them: the session name always
//!   comes from the folder (`remote_launch::tmux_session_name`).
//!
//! Do not put connection logic here (that is `ssh_session`), and do not build
//! shell commands here (that is `remote_launch.rs`).

use serde::{Deserialize, Serialize};

/// `tmuxMode` of the Electron profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TmuxMode {
    #[default]
    Disabled,
    AttachOrCreate,
}

/// `tmuxOnMissing`: what a tab does when tmux is absent or fails to start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TmuxOnMissing {
    /// Print why and continue in the plain remote shell.
    #[default]
    FallbackShell,
    /// Print why and end the session.
    Fail,
}

/// `tmuxSessionPolicy`, kept for round trips only (see the module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TmuxSessionPolicy {
    #[default]
    Reuse,
    NewPerLaunch,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CeterisProfile {
    /// Electron profile id. Empty for hosts added in this build.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_remote_cwd: Option<String>,
    pub tmux_mode: TmuxMode,
    pub tmux_on_missing: TmuxOnMissing,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tmux_session_name: Option<String>,
    pub tmux_session_policy: TmuxSessionPolicy,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added_at: Option<u64>,
}

impl CeterisProfile {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

/// The start folder typed in the host editor: `None` for an empty field.
///
/// # Errors
/// Text that is neither an absolute path nor under the home folder (`~`).
/// A relative path would mean something else in the shell than over SFTP.
pub(crate) fn parse_start_folder(text: &str) -> Result<Option<String>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let rooted = text == "~" || text.starts_with("~/") || text.starts_with('/');
    if !rooted || text.chars().any(char::is_control) {
        return Err(());
    }
    Ok(Some(text.to_owned()))
}

/// The id remote folders use for the profile with `destination`.
pub(crate) fn profile_id<'a>(destination: &'a str, extras: &'a CeterisProfile) -> &'a str {
    if extras.id.is_empty() { destination } else { &extras.id }
}

/// The profile a folder's profile id points at.
pub(crate) fn find<'a>(
    profiles: &'a [crate::ssh_profiles::SshProfileAuth],
    id: &str,
) -> Option<&'a crate::ssh_profiles::SshProfileAuth> {
    profiles
        .iter()
        .find(|profile| !profile.ceteris.id.is_empty() && profile.ceteris.id == id)
        .or_else(|| profiles.iter().find(|profile| profile.destination == id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electron_fields_round_trip_and_defaults_stay_out_of_the_file() {
        let text = r#"{"id":"p1","defaultRemoteCwd":"~/repo","tmuxMode":"attach-or-create",
            "tmuxOnMissing":"fail","tmuxSessionName":"x","tmuxSessionPolicy":"new-per-launch",
            "addedAt":5}"#;
        let profile: CeterisProfile = serde_json::from_str(text).unwrap();
        assert_eq!(profile.tmux_mode, TmuxMode::AttachOrCreate);
        assert_eq!(profile.tmux_on_missing, TmuxOnMissing::Fail);
        assert_eq!(profile.tmux_session_policy, TmuxSessionPolicy::NewPerLaunch);
        let back: CeterisProfile =
            serde_json::from_str(&serde_json::to_string(&profile).unwrap()).unwrap();
        assert_eq!(back, profile);
        assert!(CeterisProfile::default().is_default());
        assert!(!back.is_default());
    }

    #[test]
    fn a_start_folder_is_absolute_or_under_home() {
        assert_eq!(parse_start_folder("  "), Ok(None));
        for good in ["~", "~/repo", "/data/my project"] {
            assert_eq!(parse_start_folder(&format!(" {good} ")), Ok(Some(good.to_owned())));
        }
        for bad in ["repo", "$HOME/x", "~other/x", "/a\nb"] {
            assert_eq!(parse_start_folder(bad), Err(()), "{bad:?}");
        }
    }

    #[test]
    fn the_id_falls_back_to_the_destination() {
        let extras = CeterisProfile::default();
        assert_eq!(profile_id("me@box", &extras), "me@box");
        let extras = CeterisProfile { id: "uuid".into(), ..CeterisProfile::default() };
        assert_eq!(profile_id("me@box", &extras), "uuid");
    }
}
