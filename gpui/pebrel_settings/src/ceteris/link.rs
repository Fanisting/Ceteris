//! Settings of Ceteris Link (`link-core`): the host switch, bind address,
//! port and token, and the client's saved hosts.
//!
//! Tokens are stored in plain text, as the Electron app stores them (its
//! `settings.link.hostToken` and `savedHosts[].token`): the token is the only
//! credential, and the settings file sits in the user's private data folder.
//! They must never reach a log or an export: [`Secret`] prints as `<redacted>`
//! and `SECRET_KEYS` lists the keys exports must drop.
//!
//! Saved hosts are one line: entries joined by `;`, fields by `,`, in the
//! order id, label, host, port, token, auto connect (`1`/`0`). Inside a field
//! `%`, `;` and `,` are written `%25`, `%3B` and `%2C`. Malformed entries are
//! dropped on read, so a hand edit cannot break the list.

use std::fmt;

use crate::{RawSettings, UiValueKind};

/// A credential that never prints.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_empty() { "<empty>" } else { "<redacted>" })
    }
}

/// Where the host listens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindChoice {
    /// The Tailscale address (100.64.0.0/10) when there is one, else loopback.
    Auto,
    /// 127.0.0.1 only: reachable through an SSH tunnel.
    Loopback,
    /// Every interface (0.0.0.0). Only when the user picks it.
    Lan,
    /// One address the user typed.
    Address(String),
}

impl BindChoice {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Self::Auto,
            "loopback" => Self::Loopback,
            "lan" => Self::Lan,
            _ => Self::Address(value.trim().to_owned()),
        }
    }

    pub fn stored(&self) -> String {
        match self {
            Self::Auto => "auto".into(),
            Self::Loopback => "loopback".into(),
            Self::Lan => "lan".into(),
            Self::Address(address) => address.clone(),
        }
    }
}

/// One host the client can connect to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedHost {
    /// Stable id, also used to name the host's tabs and folders.
    pub id: String,
    pub label: String,
    /// Host name or address.
    pub host: String,
    pub port: u16,
    pub token: Secret,
    /// Connect when Ceteris starts and keep reconnecting.
    pub auto_connect: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkSettings {
    pub host_enabled: bool,
    pub bind: BindChoice,
    pub port: u16,
    /// Empty until hosting is first turned on.
    pub token: Secret,
    pub hosts: Vec<SavedHost>,
}

/// Matches `ceteris::link::DEFAULT_PORT` in the app (Electron channels use
/// 38787 to 38789).
pub const DEFAULT_PORT: u16 = 38797;
pub const MAX_HOSTS: usize = 32;
const MAX_FIELD_CHARS: usize = 256;

impl Default for LinkSettings {
    fn default() -> Self {
        Self {
            host_enabled: false,
            bind: BindChoice::Auto,
            port: DEFAULT_PORT,
            token: Secret::default(),
            hosts: Vec::new(),
        }
    }
}

impl LinkSettings {
    pub const HOST_ENABLED_KEY: &'static str = "ceteris_link_host";
    pub const BIND_KEY: &'static str = "ceteris_link_bind";
    pub const PORT_KEY: &'static str = "ceteris_link_port";
    pub const TOKEN_KEY: &'static str = "ceteris_link_token";
    pub const HOSTS_KEY: &'static str = "ceteris_link_hosts";
    /// Keys "Restore defaults" resets. The token and the saved hosts are data,
    /// not preferences, and stay.
    pub const RESET_KEYS: &'static [&'static str] =
        &[Self::HOST_ENABLED_KEY, Self::BIND_KEY, Self::PORT_KEY];
    /// Keys holding credentials; exports and sync must leave them out.
    pub const SECRET_KEYS: &'static [&'static str] = &[Self::TOKEN_KEY, Self::HOSTS_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        Self {
            host_enabled: raw.bool_on(Self::HOST_ENABLED_KEY).unwrap_or(false),
            bind: raw.value(Self::BIND_KEY).map(BindChoice::parse).unwrap_or(BindChoice::Auto),
            port: raw
                .value(Self::PORT_KEY)
                .and_then(|value| value.parse::<u16>().ok())
                .filter(|port| *port > 0)
                .unwrap_or(DEFAULT_PORT),
            token: Secret(raw.value(Self::TOKEN_KEY).unwrap_or_default().to_owned()),
            hosts: raw.value(Self::HOSTS_KEY).map(parse_hosts).unwrap_or_default(),
        }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        match key {
            Self::HOST_ENABLED_KEY => Some(UiValueKind::Boolean),
            Self::PORT_KEY => Some(UiValueKind::Number),
            Self::BIND_KEY | Self::TOKEN_KEY | Self::HOSTS_KEY => Some(UiValueKind::String),
            _ => None,
        }
    }
}

fn encode_field(text: &str) -> String {
    text.replace('%', "%25").replace(';', "%3B").replace(',', "%2C")
}

fn decode_field(text: &str) -> String {
    text.replace("%2C", ",").replace("%3B", ";").replace("%25", "%")
}

fn valid_field(text: &str) -> bool {
    text.chars().count() <= MAX_FIELD_CHARS && !text.chars().any(char::is_control)
}

