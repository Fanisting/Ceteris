//! The Link host: accepts clients, shows them this machine's tabs, streams
//! the panes they attach, and runs their tab commands.
//!
//! Threads per client: the accepting thread becomes the reader (handshake,
//! then one message at a time), and a writer thread owns the socket's sending
//! half and an outbox. Everything the client receives goes through the
//! writer, in order. Output is pulled from each pane's ring by the writer
//! (`panes.rs`), so a slow client blocks only its own writer: the ring keeps
//! the newest output, and when the client falls more than a ring behind it
//! gets a fresh screen instead of the backlog (output flow control, ADR-051).
//!
//! The tab list comes from a [`TabsBoard`]; in the app it follows Runtime API
//! snapshots (`RuntimeFeed`), in tests it is set by hand. Commands go through
//! a [`CommandRunner`]; in the app that is the Runtime API, with the method
//! allowlist in [`ALLOWED_COMMANDS`].
//!
//! Do not touch GPUI or workspace state here. Never log the token or pane
//! bytes.

use std::collections::HashMap;
use std::io;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use base64::Engine as _;
use serde_json::Value;
use zeroize::Zeroizing;

use super::handshake::{self, LinkFailure, SecureReader, SecureWriter};
use super::liveness::DEAD_AFTER_MS;
use super::message::{Bytes, FEATURE_DEFLATE, FEATURES, LinkTab, Message};
use super::panes::{self, LocalPane};
use super::MAX_CLIENTS;

/// Runtime API methods a client may call on the host.
pub(crate) const ALLOWED_COMMANDS: &[&str] =
    &["tab.new", "tab.close", "tab.rename", "pane.split", "pane.close", "pane.zoom"];

/// Output is sent in pieces of at most this many bytes, so one busy pane
/// cannot hold the socket for long.
const OUTPUT_CHUNK: usize = 256 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const PROBE_MAX_BYTES: u32 = 4 * 1024 * 1024;
const PROBE_CHUNK: usize = 48 * 1024;

/// Runs one allowed Runtime API call; errors are shown to the client user.
pub(crate) type CommandRunner = Arc<dyn Fn(&str, Value) -> Result<Value, String> + Send + Sync>;

/// Saves an image a client pasted into a pane (pane, bytes, extension) and
/// calls back with the path to type; in the app the pane's view stages it as
/// it would its own paste (`terminal/view/image_paste/ceteris_link.rs`).
pub(crate) type ImageStager =
    Arc<dyn Fn(u64, Vec<u8>, String, Box<dyn FnOnce(Result<String, String>) + Send>) + Send + Sync>;

/// The tabs this host shares, with every connection that wants changes.
#[derive(Default)]
pub(crate) struct TabsBoard {
    state: Mutex<(u64, Vec<LinkTab>)>,
    listeners: Mutex<Vec<(u64, Sender<Outgoing>)>>,
}

impl TabsBoard {
    /// Replaces the tab list; connections hear about it only when it changed.
    pub(crate) fn update(&self, tabs: Vec<LinkTab>) {
        {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if state.1 == tabs {
                return;
            }
            state.0 += 1;
            state.1 = tabs;
        }
        for (_, listener) in self.listeners.lock().unwrap_or_else(|p| p.into_inner()).iter() {
            let _ = listener.send(Outgoing::Tabs);
        }
    }

