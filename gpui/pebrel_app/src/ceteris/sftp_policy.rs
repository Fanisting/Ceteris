//! When Ceteris may contact an SSH server for file work (remote file tree
//! reads, viewer reads and refresh, the folder picker, image paste). Port of
//! the failure cache and idle rules of the Electron `sftp-client.ts` (ch. 14.9,
//! ADR-017).
//!
//! Key design:
//! - A failed connection is remembered per server. Failures only the user can
//!   fix (sign in refused, host key, no SFTP subsystem, a sign in a background
//!   check could not ask for) never retry on their own: a poll that retried
//!   them would lock the account through fail2ban or push Duo again and
//!   again. Only a user action (open the folder, press retry, click a file,
//!   open the picker) passes the cache. Network failures retry after 30 s.
//! - One SFTP channel per server is kept for file work and dropped after
//!   5 minutes without use. The SSH connection under it stays in Pebrel's
//!   pool, so reopening never asks for a password or Duo again.
//!
//! Do not hold sessions here (that is `gpui_shell/ceteris/remote_files_access.rs`);
//! this module is pure policy with the clock passed in, so it is unit tested.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Ceteris keeps the remote file tree read only (red line, ch. 14.6): no
/// upload, drag upload, remote copy or delete. Pebrel's transfer UI stays in
/// the code behind this switch; only image paste writes, through
/// `remote_access`.
pub(crate) const REMOTE_TREE_WRITES: bool = false;

pub(crate) const NETWORK_RETRY: Duration = Duration::from_secs(30);
pub(crate) const SFTP_IDLE: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureKind {
    Auth,
    HostKey,
    MissingSubsystem,
    LoginRequired,
    Network,
}

impl FailureKind {
    /// Whether only a user action may try again.
    pub(crate) fn needs_user(self) -> bool {
        !matches!(self, Self::Network)
    }
}

/// Sorts a connection error (as rendered by `ssh_session`) into a kind.
pub(crate) fn classify(error: &str) -> FailureKind {
    let lower = error.to_lowercase();
    if crate::ssh_prompt::is_login_required(error) {
        FailureKind::LoginRequired
    } else if lower.contains("sftp subsystem") {
        FailureKind::MissingSubsystem
    } else if lower.contains("host key")
        || lower.contains("server key")
        || lower.contains("known_hosts")
    {
        FailureKind::HostKey
    } else if error.contains("认证")
        || error.contains("私钥")
        || ["authentication", "private key", "kerberos"].iter().any(|word| lower.contains(word))
    {
        FailureKind::Auth
    } else {
        FailureKind::Network
    }
}

/// Why a request should be refused without contacting the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Blocked {
    pub kind: FailureKind,
    pub error: String,
}

/// Who asks: a user action, or a background check (poll, refresh).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asker {
    User,
    Background,
}

#[derive(Default)]
pub(crate) struct FailureCache {
    failures: HashMap<String, (FailureKind, String, Instant)>,
}

impl FailureCache {
    /// Checks `server` before connecting. A user action clears the entry and
    /// proceeds; background work waits for the user or the network retry.
    pub(crate) fn admit(
        &mut self,
        server: &str,
        asker: Asker,
        now: Instant,
    ) -> Result<(), Blocked> {
        let Some((kind, error, at)) = self.failures.get(server) else { return Ok(()) };
        let expired = !kind.needs_user() && now.duration_since(*at) >= NETWORK_RETRY;
        if asker == Asker::User || expired {
            self.failures.remove(server);
            return Ok(());
        }
        Err(Blocked { kind: *kind, error: error.clone() })
    }

    pub(crate) fn record(&mut self, server: &str, error: &str, now: Instant) -> FailureKind {
        let kind = classify(error);
        self.failures.insert(server.to_owned(), (kind, error.to_owned(), now));
        kind
    }

    pub(crate) fn succeeded(&mut self, server: &str) {
        self.failures.remove(server);
    }
}

/// Last use of each server's SFTP channel, for the idle close.
#[derive(Default)]
pub(crate) struct IdleClock {
    used: HashMap<String, Instant>,
}

impl IdleClock {
    pub(crate) fn touch(&mut self, server: &str, now: Instant) {
        self.used.insert(server.to_owned(), now);
    }

    /// Servers idle for [`SFTP_IDLE`]; they are forgotten here.
    pub(crate) fn expired(&mut self, now: Instant) -> Vec<String> {
        let gone: Vec<String> = self
            .used
            .iter()
            .filter(|(_, at)| now.duration_since(**at) >= SFTP_IDLE)
            .map(|(server, _)| server.clone())
            .collect();
        for server in &gone {
            self.used.remove(server);
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_sort_into_kinds() {
        assert_eq!(classify("服务器拒绝了所有可用的 SSH 认证方式"), FailureKind::Auth);
        assert_eq!(
            classify("SSH server rejected the SFTP subsystem"),
            FailureKind::MissingSubsystem
        );
        assert_eq!(classify("The host key changed at line 3"), FailureKind::HostKey);
        assert_eq!(classify(crate::ssh_prompt::LOGIN_REQUIRED), FailureKind::LoginRequired);
        assert_eq!(classify("connection timed out"), FailureKind::Network);
    }

    #[test]
    fn user_fixable_failures_wait_for_the_user() {
        let start = Instant::now();
        let mut cache = FailureCache::default();
        cache.record("box", "服务器拒绝了密码认证", start);
        let later = start + Duration::from_secs(3600);
        assert_eq!(
            cache.admit("box", Asker::Background, later).unwrap_err().kind,
            FailureKind::Auth
        );
        assert!(cache.admit("box", Asker::User, later).is_ok());
        assert!(cache.admit("box", Asker::Background, later).is_ok());
        assert!(cache.admit("other", Asker::Background, later).is_ok());
    }

    #[test]
    fn network_failures_retry_after_thirty_seconds() {
        let start = Instant::now();
        let mut cache = FailureCache::default();
        cache.record("box", "connection reset", start);
        assert!(cache.admit("box", Asker::Background, start + Duration::from_secs(29)).is_err());
        assert!(cache.admit("box", Asker::Background, start + NETWORK_RETRY).is_ok());
        cache.record("box", "connection reset", start);
        cache.succeeded("box");
        assert!(cache.admit("box", Asker::Background, start).is_ok());
    }

    #[test]
    fn channels_close_after_five_idle_minutes() {
        let start = Instant::now();
        let mut clock = IdleClock::default();
        clock.touch("a", start);
        clock.touch("b", start + Duration::from_secs(120));
        assert!(clock.expired(start + Duration::from_secs(299)).is_empty());
        assert_eq!(clock.expired(start + SFTP_IDLE), vec!["a".to_owned()]);
        assert!(clock.expired(start + SFTP_IDLE).is_empty());
        assert_eq!(
            clock.expired(start + SFTP_IDLE + Duration::from_secs(120)),
            vec!["b".to_owned()]
        );
    }
}
