//! The Link client: one connection to one saved host, kept alive with
//! heartbeats and reconnected with backoff (ADR-050).
//!
//! A [`Connection`] owns a session thread that connects, runs the handshake,
//! reads messages, and on any drop waits and tries again until it is closed.
//! Pane output never goes through the UI thread: each remote pane registers a
//! [`PaneSink`] (in the app, a terminal fed like a serial port) and the reader
//! thread calls it directly. Everything else (state, tabs, command results) is
//! reported through the `on_event` callback.
//!
//! Resume: for every subscribed pane the client remembers the byte offset it
//! has delivered. After a reconnect it attaches again with that offset; the
//! host replays what is missing from its ring, or sends a screen when the gap
//! is too large. Overlapping output is cut by offset, so nothing prints twice.
//!
//! Do not keep UI state here; `gpui_shell/ceteris/link*.rs` owns views.

use std::collections::HashMap;
use std::io;
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::Value;
use zeroize::Zeroizing;

use super::handshake::{self, LinkFailure, SecureReader, SecureWriter};
use super::liveness::{self, HEARTBEAT_INTERVAL_MS, Liveness};
use super::output_stats::{OutputStats, PaneTraffic};
use super::message::{Bytes, FEATURE_DEFLATE, FEATURE_PASTE_IMAGE, FEATURES, LinkTab, Message};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);

/// Receives one remote pane's stream on the client's reader thread.
pub(crate) trait PaneSink: Send + Sync {
    /// The pane (re)attached. With `screen`, reset the terminal to `cols` x
    /// `rows` and feed it; without, output continues where it stopped.
    fn attached(&self, screen: Option<&[u8]>, cols: u16, rows: u16);
    fn output(&self, bytes: &[u8]);
    /// The host PTY changed size.
    fn size(&self, cols: u16, rows: u16);
    /// The pane closed on the host.
    fn gone(&self);
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ClientState {
    Connecting { attempt: u32 },
    Connected { host_name: String, version: String },
    /// Waiting `delay_ms` before the next attempt after `error`.
    Retrying { attempt: u32, delay_ms: u64, error: String },
    /// A failure retrying cannot fix (wrong token, other app, refused).
    Failed { error: String },
    Closed,
}

#[derive(Clone, Debug)]
pub(crate) enum ClientEvent {
    State(ClientState),
    /// Link slow (ADR-050): the hint toggled.
    Laggy(bool),
    Tabs(Vec<LinkTab>),
    /// A heartbeat round trip, in milliseconds.
    RoundTrip(u64),
}

pub(crate) struct ClientOptions {
    /// `host:port`.
    pub address: String,
    pub token: String,
    pub name: String,
    pub version: String,
    pub client_id: String,
}

enum Out {
    Send(Message),
    /// Input counts for the "Link slow" timer.
    Input(Message),
}

struct PaneEntry {
    sink: Arc<dyn PaneSink>,
    /// Offset delivered to the sink; `None` until the first `attached`.
    delivered: Option<u64>,
}

struct Shared {
    options: ClientOptions,
    token: Zeroizing<String>,
    on_event: Box<dyn Fn(ClientEvent) + Send + Sync>,
    closed: AtomicBool,
    panes: Mutex<HashMap<u64, PaneEntry>>,
    /// The live session's outbox; `None` while disconnected.
    outbox: Mutex<Option<Sender<Out>>>,
    /// The live socket, so `close` can unblock the reader.
    socket: Mutex<Option<TcpStream>>,
    next_command: AtomicU64,
    commands: Mutex<HashMap<u64, Sender<Result<Value, String>>>>,
    /// Pong waiters of the connection test, by ping `t`.
    pings: Mutex<HashMap<u64, Sender<Instant>>>,
    probes: Mutex<HashMap<u64, Sender<(u64, Instant)>>>,
    /// Features the host declared in its last `auth-ok`.
    host_features: Mutex<Vec<String>>,
    stats: Mutex<OutputStats>,
}

impl Shared {
    fn emit(&self, event: ClientEvent) {
        if !self.closed.load(Ordering::Acquire) {
            (self.on_event)(event);
        }
    }