    fn current(&self) -> (u64, Vec<LinkTab>) {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn listen(&self, connection: u64, sender: Sender<Outgoing>) {
        self.listeners.lock().unwrap_or_else(|p| p.into_inner()).push((connection, sender));
    }

    fn forget(&self, connection: u64) {
        self.listeners.lock().unwrap_or_else(|p| p.into_inner()).retain(|(id, _)| *id != connection);
    }
}

/// A connected client, as the settings page lists it.
#[derive(Clone, Debug)]
pub(crate) struct ClientInfo {
    pub id: u64,
    pub name: String,
    pub version: String,
    pub address: SocketAddr,
    pub since: SystemTime,
}

pub(crate) struct HostOptions {
    pub bind: SocketAddr,
    pub token: String,
    pub host_name: String,
    pub version: String,
}

/// Work for a connection's writer thread.
pub(crate) enum Outgoing {
    Send(Message),
    /// The pane printed; pull from its ring.
    Wake(u64),
    Tabs,
    Attach { pane: u64, after: Option<u64> },
    Detach(u64),
    Probe { id: u64, bytes: u32 },
    /// Send `bye` if given, then close the connection.
    Close(Option<String>),
}

struct Slot {
    info: ClientInfo,
    outbox: Sender<Outgoing>,
    stream: TcpStream,
}

struct Shared {
    token: Zeroizing<String>,
    host_name: String,
    version: String,
    stop: AtomicBool,
    clients: Mutex<Vec<Slot>>,
    board: Arc<TabsBoard>,
    commands: CommandRunner,
    images: ImageStager,
    on_change: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn clients(&self) -> std::sync::MutexGuard<'_, Vec<Slot>> {
        self.clients.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// A running host. Dropping it stops it.
pub(crate) struct Host {
    address: SocketAddr,
    shared: Arc<Shared>,
    accept: Option<JoinHandle<()>>,
}

impl Host {
    /// Binds and starts accepting. `on_change` runs (on a host thread) when a
    /// client comes or goes.
    pub(crate) fn start(
        options: HostOptions,
        board: Arc<TabsBoard>,
        commands: CommandRunner,
        images: ImageStager,
        on_change: Box<dyn Fn() + Send + Sync>,
    ) -> io::Result<Self> {
        if options.token.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Link host: no token. Turn hosting on from Settings, which creates one.",
            ));
        }
        let listener = TcpListener::bind(options.bind).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!(
                    "Link host: cannot listen on {}: {error}. The port may be in use (another \
                     Ceteris hosting?) or reserved by Windows; pick another port.",
                    options.bind
                ),
            )
        })?;
        let address = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let shared = Arc::new(Shared {
            token: Zeroizing::new(options.token),
            host_name: options.host_name,
            version: options.version,
            stop: AtomicBool::new(false),
            clients: Mutex::new(Vec::new()),
            board,
            commands,
            images,
            on_change,
        });
        panes::hosting_started();
        let accept_shared = Arc::clone(&shared);
        let accept = std::thread::Builder::new()
            .name("ceteris-link-accept".into())
            .spawn(move || accept_loop(listener, accept_shared))?;
        log::info!("link host: listening on {address}");
        Ok(Self { address, shared, accept: Some(accept) })
    }

    pub(crate) fn address(&self) -> SocketAddr {
        self.address
    }

    pub(crate) fn clients(&self) -> Vec<ClientInfo> {
        self.shared.clients().iter().map(|slot| slot.info.clone()).collect()
    }

    /// Disconnects one client with a `bye`.
    pub(crate) fn kick(&self, id: u64) {
        if let Some(slot) = self.shared.clients().iter().find(|slot| slot.info.id == id) {
            let _ = slot.outbox.send(Outgoing::Close(Some("kicked".into())));
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        for slot in self.shared.clients().iter() {
            let _ = slot.outbox.send(Outgoing::Close(Some("host stopped".into())));
        }
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        panes::hosting_stopped();
        log::info!("link host: stopped on {}", self.address);
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>) {
    while !shared.stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, address)) => {
                let shared = Arc::clone(&shared);
                let spawned = std::thread::Builder::new()
                    .name("ceteris-link-client".into())
                    .spawn(move || serve(stream, address, shared));
                if let Err(error) = spawned {
                    log::error!("link host: cannot start a client thread for {address}: {error}");
                }
            },
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
            },
            Err(error) => {
                log::warn!("link host: accept failed: {error}");
                std::thread::sleep(Duration::from_millis(500));
            },
        }
    }
}

