//! Fingerprint history of SSH host keys (Electron `known-hosts-manager.ts`,
//! `known-hosts-history.json`): every key a server showed, with the time it
//! was first seen, so a changed key stands out as a possible interception.
//!
//! Key design:
//! - The file keeps the Electron format `{version: 1, entries: [{host,
//!   timeline: [{fingerprint, keyType, firstSeenAt}]}]}` so an imported data
//!   folder keeps its history. Hosts are named like OpenSSH known_hosts:
//!   `host`, or `[host]:port` off port 22.
//! - `~/.ssh/known_hosts` stays the trust store (russh checks it). This file
//!   only remembers what was seen; it never makes a key trusted.
//! - A key that differs from the one in known_hosts refuses the connection
//!   with a message naming the old and the new fingerprint.
//!
//! Do not prompt from here; prompts are `ssh_prompt`.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "known-hosts-history.json";
const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Sighting {
    pub fingerprint: String,
    pub key_type: String,
    pub first_seen_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HostHistory {
    pub host: String,
    pub timeline: Vec<Sighting>,
}

impl HostHistory {
    /// The key changed at least once: shown highlighted in the list.
    pub(crate) fn changed(&self) -> bool {
        self.timeline.len() > 1
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct History {
    version: u32,
    pub entries: Vec<HostHistory>,
}

impl Default for History {
    fn default() -> Self {
        Self { version: VERSION, entries: Vec::new() }
    }
}

/// What a sighting meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    First,
    Same,
    Changed { previous: String },
}

pub(crate) fn host_name(host: &str, port: u16) -> String {
    if port == 22 { host.to_owned() } else { format!("[{host}]:{port}") }
}

pub(crate) fn path() -> PathBuf {
    crate::display::nebula_data_dir().join(FILE_NAME)
}

impl History {
    /// # Errors
    /// When the file exists but cannot be read or parsed, or has another version.
    pub(crate) fn load(path: &Path) -> io::Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::default());
            },
            Err(error) => return Err(error),
        };
        let history: Self = serde_json::from_str(&text).map_err(|error| {
            io::Error::new(io::ErrorKind::InvalidData, format!("{}: {error}", path.display()))
        })?;
        if history.version != VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} has version {}, expected {VERSION}", path.display(), history.version),
            ));
        }
        Ok(history)
    }

    pub(crate) fn save(&self, path: &Path) -> io::Result<()> {
        let text = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        crate::atomic_file::write(path, &text)
    }

    /// Records a key shown by `host`.
    pub(crate) fn observe(
        &mut self,
        host: &str,
        fingerprint: &str,
        key_type: &str,
        now: u64,
    ) -> Seen {
        let sighting = || Sighting {
            fingerprint: fingerprint.to_owned(),
            key_type: key_type.to_owned(),
            first_seen_at: now,
        };
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.host == host) else {
            self.entries.push(HostHistory { host: host.to_owned(), timeline: vec![sighting()] });
            return Seen::First;
        };
        let last = entry.timeline.last().map(|last| last.fingerprint.clone());
        match last {
            Some(previous) if previous == fingerprint => Seen::Same,
            Some(previous) => {
                entry.timeline.push(sighting());
                Seen::Changed { previous }
            },
            None => {
                entry.timeline.push(sighting());
                Seen::First
            },
        }
    }

    /// The fingerprint seen before the current one, if the key changed.
    pub(crate) fn previous(&self, host: &str) -> Option<&str> {
        let entry = self.entries.iter().find(|entry| entry.host == host)?;
        let count = entry.timeline.len();
        (count > 1).then(|| entry.timeline[count - 2].fingerprint.as_str())
    }
}

fn record(host: &str, port: u16, key: &russh::keys::ssh_key::PublicKey) -> Option<String> {
    let name = host_name(host, port);
    let fingerprint = key.fingerprint(russh::keys::ssh_key::HashAlg::Sha256).to_string();
    let path = path();
    let mut history = match History::load(&path) {
        Ok(history) => history,
        Err(error) => {
            log::warn!("ceteris known hosts history not updated for {name}: {error}");
            return None;
        },
    };
    let now = super::folders::now_ms();
    let seen = history.observe(&name, &fingerprint, key.algorithm().as_str(), now);
    if seen != Seen::Same
        && let Err(error) = history.save(&path)
    {
        log::warn!("ceteris known hosts history: cannot save {}: {error}", path.display());
    }
    history.previous(&name).map(str::to_owned)
}

/// Notes a key the server showed and known_hosts accepted or the user trusted.
pub(crate) fn seen(host: &str, port: u16, key: &russh::keys::ssh_key::PublicKey) {
    record(host, port, key);
}

/// The refusal for a key that differs from known_hosts line `line`.
pub(crate) fn changed_key_error(
    host: &str,
    port: u16,
    key: &russh::keys::ssh_key::PublicKey,
    line: usize,
) -> russh::Error {
    let previous = record(host, port, key).unwrap_or_else(|| "unknown".to_owned());
    let language =
        crate::i18n::LanguagePreference::from(pebrel_settings::RuntimeSettings::load().language)
            .resolved();
    let message = language.format(
        crate::i18n::Message::CeterisRemoteHostKeyChanged,
        &[
            ("host", &host_name(host, port)),
            ("previous", &previous),
            ("current", &key.fingerprint(russh::keys::ssh_key::HashAlg::Sha256).to_string()),
            ("line", &line.to_string()),
        ],
    );
    russh::Error::IO(io::Error::new(io::ErrorKind::PermissionDenied, message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_fingerprint_is_a_change_and_kept_in_order() {
        let mut history = History::default();
        assert_eq!(history.observe("box", "SHA256:a", "ssh-ed25519", 1), Seen::First);
        assert_eq!(history.observe("box", "SHA256:a", "ssh-ed25519", 2), Seen::Same);
        assert_eq!(
            history.observe("box", "SHA256:b", "ssh-ed25519", 3),
            Seen::Changed { previous: "SHA256:a".into() }
        );
        assert_eq!(history.previous("box"), Some("SHA256:a"));
        assert!(history.entries[0].changed());
        assert_eq!(history.entries[0].timeline[1].first_seen_at, 3);
        assert_eq!(history.observe("[box]:2222", "SHA256:a", "ssh-rsa", 4), Seen::First);
        assert_eq!(host_name("box", 2222), "[box]:2222");
    }

    #[test]
    fn the_electron_file_round_trips_and_other_versions_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE_NAME);
        std::fs::write(
            &file,
            r#"{"version":1,"entries":[{"host":"box","timeline":[{"fingerprint":"SHA256:a","keyType":"ssh-ed25519","firstSeenAt":5}]}]}"#,
        )
        .unwrap();
        let mut history = History::load(&file).unwrap();
        assert_eq!(history.entries[0].timeline[0].key_type, "ssh-ed25519");
        history.observe("box", "SHA256:b", "ssh-ed25519", 6);
        history.save(&file).unwrap();
        assert_eq!(History::load(&file).unwrap(), history);
        std::fs::write(&file, r#"{"version":2,"entries":[]}"#).unwrap();
        assert!(History::load(&file).is_err());
        assert!(History::load(&dir.path().join("missing.json")).unwrap().entries.is_empty());
    }
}
