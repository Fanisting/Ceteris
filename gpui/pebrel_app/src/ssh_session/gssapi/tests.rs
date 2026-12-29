//! Logins against a real loopback SSH server that behaves like a Kerberos + Duo host. The
//! Kerberos library is a stand-in; no ticket, key or account of the user is touched.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::MethodKind::{self, GssapiWithMic, KeyboardInteractive, PublicKey};
use russh::keys::PublicKey as Key;
use russh::keys::ssh_key::LineEnding;
use russh::server::{self, Auth};

use super::*;
use crate::platform::ssh_agent::test_support::{check, key};
use crate::ssh_profiles::{SshAuthMode, SshProfileAuth};
use crate::ssh_prompt::{PromptKind, PromptResponse};
use crate::ssh_session::route::{ResolvedRoute, RouteTransport};
use crate::ssh_session::{NoopSshEventHost, SshTestRequest, parse_resolved_config};

tokio::task_local! { static KERBEROS: Option<Arc<dyn Kerberos>>; }

pub(super) fn provider() -> Option<Arc<dyn Kerberos>> {
    KERBEROS.try_with(Clone::clone).unwrap_or_default()
}

const DUO: &str = "Duo two-factor login\n\nEnter a passcode or select one of the following \
                   options:\n\n 1. Duo Push to XXX-XXX-0000\n\nPasscode or option (1-1): ";

struct FakeKerberos {
    ticket: Ticket,
    asked: Arc<Mutex<Vec<(String, bool)>>>,
}

impl Kerberos for FakeKerberos {
    fn ticket(&self) -> Ticket {
        self.ticket
    }

    fn context(&self, host: &str, delegate: bool) -> Result<Box<dyn SecurityContext>, String> {
        self.asked.lock().unwrap().push((host.to_owned(), delegate));
        Ok(Box::new(FakeContext { valid: self.ticket == Ticket::Valid, steps: 0 }))
    }
}

struct FakeContext {
    valid: bool,
    steps: usize,
}

impl SecurityContext for FakeContext {
    fn step(&mut self, token: Option<&[u8]>) -> Result<Step, String> {
        if !self.valid {
            return Err("no credentials".into());
        }
        self.steps += 1;
        match (self.steps, token) {
            (1, None) => Ok(Step { token: Some(b"client".to_vec()), established: false }),
            (2, Some(b"server")) => Ok(Step { token: None, established: true }),
            other => Err(format!("unexpected step {other:?}")),
        }
    }

    fn mic(&mut self, data: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(Some([b"mic:", data].concat()))
    }
}

#[derive(Clone, Default)]
struct Options {
    methods: Vec<MethodKind>,
    refuse_ticket: bool,
    key: Option<Key>,
}

#[derive(Clone)]
struct Host {
    options: Options,
    events: Arc<Mutex<Vec<String>>>,
}

impl Host {
    fn note(&self, event: &str) {
        self.events.lock().unwrap().push(event.to_owned());
    }
}

fn then_duo() -> Auth {
    Auth::Reject {
        proceed_with_methods: Some([KeyboardInteractive].as_slice().into()),
        partial_success: true,
    }
}

impl server::Handler for Host {
    type Error = russh::Error;

    async fn auth_gssapi_token(
        &mut self,
        _: &str,
        token: Vec<u8>,
    ) -> Result<Vec<u8>, russh::Error> {
        self.note(&format!("token {}", String::from_utf8_lossy(&token)));
        Ok(b"server".to_vec())
    }

    async fn auth_gssapi_mic(
        &mut self,
        user: &str,
        session_id: Vec<u8>,
        mic: Vec<u8>,
    ) -> Result<Auth, russh::Error> {
        // RFC 4462, section 3.5, written out here so a client mistake cannot cancel itself out.
        let mut signed = b"mic:".to_vec();
        let mut text = |bytes: &[u8]| {
            signed.extend((bytes.len() as u32).to_be_bytes());
            signed.extend(bytes);
        };
        text(&session_id);
        signed.push(50);
        for part in [user, "ssh-connection", "gssapi-with-mic"] {
            signed.extend((part.len() as u32).to_be_bytes());
            signed.extend(part.as_bytes());
        }
        assert!(!session_id.is_empty());
        self.note(if mic == signed { "mic good" } else { "mic bad" });
        Ok(if mic == signed && !self.options.refuse_ticket { then_duo() } else { Auth::reject() })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _: &str,
        _: &str,
        response: Option<server::Response<'a>>,
    ) -> Result<Auth, russh::Error> {
        let Some(response) = response else {
            return Ok(Auth::Partial {
                name: Cow::Borrowed(""),
                instructions: Cow::Borrowed(""),
                prompts: Cow::Owned(vec![(Cow::Borrowed(DUO), true)]),
            });
        };
        let answers: Vec<_> = response.collect();
        let push = answers.len() == 1 && answers[0].as_ref() == b"1";
        self.note(if push { "duo push" } else { "duo wrong" });
        Ok(if push { Auth::Accept } else { Auth::reject() })
    }