/// Milliseconds since the first call; liveness only compares differences.
fn now_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn serve(mut stream: TcpStream, address: SocketAddr, shared: Arc<Shared>) {
    if let Err(error) = stream
        .set_nonblocking(false)
        .and_then(|()| stream.set_nodelay(true))
        .and_then(|()| stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT)))
    {
        log::warn!("link host: socket setup for {address} failed: {error}");
        return;
    }
    let established = match handshake::host(&mut stream, &shared.token) {
        Ok(established) => established,
        Err(LinkFailure::Token) => {
            // Silent by design: the peer learns nothing about why.
            log::warn!("link host: {address} failed authentication (wrong token?)");
            return;
        },
        Err(failure) => {
            log::warn!("link host: handshake with {address} failed: {failure}");
            return;
        },
    };
    let Message::Auth { name, version, client_id: _, features } = established.peer else {
        unreachable!("handshake::host returns only auth")
    };
    let deflate = features.iter().any(|feature| feature == FEATURE_DEFLATE);
    let writer_stream = match stream.try_clone() {
        Ok(clone) => clone,
        Err(error) => {
            log::warn!("link host: cannot clone the socket of {address}: {error}");
            return;
        },
    };
    let mut writer = SecureWriter::new(writer_stream, established.send, deflate);
    // Process unique: pane watchers of every host share one registry.
    static NEXT_CONNECTION: AtomicU64 = AtomicU64::new(1);
    let id = NEXT_CONNECTION.fetch_add(1, Ordering::Relaxed);
    let (outbox, inbox) = mpsc::channel();
    {
        let mut clients = shared.clients();
        if clients.len() >= MAX_CLIENTS {
            drop(clients);
            let _ = writer.send(&Message::AuthRejected {
                code: "busy".into(),
                message: format!("this host already serves {MAX_CLIENTS} clients"),
            });
            log::warn!("link host: refused {address}: {MAX_CLIENTS} clients already");
            return;
        }
        let Ok(shutdown) = stream.try_clone() else { return };
        clients.push(Slot {
            info: ClientInfo {
                id,
                name: name.clone(),
                version: version.clone(),
                address,
                since: SystemTime::now(),
            },
            outbox: outbox.clone(),
            stream: shutdown,
        });
    }
    (shared.on_change)();
    log::info!("link host: client {id} ({name}, {version}) connected from {address}");
    let accepted = writer.send(&Message::AuthOk {
        host_name: shared.host_name.clone(),
        version: shared.version.clone(),
        features: FEATURES.iter().map(|f| (*f).to_owned()).collect(),
    });
    let last_inbound = Arc::new(AtomicU64::new(now_ms()));
    if accepted.is_ok() {
        shared.board.listen(id, outbox.clone());
        let _ = outbox.send(Outgoing::Tabs);
        let writer_shared = Arc::clone(&shared);
        let writer_inbound = Arc::clone(&last_inbound);
        let writer_outbox = outbox.clone();
        let spawned = std::thread::Builder::new().name("ceteris-link-writer".into()).spawn(
            move || {
                let mut session = WriterSession {
                    id,
                    writer,
                    outbox: writer_outbox,
                    cursors: HashMap::new(),
                    sizes: HashMap::new(),
                    tabs_revision: 0,
                    shared: writer_shared,
                };
                session.run(inbox, &writer_inbound);
            },
        );
        match spawned {
            Ok(_) => read_loop(id, stream.try_clone(), established.receive, &outbox, &shared, &last_inbound),
            Err(error) => log::error!("link host: cannot start the writer for client {id}: {error}"),
        }
    }
    let _ = outbox.send(Outgoing::Close(None));
    let _ = stream.shutdown(Shutdown::Both);
    shared.board.forget(id);
    panes::forget_connection(id);
    shared.clients().retain(|slot| slot.info.id != id);
    (shared.on_change)();
    log::info!("link host: client {id} disconnected");
}