/// Parses the stored list; see the module doc for the format.
pub fn parse_hosts(value: &str) -> Vec<SavedHost> {
    let mut hosts: Vec<SavedHost> = Vec::new();
    for entry in value.split(';').filter(|entry| !entry.trim().is_empty()) {
        let fields: Vec<String> = entry.split(',').map(decode_field).collect();
        let [id, label, host, port, token, auto] = fields.as_slice() else { continue };
        let Ok(port) = port.trim().parse::<u16>() else { continue };
        let fields_ok = [id, label, host, token].iter().all(|field| valid_field(field));
        if port == 0
            || id.trim().is_empty()
            || host.trim().is_empty()
            || !fields_ok
            || hosts.iter().any(|saved| saved.id == *id)
            || hosts.len() == MAX_HOSTS
        {
            continue;
        }
        hosts.push(SavedHost {
            id: id.trim().to_owned(),
            label: label.trim().to_owned(),
            host: host.trim().to_owned(),
            port,
            token: Secret(token.trim().to_owned()),
            auto_connect: auto.trim() == "1",
        });
    }
    hosts
}

/// The stored form of `hosts`. Writing an empty list stores `-`, which reads
/// back as no hosts (the settings file drops empty values).
pub fn format_hosts(hosts: &[SavedHost]) -> String {
    if hosts.is_empty() {
        return "-".into();
    }
    hosts
        .iter()
        .map(|host| {
            [
                encode_field(&host.id),
                encode_field(&host.label),
                encode_field(&host.host),
                host.port.to_string(),
                encode_field(&host.token.0),
                if host.auto_connect { "1".into() } else { "0".into() },
            ]
            .join(",")
        })
        .collect::<Vec<_>>()
        .join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(pairs: &[(&str, &str)]) -> RawSettings {
        RawSettings::from_values(pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())))
    }

    fn host(id: &str, label: &str) -> SavedHost {
        SavedHost {
            id: id.into(),
            label: label.into(),
            host: "100.64.0.7".into(),
            port: 38797,
            token: Secret("tok-en_1".into()),
            auto_connect: true,
        }
    }

    #[test]
    fn defaults_are_off_auto_and_the_next_port() {
        let settings = LinkSettings::from_raw(&raw(&[]));
        assert_eq!(settings, LinkSettings::default());
        assert_eq!(settings.port, 38797);
        assert!(!settings.host_enabled);
        assert_eq!(settings.bind, BindChoice::Auto);
    }

    #[test]
    fn reads_every_key() {
        let settings = LinkSettings::from_raw(&raw(&[
            ("ceteris_link_host", "on"),
            ("ceteris_link_bind", "LAN"),
            ("ceteris_link_port", "4000"),
            ("ceteris_link_token", "abc"),
        ]));
        assert!(settings.host_enabled);
        assert_eq!(settings.bind, BindChoice::Lan);
        assert_eq!(settings.port, 4000);
        assert_eq!(settings.token.0, "abc");
    }

    #[test]
    fn a_bad_port_falls_back_to_the_default() {
        for bad in ["0", "70000", "x"] {
            let settings = LinkSettings::from_raw(&raw(&[("ceteris_link_port", bad)]));
            assert_eq!(settings.port, DEFAULT_PORT, "{bad}");
        }
    }

    #[test]
    fn bind_choices_round_trip() {
        for choice in [
            BindChoice::Auto,
            BindChoice::Loopback,
            BindChoice::Lan,
            BindChoice::Address("192.168.1.9".into()),
        ] {
            assert_eq!(BindChoice::parse(&choice.stored()), choice);
        }
    }

    #[test]
    fn saved_hosts_round_trip_with_separators_in_labels() {
        let hosts = vec![host("a", "Work; PC, 100%"), host("b", "Home")];
        let stored = format_hosts(&hosts);
        assert_eq!(parse_hosts(&stored), hosts);
        let settings = LinkSettings::from_raw(&raw(&[("ceteris_link_hosts", &stored)]));
        assert_eq!(settings.hosts, hosts);
    }

    #[test]
    fn an_empty_list_is_stored_as_a_dash() {
        assert_eq!(format_hosts(&[]), "-");
        assert!(parse_hosts("-").is_empty());
    }

    #[test]
    fn malformed_and_duplicate_entries_are_dropped() {
        let parsed = parse_hosts("a,A,h,1,t,1;a,B,h,2,t,0;b,B,,3,t,1;c,C,h,0,t,1;d,D,h,9;e,E,h,5,t\u{7},1");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "a");
    }

    #[test]
    fn tokens_never_print() {
        let settings = LinkSettings { token: Secret("very-secret".into()), hosts: vec![host("a", "A")], ..Default::default() };
        let printed = format!("{settings:?}");
        assert!(!printed.contains("very-secret"));
        assert!(!printed.contains("tok-en_1"));
        assert!(printed.contains("<redacted>"));
    }

    #[test]
    fn every_key_has_a_kind() {
        for key in [
            LinkSettings::HOST_ENABLED_KEY,
            LinkSettings::BIND_KEY,
            LinkSettings::PORT_KEY,
            LinkSettings::TOKEN_KEY,
            LinkSettings::HOSTS_KEY,
        ] {
            assert!(LinkSettings::kind(key).is_some(), "{key}");
        }
    }
}