    async fn auth_publickey_offered(&mut self, _: &str, key: &Key) -> Result<Auth, russh::Error> {
        self.note("key");
        let known =
            self.options.key.as_ref().is_some_and(|known| known.key_data() == key.key_data());
        Ok(if known { Auth::Accept } else { self.keep_methods() })
    }

    async fn auth_publickey(&mut self, _: &str, _: &Key) -> Result<Auth, russh::Error> {
        Ok(Auth::Accept)
    }

    async fn auth_password(&mut self, _: &str, _: &str) -> Result<Auth, russh::Error> {
        self.note("password");
        Ok(self.keep_methods())
    }
}

impl Host {
    /// Like OpenSSH, a refusal does not shorten the list of methods.
    fn keep_methods(&self) -> Auth {
        Auth::Reject {
            proceed_with_methods: Some(self.options.methods.as_slice().into()),
            partial_success: false,
        }
    }
}

struct Fixture {
    route: ResolvedRoute,
    events: Arc<Mutex<Vec<String>>>,
    asked: Arc<Mutex<Vec<(String, bool)>>>,
    prompts: Arc<Mutex<Vec<String>>>,
    directory: tempfile::TempDir,
    listener: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

impl Fixture {
    /// A host whose SSH config says `GSSAPIAuthentication yes`.
    async fn new(options: Options) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let host_key = key();
        let known_hosts = directory.path().join("known_hosts");
        russh::keys::known_hosts::learn_known_hosts_path(
            "127.0.0.1",
            port,
            host_key.public_key(),
            &known_hosts,
        )
        .unwrap();
        let config = Arc::new(server::Config {
            keys: vec![host_key.as_ref().clone()],
            methods: options.methods.as_slice().into(),
            auth_rejection_time: Duration::ZERO,
            auth_rejection_time_initial: Some(Duration::ZERO),
            ..Default::default()
        });
        let events = Arc::new(Mutex::new(Vec::new()));
        let host = Host { options, events: events.clone() };
        let listener = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (config, host) = (config.clone(), host.clone());
                tokio::spawn(async move {
                    if let Ok(session) = server::run_stream(config, stream, host).await {
                        let _ = session.await;
                    }
                });
            }
        });
        let destination = parse_resolved_config(
            "lab",
            &format!(
                "user student\nhostname 127.0.0.1\nport {port}\ngssapiauthentication yes\n\
                 gssapidelegatecredentials yes\n"
            ),
        )
        .unwrap();
        let route = ResolvedRoute {
            profile: SshProfileAuth {
                destination: "lab".into(),
                auth: SshAuthMode::Auto,
                private_keys: Vec::new(),
                label: None,
                icon: None,
                connection: Default::default(),
                ceteris: Default::default(),
            },
            destination,
            transport: RouteTransport::Direct,
            known_hosts_path: Some(known_hosts),
        };
        Self {
            route,
            events,
            asked: Default::default(),
            prompts: Default::default(),
            directory,
            listener,
        }
    }

    fn write_key(&self, name: &str) -> (PathBuf, Key) {
        let key = key();
        let path = self.directory.path().join(name);
        std::fs::write(&path, key.to_openssh(LineEnding::LF).unwrap().as_bytes()).unwrap();
        (path, key.public_key().clone())
    }

    /// Runs `work` with the given ticket; `answer` replies to every prompt, `None` cancels.
    async fn scoped<T>(
        &self,
        ticket: Option<Ticket>,
        answer: Option<&'static str>,
        work: impl Future<Output = T>,
    ) -> T {
        let kerberos = ticket.map(|ticket| {
            Arc::new(FakeKerberos { ticket, asked: self.asked.clone() }) as Arc<dyn Kerberos>
        });
        let prompts = self.prompts.clone();
        let respond = move |kind: &PromptKind| {
            prompts.lock().unwrap().push(match kind {
                PromptKind::Answer { label } => label.clone(),
                PromptKind::Secret { label, .. } => format!("secret: {label}"),
                PromptKind::HostKey { .. } => "host key".into(),
            });
            answer.map_or(PromptResponse::Cancel, |answer| PromptResponse::Secret {
                value: zeroize::Zeroizing::new(answer.as_bytes().to_vec()),
                save: false,
            })
        };
        KERBEROS.scope(kerberos, crate::ssh_prompt::with_answers(respond, work)).await
    }

    async fn login(
        &self,
        ticket: Option<Ticket>,
        answer: Option<&'static str>,
    ) -> Result<(), String> {
        let connect = crate::ssh_session::authenticated_route(
            &self.route,
            None::<&NoopSshEventHost>,
            false,
            false,
        );
        let acquired =
            self.scoped(ticket, answer, connect).await.map_err(|error| error.to_string())?;
        crate::ssh_session::connection_pool().lock().await.remove(&acquired.key);
        Ok(())
    }

    fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }

    fn prompts(&self) -> Vec<String> {
        self.prompts.lock().unwrap().clone()
    }
}