fn read_loop(
    id: u64,
    stream: io::Result<TcpStream>,
    cipher: super::crypto::FrameCipher,
    outbox: &Sender<Outgoing>,
    shared: &Arc<Shared>,
    last_inbound: &AtomicU64,
) {
    let stream = match stream.and_then(|s| s.set_read_timeout(None).map(|()| s)) {
        Ok(stream) => stream,
        Err(error) => {
            log::warn!("link host: client {id} socket: {error}");
            return;
        },
    };
    let mut reader = SecureReader::new(io::BufReader::new(stream), cipher);
    let mut uploads: HashMap<u64, u64> = HashMap::new();
    loop {
        let message = match reader.recv() {
            Ok(Some((message, _))) => message,
            Ok(None) => return,
            Err(error) => {
                if !shared.stop.load(Ordering::Acquire) {
                    log::info!("link host: client {id} read ended: {error}");
                }
                return;
            },
        };
        last_inbound.store(now_ms(), Ordering::Release);
        let send = |item: Outgoing| outbox.send(item).is_ok();
        let alive = match message {
            Message::Ping { t } => send(Outgoing::Send(Message::Pong { t })),
            Message::Pong { .. } | Message::Unknown => true,
            Message::Bye { .. } => return,
            Message::Attach { pane, after } => send(Outgoing::Attach { pane, after }),
            Message::Detach { pane } => send(Outgoing::Detach(pane)),
            Message::Input { pane, data } => {
                if let Some(local) = panes::get(pane)
                    && let Err(error) = local.input(data.0)
                {
                    log::warn!("link host: client {id}: {error}");
                }
                true
            },
            Message::Resize { pane, cols, rows } => {
                if let Some(local) = panes::get(pane)
                    && let Err(error) = local.resize(cols, rows)
                {
                    log::warn!("link host: client {id}: {error}");
                }
                true
            },
            Message::Command { id: call, method, params } => {
                run_command(call, method, params, outbox.clone(), Arc::clone(&shared.commands));
                true
            },
            Message::PasteImage { id: call, pane, image, extension } => {
                paste_image(call, pane, &image, extension, outbox.clone(), &shared.images);
                true
            },
            Message::Probe { id: probe, bytes } => send(Outgoing::Probe { id: probe, bytes }),
            Message::ProbeData { id: probe, data } => {
                *uploads.entry(probe).or_default() += data.len() as u64;
                true
            },
            Message::ProbeEnd { id: probe, .. } => {
                let chars = uploads.remove(&probe).unwrap_or(0);
                send(Outgoing::Send(Message::ProbeAck { id: probe, chars }))
            },
            other => {
                log::warn!("link host: client {id} sent a host only message {other:?}; closing");
                return;
            },
        };
        if !alive {
            return;
        }
    }
}

/// Largest pasted image a host takes, decoded (the client sends at most 5 MB).
const MAX_PASTE_IMAGE_BYTES: usize = 6 * 1024 * 1024;

fn paste_image(call: u64, pane: u64, image: &str, extension: String, outbox: Sender<Outgoing>, images: &ImageStager) {
    let answer = move |outcome: Result<String, String>| {
        let message = match outcome {
            Ok(path) => Message::CommandResult { id: call, ok: true, result: Some(Value::String(path)), error: None },
            Err(error) => Message::CommandResult { id: call, ok: false, result: None, error: Some(error) },
        };
        let _ = outbox.send(Outgoing::Send(message));
    };
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(image)
        .map_err(|error| format!("paste image: the image is not valid base64: {error}"))
        .and_then(|bytes| {
            if bytes.len() > MAX_PASTE_IMAGE_BYTES {
                Err(format!("paste image: {} KB is over the {} KB limit", bytes.len() / 1024, MAX_PASTE_IMAGE_BYTES / 1024))
            } else if !matches!(extension.as_str(), "png" | "jpg") {
                Err(format!("paste image: unsupported image type {extension:?}; expected png or jpg"))
            } else {
                Ok(bytes)
            }
        });
    match decoded {
        Ok(bytes) => images(pane, bytes, extension, Box::new(answer)),
        Err(error) => answer(Err(error)),
    }
}

fn run_command(
    call: u64,
    method: String,
    params: Value,
    outbox: Sender<Outgoing>,
    commands: CommandRunner,
) {
    if !ALLOWED_COMMANDS.contains(&method.as_str()) {
        let _ = outbox.send(Outgoing::Send(Message::CommandResult {
            id: call,
            ok: false,
            result: None,
            error: Some(format!("{method} is not available over Ceteris Link")),
        }));
        return;
    }
    // Runtime API calls wait on the UI thread; never block the reader on one.
    let spawned = std::thread::Builder::new().name("ceteris-link-command".into()).spawn(move || {
        let message = match commands(&method, params) {
            Ok(result) => Message::CommandResult { id: call, ok: true, result: Some(result), error: None },
            Err(error) => Message::CommandResult { id: call, ok: false, result: None, error: Some(error) },
        };
        let _ = outbox.send(Outgoing::Send(message));
    });
    if let Err(error) = spawned {
        log::error!("link host: cannot start a command thread: {error}");
    }
}