    fn send(&self, out: Out) -> bool {
        self.outbox
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .is_some_and(|outbox| outbox.send(out).is_ok())
    }
}

/// A connection to one host. Dropping it closes it.
pub(crate) struct Connection {
    shared: Arc<Shared>,
}

impl Connection {
    /// Starts connecting at once and keeps the connection up until dropped.
    pub(crate) fn open(
        options: ClientOptions,
        on_event: Box<dyn Fn(ClientEvent) + Send + Sync>,
    ) -> io::Result<Self> {
        let token = Zeroizing::new(options.token.clone());
        let shared = Arc::new(Shared {
            options: ClientOptions { token: String::new(), ..options },
            token,
            on_event,
            closed: AtomicBool::new(false),
            panes: Mutex::new(HashMap::new()),
            outbox: Mutex::new(None),
            socket: Mutex::new(None),
            next_command: AtomicU64::new(1),
            commands: Mutex::new(HashMap::new()),
            pings: Mutex::new(HashMap::new()),
            probes: Mutex::new(HashMap::new()),
            host_features: Mutex::new(Vec::new()),
            stats: Mutex::new(OutputStats::default()),
        });
        let session = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("ceteris-link-client".into())
            .spawn(move || run(session))?;
        Ok(Self { shared })
    }

    /// Streams a pane into `sink`. Attaches now when connected, and again
    /// after every reconnect.
    pub(crate) fn subscribe(&self, pane: u64, sink: Arc<dyn PaneSink>) {
        self.shared
            .panes
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(pane, PaneEntry { sink, delivered: None });
        self.shared.send(Out::Send(Message::Attach { pane, after: None }));
    }

    /// Stops streaming `pane`, unless another sink took it over since (a
    /// mirrored tab rebuilt with the same pane).
    pub(crate) fn unsubscribe(&self, pane: u64, sink: &Arc<dyn PaneSink>) {
        let mut panes = self.shared.panes.lock().unwrap_or_else(|p| p.into_inner());
        if !panes.get(&pane).is_some_and(|entry| Arc::ptr_eq(&entry.sink, sink)) {
            return;
        }
        panes.remove(&pane);
        drop(panes);
        self.shared.send(Out::Send(Message::Detach { pane }));
    }

    /// Sends keys to a remote pane; false when not connected (the caller
    /// keeps or reports the keys).
    pub(crate) fn input(&self, pane: u64, bytes: Vec<u8>) -> bool {
        self.shared.send(Out::Input(Message::Input { pane, data: Bytes(bytes) }))
    }

    pub(crate) fn resize(&self, pane: u64, cols: u16, rows: u16) -> bool {
        self.shared.send(Out::Send(Message::Resize { pane, cols, rows }))
    }

    /// Runs a host Runtime API call; the receiver gets the result or an error
    /// (also when the connection drops or 30 s pass).
    pub(crate) fn command(&self, method: &str, params: Value) -> Receiver<Result<Value, String>> {
        self.request(method, |id| Message::Command { id, method: method.to_owned(), params })
    }

    /// Sends an image pasted into host pane `pane`; the receiver gets the
    /// path the host saved it under, to type into the pane.
    pub(crate) fn paste_image(&self, pane: u64, image: &[u8], extension: &str) -> Receiver<Result<Value, String>> {
        if !self.host_has(FEATURE_PASTE_IMAGE) {
            let (reply, receiver) = mpsc::channel();
            let _ = reply.send(Err(
                "the host does not take pasted images; update Ceteris on the host".into()
            ));
            return receiver;
        }
        let image = base64::engine::general_purpose::STANDARD.encode(image);
        self.request("paste image", |id| Message::PasteImage {
            id,
            pane,
            image,
            extension: extension.to_owned(),
        })
    }

    /// Sends a message that the host answers with a `command-result`.
    fn request(&self, method: &str, message: impl FnOnce(u64) -> Message) -> Receiver<Result<Value, String>> {
        let (reply, receiver) = mpsc::channel();
        let id = self.shared.next_command.fetch_add(1, Ordering::Relaxed);
        self.shared.commands.lock().unwrap_or_else(|p| p.into_inner()).insert(id, reply.clone());
        let message = message(id);
        if !self.shared.send(Out::Send(message)) {
            self.shared.commands.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
            let _ = reply.send(Err(format!("{method}: not connected to the host")));
            return receiver;
        }
        let shared = Arc::clone(&self.shared);
        let method = method.to_owned();
        let _ = std::thread::Builder::new().name("ceteris-link-command-timeout".into()).spawn(
            move || {
                std::thread::sleep(COMMAND_TIMEOUT);
                if let Some(reply) = shared.commands.lock().unwrap_or_else(|p| p.into_inner()).remove(&id) {
                    let _ = reply.send(Err(format!("{method}: the host did not answer in 30 s")));
                }
            },
        );
        receiver
    }

    /// Whether the host declared `feature` when this connection last came up.
    pub(crate) fn host_has(&self, feature: &str) -> bool {
        self.shared.host_features.lock().unwrap_or_else(|p| p.into_inner()).iter().any(|f| f == feature)
    }