fn lab() -> Options {
    Options { methods: vec![PublicKey, GssapiWithMic], ..Default::default() }
}

#[test]
fn a_ticket_then_a_duo_answer_logs_in() {
    check(async {
        let fixture = Fixture::new(lab()).await;
        fixture.login(Some(Ticket::Valid), Some("1")).await.unwrap();
        assert_eq!(fixture.events(), ["token client", "mic good", "duo push"]);
        assert_eq!(*fixture.asked.lock().unwrap(), [("127.0.0.1".to_owned(), true)]);
        let prompts = fixture.prompts();
        assert_eq!(prompts.len(), 1);
        assert!(prompts[0].contains("\n 1. Duo Push to XXX-XXX-0000\n"), "{prompts:?}");
    });
}

#[test]
fn a_cancelled_duo_prompt_names_the_second_step() {
    check(async {
        let fixture = Fixture::new(lab()).await;
        let error = fixture.login(Some(Ticket::Valid), None).await.unwrap_err();
        assert!(error.contains("Kerberos") && error.contains("Duo"), "{error}");
        assert_eq!(fixture.prompts().len(), 1);
    });
}

#[test]
fn a_missing_or_expired_ticket_says_how_to_get_one_and_asks_for_no_password() {
    check(async {
        for ticket in [Ticket::Missing, Ticket::Expired] {
            let mut fixture = Fixture::new(lab()).await;
            // What `ssh -G` lists by default; none of these files exist.
            let folder = fixture.directory.path().join(".ssh");
            fixture.route.destination.identity_files = [
                "id_rsa",
                "id_ecdsa",
                "id_ecdsa_sk",
                "id_ed25519",
                "id_ed25519_sk",
                "id_xmss",
                "id_dsa",
            ]
            .iter()
            .map(|name| folder.join(name))
            .collect();
            let error = fixture.login(Some(ticket), Some("1")).await.unwrap_err();
            assert!(error.contains("/usr/bin/kinit student@REALM"), "{error}");
            assert!(!error.contains("MaxAuthTries") && !error.contains("id_rsa"), "{error}");
            assert_eq!(
                crate::ceteris::sftp_policy::classify(&error),
                crate::ceteris::sftp_policy::FailureKind::Auth
            );
            assert!(fixture.events().is_empty(), "the server must see no failed attempt");
            assert!(fixture.prompts().is_empty(), "the server takes no password");
        }
    });
}

#[test]
fn a_refused_ticket_is_reported_as_refused() {
    check(async {
        let fixture = Fixture::new(Options { refuse_ticket: true, ..lab() }).await;
        let error = fixture.login(Some(Ticket::Valid), Some("1")).await.unwrap_err();
        assert_eq!(error, explain(&Problem::Rejected, "student", crate::ssh_session::language()));
    });
}