struct WriterSession {
    id: u64,
    writer: SecureWriter<TcpStream>,
    outbox: Sender<Outgoing>,
    /// Per attached pane: the offset this client has been sent up to.
    cursors: HashMap<u64, u64>,
    sizes: HashMap<u64, (u16, u16)>,
    tabs_revision: u64,
    shared: Arc<Shared>,
}

impl WriterSession {
    fn run(&mut self, inbox: Receiver<Outgoing>, last_inbound: &AtomicU64) {
        let result = loop {
            let item = match inbox.recv_timeout(Duration::from_secs(1)) {
                Ok(item) => item,
                Err(RecvTimeoutError::Timeout) => {
                    let silent = now_ms().saturating_sub(last_inbound.load(Ordering::Acquire));
                    if silent >= DEAD_AFTER_MS {
                        log::info!("link host: client {} silent for {silent} ms; closing", self.id);
                        break Ok(());
                    }
                    continue;
                },
                Err(RecvTimeoutError::Disconnected) => break Ok(()),
            };
            match self.handle(item) {
                Ok(true) => {},
                Ok(false) => break Ok(()),
                Err(error) => break Err(error),
            }
        };
        if let Err(error) = result {
            log::info!("link host: client {} write ended: {error}", self.id);
        }
        let _ = self.writer.get_ref().shutdown(Shutdown::Both);
        for pane in self.cursors.keys() {
            if let Some(local) = panes::get(*pane) {
                local.unwatch(self.id);
            }
        }
    }

    /// Returns false when the connection should close.
    fn handle(&mut self, item: Outgoing) -> io::Result<bool> {
        match item {
            Outgoing::Send(message) => {
                self.writer.send(&message)?;
            },
            Outgoing::Tabs => {
                let (revision, tabs) = self.shared.board.current();
                if revision > self.tabs_revision {
                    self.tabs_revision = revision;
                    self.writer.send(&Message::Tabs { revision, tabs })?;
                }
            },
            Outgoing::Attach { pane, after } => self.attach(pane, after)?,
            Outgoing::Detach(pane) => {
                self.cursors.remove(&pane);
                self.sizes.remove(&pane);
                if let Some(local) = panes::get(pane) {
                    local.unwatch(self.id);
                }
            },
            Outgoing::Wake(pane) => self.flush(pane)?,
            Outgoing::Probe { id, bytes } => self.probe(id, bytes)?,
            Outgoing::Close(reason) => {
                if let Some(reason) = reason {
                    let _ = self.writer.send(&Message::Bye { reason: Some(reason) });
                }
                return Ok(false);
            },
        }
        Ok(true)
    }

    fn attach(&mut self, pane: u64, after: Option<u64>) -> io::Result<()> {
        let Some(local) = panes::get(pane) else {
            self.writer.send(&Message::PaneGone { pane })?;
            return Ok(());
        };
        let outbox = self.outbox.clone();
        local.watch(self.id, Arc::new(move |pane| {
            let _ = outbox.send(Outgoing::Wake(pane));
        }));
        let (cols, rows) = local.size();
        self.sizes.insert(pane, (cols, rows));
        if let Some(after) = after
            && let Some((bytes, end)) = local.pull(self.id, after)
        {
            self.writer.send(&Message::Attached { pane, seq: after, screen: None, cols, rows })?;
            self.cursors.insert(pane, after);
            self.send_output(pane, after, &bytes)?;
            self.cursors.insert(pane, end);
            return Ok(());
        }
        self.resync(&local)
    }