    /// Remote panes with the most output in the last five minutes.
    pub(crate) fn busiest(&self, limit: usize) -> Vec<PaneTraffic> {
        self.shared.stats.lock().unwrap_or_else(|p| p.into_inner()).busiest(now_ms(), limit)
    }

    /// One ping for the connection test; the receiver gets the pong's arrival.
    pub(crate) fn ping(&self, t: u64) -> Option<Receiver<Instant>> {
        let (reply, receiver) = mpsc::channel();
        self.shared.pings.lock().unwrap_or_else(|p| p.into_inner()).insert(t, reply);
        self.shared.send(Out::Send(Message::Ping { t })).then_some(receiver)
    }

    /// Download probe: the receiver gets (chars received, end time).
    pub(crate) fn probe_download(&self, id: u64, bytes: u32) -> Option<Receiver<(u64, Instant)>> {
        let (reply, receiver) = mpsc::channel();
        self.shared.probes.lock().unwrap_or_else(|p| p.into_inner()).insert(id, reply);
        self.shared.send(Out::Send(Message::Probe { id, bytes })).then_some(receiver)
    }

    /// Upload probe: sends `chunks` of data; the receiver gets the host's ack.
    pub(crate) fn probe_upload(&self, id: u64, chunks: Vec<String>) -> Option<Receiver<(u64, Instant)>> {
        let (reply, receiver) = mpsc::channel();
        self.shared.probes.lock().unwrap_or_else(|p| p.into_inner()).insert(id, reply);
        let mut sent = 0u64;
        for data in chunks {
            sent += data.len() as u64;
            if !self.shared.send(Out::Send(Message::ProbeData { id, data })) {
                return None;
            }
        }
        self.shared.send(Out::Send(Message::ProbeEnd { id, chars: sent })).then_some(receiver)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let shared = &self.shared;
        shared.send(Out::Send(Message::Bye { reason: Some("closed".into()) }));
        shared.closed.store(true, Ordering::Release);
        if let Some(socket) = shared.socket.lock().unwrap_or_else(|p| p.into_inner()).take() {
            // Give the bye a moment to leave before cutting the socket.
            std::thread::sleep(Duration::from_millis(20));
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

fn random_unit() -> f64 {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map(|()| (u64::from_le_bytes(bytes) >> 11) as f64 / (1u64 << 53) as f64).unwrap_or(0.5)
}

/// Fatal failures are not retried: retrying cannot change the answer.
fn fatal(failure: &LinkFailure) -> bool {
    matches!(
        failure,
        LinkFailure::Token | LinkFailure::ElectronPeer | LinkFailure::Version { .. } | LinkFailure::Refused { .. }
    )
}

fn run(shared: Arc<Shared>) {
    let mut attempt = 0u32;
    while !shared.closed.load(Ordering::Acquire) {
        shared.emit(ClientEvent::State(ClientState::Connecting { attempt }));
        let mut connected = false;
        let failure = match session(&shared, &mut connected) {
            Ok(()) => None,
            Err(failure) => Some(failure),
        };
        *shared.outbox.lock().unwrap_or_else(|p| p.into_inner()) = None;
        shared.socket.lock().unwrap_or_else(|p| p.into_inner()).take();
        for (_, reply) in shared.commands.lock().unwrap_or_else(|p| p.into_inner()).drain() {
            let _ = reply.send(Err("the connection to the host dropped".into()));
        }
        if shared.closed.load(Ordering::Acquire) {
            break;
        }
        match failure {
            Some(failure) if fatal(&failure) => {
                log::warn!("link client {}: {failure}", shared.options.address);
                shared.emit(ClientEvent::State(ClientState::Failed { error: failure.to_string() }));
                return;
            },
            failure => {
                let error = failure.map_or_else(|| "the host closed the connection".to_owned(), |f| f.to_string());
                if connected {
                    // A session that got through starts the backoff over.
                    attempt = 0;
                }
                let delay_ms = liveness::reconnect_delay_ms(attempt, random_unit());
                log::info!("link client {}: {error}; retry in {delay_ms} ms", shared.options.address);
                shared.emit(ClientEvent::State(ClientState::Retrying { attempt, delay_ms, error }));
                let until = Instant::now() + Duration::from_millis(delay_ms);
                while Instant::now() < until && !shared.closed.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                attempt = attempt.saturating_add(1);
            },
        }
    }
    shared.emit(ClientEvent::State(ClientState::Closed));
}

fn connect(address: &str) -> io::Result<TcpStream> {
    let mut last = None;
    for addr in address.to_socket_addrs()? {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(error) => last = Some(error),
        }
    }
    Err(last.unwrap_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{address} resolves to no address"))))
}

/// One connected session; returns when it drops.
fn session(shared: &Arc<Shared>, connected: &mut bool) -> Result<(), LinkFailure> {
    let mut stream = connect(&shared.options.address)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let auth = Message::Auth {
        name: shared.options.name.clone(),
        version: shared.options.version.clone(),
        client_id: shared.options.client_id.clone(),
        features: FEATURES.iter().map(|f| (*f).to_owned()).collect(),
    };
    let established = handshake::client(&mut stream, &shared.token, &auth)?;
    let Message::AuthOk { host_name, version, features } = established.peer else {
        unreachable!("handshake::client returns only auth-ok")
    };
    stream.set_read_timeout(None)?;
    let deflate = features.iter().any(|f| f == FEATURE_DEFLATE);
    *shared.host_features.lock().unwrap_or_else(|p| p.into_inner()) = features;
    let mut writer = SecureWriter::new(stream.try_clone()?, established.send, deflate);
    let mut reader = SecureReader::new(io::BufReader::new(stream.try_clone()?), established.receive);
    *shared.socket.lock().unwrap_or_else(|p| p.into_inner()) = Some(stream.try_clone()?);
    let liveness = Arc::new(Mutex::new(Liveness::new(now_ms())));
    let (outbox, inbox) = mpsc::channel::<Out>();
    // Re-attach every pane before anything else goes out.
    {
        let panes = shared.panes.lock().unwrap_or_else(|p| p.into_inner());
        for (pane, entry) in panes.iter() {
            writer.send(&Message::Attach { pane: *pane, after: entry.delivered })?;
        }
        *shared.outbox.lock().unwrap_or_else(|p| p.into_inner()) = Some(outbox);
    }
    *connected = true;
    shared.emit(ClientEvent::State(ClientState::Connected { host_name, version }));
    let writer_shared = Arc::clone(shared);
    let writer_liveness = Arc::clone(&liveness);
    let writer_stream = stream.try_clone()?;
    let writer_thread = std::thread::Builder::new()
        .name("ceteris-link-client-writer".into())
        .spawn(move || write_loop(&mut writer, inbox, &writer_shared, &writer_liveness, writer_stream))?;
    let result = read_loop(&mut reader, shared, &liveness);
    let _ = stream.shutdown(Shutdown::Both);
    *shared.outbox.lock().unwrap_or_else(|p| p.into_inner()) = None;
    let _ = writer_thread.join();
    result
}

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// `CETERIS_LINK_DELAY_MS`: extra latency on everything this client sends,
/// to try type ahead and the slow hints on a fast network. Testing only.
fn test_delay() -> Option<Duration> {
    static DELAY: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
    *DELAY.get_or_init(|| {
        let ms = std::env::var("CETERIS_LINK_DELAY_MS").ok()?.parse::<u64>().ok().filter(|ms| *ms > 0)?;
        log::warn!("link client: CETERIS_LINK_DELAY_MS adds {ms} ms to every message sent");
        Some(Duration::from_millis(ms))
    })
}

fn write_loop(
    writer: &mut SecureWriter<TcpStream>,
    inbox: Receiver<Out>,
    shared: &Shared,
    liveness: &Mutex<Liveness>,
    stream: TcpStream,
) {
    let mut next_ping = now_ms() + HEARTBEAT_INTERVAL_MS;
    let mut laggy = false;
    loop {
        let now = now_ms();
        let check_at = liveness.lock().unwrap_or_else(|p| p.into_inner()).next_check_at(now);
        let wait = next_ping.min(check_at).saturating_sub(now).clamp(10, 1_000);
        let item = inbox.recv_timeout(Duration::from_millis(wait));
        if let (Ok(_), Some(delay)) = (&item, test_delay()) {
            std::thread::sleep(delay);
        }
        let now = now_ms();
        let sent = match item {
            Ok(Out::Send(message)) => writer.send(&message),
            Ok(Out::Input(message)) => {
                liveness.lock().unwrap_or_else(|p| p.into_inner()).note_input_sent(now);
                writer.send(&message)
            },
            Err(RecvTimeoutError::Timeout) => Ok(0),
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if let Err(error) = sent {
            log::info!("link client {}: write failed: {error}", shared.options.address);
            break;
        }
        if now >= next_ping {
            liveness.lock().unwrap_or_else(|p| p.into_inner()).note_ping_sent(now);
            if let Some(delay) = test_delay() {
                std::thread::sleep(delay);
            }
            if writer.send(&Message::Ping { t: now }).is_err() {
                break;
            }
            next_ping = now + HEARTBEAT_INTERVAL_MS;
        }
        let verdict = liveness.lock().unwrap_or_else(|p| p.into_inner()).verdict(now);
        if verdict.laggy != laggy {
            laggy = verdict.laggy;
            shared.emit(ClientEvent::Laggy(laggy));
        }
        if verdict.dead {
            log::info!("link client {}: no reply for 15 s; reconnecting", shared.options.address);
            break;
        }
    }
    if laggy {
        shared.emit(ClientEvent::Laggy(false));
    }
    let _ = stream.shutdown(Shutdown::Both);
}

fn read_loop(
    reader: &mut SecureReader<io::BufReader<TcpStream>>,
    shared: &Shared,
    liveness: &Mutex<Liveness>,
) -> Result<(), LinkFailure> {
    loop {
        let Some((message, _)) = reader.recv()? else { return Ok(()) };
        let now = now_ms();
        liveness.lock().unwrap_or_else(|p| p.into_inner()).note_inbound(now);
        match message {
            Message::Pong { t } => {
                if let Some(waiter) = shared.pings.lock().unwrap_or_else(|p| p.into_inner()).remove(&t) {
                    let _ = waiter.send(Instant::now());
                } else {
                    shared.emit(ClientEvent::RoundTrip(now.saturating_sub(t)));
                }
            },
            Message::Ping { t } => {
                shared.send(Out::Send(Message::Pong { t }));
            },
            Message::Tabs { tabs, .. } => shared.emit(ClientEvent::Tabs(tabs)),
            Message::Attached { pane, seq, screen, cols, rows } => {
                let mut panes = shared.panes.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(entry) = panes.get_mut(&pane) {
                    if screen.is_some() && entry.delivered.is_some() {
                        shared.stats.lock().unwrap_or_else(|p| p.into_inner()).note_replay(pane, now);
                    }
                    entry.sink.attached(screen.as_ref().map(|s| s.0.as_slice()), cols, rows);
                    entry.delivered = Some(seq);
                }
            },
            Message::Output { pane, seq, data } => {
                let mut panes = shared.panes.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(entry) = panes.get_mut(&pane) {
                    let Some(delivered) = entry.delivered else { continue };
                    let start = seq.saturating_sub(data.0.len() as u64);
                    if seq <= delivered {
                        continue;
                    }
                    let skip = delivered.saturating_sub(start) as usize;
                    if start > delivered {
                        log::warn!(
                            "link client: pane {pane} output jumps from {delivered} to {start}; \
                             asking for a fresh screen"
                        );
                        entry.delivered = None;
                        shared.stats.lock().unwrap_or_else(|p| p.into_inner()).note_replay(pane, now);
                        shared.send(Out::Send(Message::Attach { pane, after: None }));
                        continue;
                    }
                    entry.sink.output(&data.0[skip..]);
                    entry.delivered = Some(seq);
                    shared.stats.lock().unwrap_or_else(|p| p.into_inner()).note_output(pane, &data.0[skip..], now);
                }
            },
            Message::PaneSize { pane, cols, rows } => {
                if let Some(entry) = shared.panes.lock().unwrap_or_else(|p| p.into_inner()).get(&pane) {
                    entry.sink.size(cols, rows);
                }
            },
            Message::PaneGone { pane } => {
                if let Some(entry) = shared.panes.lock().unwrap_or_else(|p| p.into_inner()).remove(&pane) {
                    entry.sink.gone();
                }
                shared.stats.lock().unwrap_or_else(|p| p.into_inner()).forget(pane);
            },
            Message::CommandResult { id, ok, result, error } => {
                if let Some(reply) = shared.commands.lock().unwrap_or_else(|p| p.into_inner()).remove(&id) {
                    let outcome = if ok {
                        Ok(result.unwrap_or(Value::Null))
                    } else {
                        Err(error.unwrap_or_else(|| "the host reported an error".into()))
                    };
                    let _ = reply.send(outcome);
                }
            },
            Message::ProbeEnd { id, chars } | Message::ProbeAck { id, chars } => {
                if let Some(reply) = shared.probes.lock().unwrap_or_else(|p| p.into_inner()).remove(&id) {
                    let _ = reply.send((chars, Instant::now()));
                }
            },
            Message::ProbeData { .. } | Message::Unknown => {},
            Message::Bye { reason } => {
                log::info!("link client {}: host said bye ({reason:?})", shared.options.address);
                return Ok(());
            },
            other => {
                return Err(LinkFailure::Protocol(format!("the host sent a client message: {other:?}")));
            },
        }
    }
}

#[cfg(test)]
mod tests;