#[test]
fn a_key_still_logs_in_where_kerberos_is_configured_but_has_no_ticket() {
    check(async {
        let mut options = lab();
        let mut fixture = Fixture::new(options.clone()).await;
        let (path, public) = fixture.write_key("work_key");
        options.key = Some(public);
        let directory = std::mem::replace(&mut fixture.directory, tempfile::tempdir().unwrap());
        let mut fixture = Fixture::new(options).await;
        fixture.route.destination.identity_files = vec![path];
        fixture.login(Some(Ticket::Missing), None).await.unwrap();
        assert_eq!(fixture.events(), ["key"]);
        drop(directory);
    });
}

/// The russh server drops the partial flag after a key, so this checks the login state directly.
#[test]
fn after_a_partial_success_only_the_methods_the_server_named_are_tried() {
    let mut progress = crate::ssh_session::AuthProgress::new(&[]);
    let named = |methods: &[MethodKind], partial_success| AuthResult::Failure {
        remaining_methods: methods.into(),
        partial_success,
    };
    // An ordinary host keeps today's behaviour: every step of the plan runs.
    assert!(!progress.record(&named(&[PublicKey], false)));
    assert!(progress.allows(PublicKey) && progress.allows(MethodKind::Password));
    assert!(!progress.record(&named(&[KeyboardInteractive], true)));
    assert!(progress.allows(KeyboardInteractive));
    assert!(!progress.allows(PublicKey) && !progress.allows(MethodKind::Password));
}

#[test]
fn a_host_without_the_setting_never_touches_kerberos_but_gets_a_hint() {
    check(async {
        let mut fixture = Fixture::new(lab()).await;
        fixture.route.destination.gssapi = GssapiConfig::default();
        let error = fixture.login(Some(Ticket::Valid), None).await.unwrap_err();
        assert!(error.contains("GSSAPIAuthentication yes"), "{error}");
        assert!(fixture.asked.lock().unwrap().is_empty());
    });
}

#[test]
fn a_system_without_kerberos_support_says_so() {
    check(async {
        let fixture = Fixture::new(lab()).await;
        let error = fixture.login(None, Some("1")).await.unwrap_err();
        assert_eq!(
            error,
            explain(&Problem::Unsupported, "student", crate::ssh_session::language())
        );
    });
}

#[test]
fn only_keys_that_reached_the_server_are_counted() {
    check(async {
        let folder = Fixture::new(lab()).await;
        let mut fixture =
            Fixture::new(Options { methods: vec![PublicKey], ..Default::default() }).await;
        fixture.route.destination.gssapi = GssapiConfig::default();
        let missing = folder.directory.path().join(".ssh").join("id_rsa");
        let keys = ["a", "b", "c"].map(|name| folder.write_key(name).0);
        fixture.route.destination.identity_files = [vec![missing], keys.to_vec()].concat();
        let error = fixture.login(None, None).await.unwrap_err();
        assert_eq!(fixture.events(), ["key", "key", "key"]);
        assert!(error.contains(" 3 ") && !error.contains("id_rsa"), "{error}");
    });
}

#[test]
fn the_unattended_connection_test_reaches_duo_without_a_prompt() {
    check(async {
        let fixture = Fixture::new(lab()).await;
        let request = SshTestRequest {
            request_id: 1,
            destination: "lab".into(),
            auth: SshAuthMode::Auto,
            private_keys: Vec::new(),
            password: None,
            connection: Default::default(),
            proxy_password: None,
        };
        let connect = crate::ssh_session::test_connect(&fixture.route, &request);
        let error = fixture.scoped(Some(Ticket::Valid), Some("1"), connect).await.unwrap_err();
        assert!(error.to_string().contains("MFA"), "{error}");
        assert_eq!(fixture.events(), ["token client", "mic good"]);
        assert!(fixture.prompts().is_empty());
    });
}

#[test]
fn the_resolved_config_turns_kerberos_on() {
    let read = |text: &str| parse_resolved_config("lab", text).unwrap().gssapi;
    let base = "user u\nhostname h\n";
    assert_eq!(read(base), GssapiConfig::default());
    assert_eq!(
        read(&format!("{base}gssapiauthentication yes\ngssapidelegatecredentials no\n")),
        GssapiConfig { enabled: true, delegate: false }
    );
}