    /// Sends the pane's screen; the client resets its terminal to it.
    fn resync(&mut self, local: &LocalPane) -> io::Result<()> {
        let capture = local.capture();
        self.sizes.insert(local.id, (capture.cols, capture.rows));
        self.writer.send(&Message::Attached {
            pane: local.id,
            seq: capture.seq,
            screen: Some(Bytes(capture.bytes)),
            cols: capture.cols,
            rows: capture.rows,
        })?;
        self.cursors.insert(local.id, capture.seq);
        Ok(())
    }

    fn flush(&mut self, pane: u64) -> io::Result<()> {
        let Some(&cursor) = self.cursors.get(&pane) else { return Ok(()) };
        let Some(local) = panes::get(pane) else {
            self.cursors.remove(&pane);
            return self.writer.send(&Message::PaneGone { pane }).map(drop);
        };
        let size = local.size();
        if self.sizes.get(&pane) != Some(&size) {
            self.sizes.insert(pane, size);
            self.writer.send(&Message::PaneSize { pane, cols: size.0, rows: size.1 })?;
        }
        match local.pull(self.id, cursor) {
            Some((bytes, end)) => {
                self.send_output(pane, cursor, &bytes)?;
                self.cursors.insert(pane, end);
                Ok(())
            },
            // The client fell more than a ring behind: a screen is cheaper
            // than the backlog it could no longer get anyway.
            None => self.resync(&local),
        }
    }

    fn send_output(&mut self, pane: u64, start: u64, bytes: &[u8]) -> io::Result<()> {
        let mut seq = start;
        for chunk in bytes.chunks(OUTPUT_CHUNK) {
            seq += chunk.len() as u64;
            self.writer.send(&Message::Output { pane, seq, data: Bytes(chunk.to_vec()) })?;
        }
        Ok(())
    }

    fn probe(&mut self, id: u64, bytes: u32) -> io::Result<()> {
        let mut left = bytes.min(PROBE_MAX_BYTES) as usize;
        let mut sent = 0u64;
        let mut chunk = vec![0u8; PROBE_CHUNK];
        while left > 0 {
            let take = left.min(PROBE_CHUNK);
            getrandom::fill(&mut chunk[..take]).map_err(|e| io::Error::other(e.to_string()))?;
            let data = base64::engine::general_purpose::STANDARD.encode(&chunk[..take]);
            sent += data.len() as u64;
            self.writer.send(&Message::ProbeData { id, data })?;
            left -= take;
        }
        self.writer.send(&Message::ProbeEnd { id, chars: sent })?;
        Ok(())
    }
}

/// The tabs of a runtime snapshot as Link shows them: terminal tabs only, and
/// no pane that is itself a remote Link pane (no Link chains).
pub(crate) fn link_tabs(
    snapshot: &crate::runtime_api::RuntimeSnapshot,
    is_remote_pane: impl Fn(u64) -> bool,
) -> Vec<LinkTab> {
    use super::message::LinkPane;
    let mut tabs = Vec::new();
    for window in snapshot.windows.iter().filter(|window| !window.session_exempt) {
        for tab in window.tabs.iter().filter(|tab| matches!(tab.kind.as_str(), "shell" | "ssh")) {
            let panes: Vec<LinkPane> = tab
                .panes
                .iter()
                .filter(|pane| !is_remote_pane(pane.id))
                .map(|pane| LinkPane {
                    id: pane.id,
                    title: pane.title.clone(),
                    cwd: pane.cwd.clone(),
                    program: pane.running_program.clone(),
                    agent: pane.agent.as_ref().map(|agent| agent.kind.clone()),
                    state: pane.task_state,
                    state_seq: pane.state_change_seq,
                    streamable: panes::get(pane.id).is_some(),
                })
                .collect();
            if panes.is_empty() {
                continue;
            }
            let id = match &tab.tab_id {
                Some(tab_id) => format!("w{}:{tab_id}", window.id),
                None => format!("w{}:#{}", window.id, tab.index),
            };
            tabs.push(LinkTab {
                id,
                title: tab.label.clone(),
                active: window.focused && tab.active,
                layout: tab.layout.clone(),
                panes,
                window: window.id,
            });
        }
    }
    tabs
}

#[cfg(test)]
mod tests;
