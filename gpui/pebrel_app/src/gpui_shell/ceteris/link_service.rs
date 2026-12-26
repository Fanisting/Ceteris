//! Ceteris Link on the UI thread: runs the host when the settings say so,
//! keeps client connections to saved hosts, and keeps each host's window in
//! step with that host's tabs.
//!
//! A view is a window. Local windows hold this machine's tabs; a host window
//! holds only remote tabs of one host, one tab per host pane. Switching views
//! (title bar badge, `link_badge.rs`) shows the target window over the current
//! one and hides the current one, so one visible window changes what it shows.
//! Nothing filters tabs inside a window, so Pebrel's tab strip, session save
//! and runtime snapshot keep their meaning.
//!
//! Background threads (host, connections) report through one futures channel
//! drained by a foreground task; nothing here blocks the UI thread on the
//! network.
//!
//! Do not put wire or crypto code here (`crate::ceteris::link`), and do not
//! draw here (`link_badge.rs`, `link_settings.rs`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{App, AppContext as _, Entity, Global, WeakEntity};
use pebrel_settings::ceteris::link::{BindChoice, LinkSettings, SavedHost};

use crate::ceteris::link::client::{ClientEvent, ClientOptions, ClientState, Connection};
use crate::ceteris::link::host::{CommandRunner, Host, HostOptions, ImageStager, TabsBoard, link_tabs};
use crate::ceteris::link::message::LinkTab;
use crate::ceteris::link::{connections, test_runner};
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::gpui_shell::workspace::ceteris_link::Mirror;

/// One saved host as the UI shows it.
#[derive(Clone, Debug)]
pub(crate) struct HostView {
    pub state: ClientState,
    pub laggy: bool,
    pub tabs: Vec<LinkTab>,
    /// The last heartbeat round trip, in ms.
    pub round_trip: Option<u64>,
}

struct RunningHost {
    host: Host,
    feed_stop: Arc<AtomicBool>,
    /// The settings it was started with; a change restarts it.
    signature: (BindChoice, u16, String),
}

enum ServiceEvent {
    Client { host: String, event: ClientEvent },
    HostClients,
    Test { host: String, result: Result<test_runner::TestReport, String> },
    /// A client pasted an image into a pane of this machine.
    PasteImage { pane: u64, bytes: Vec<u8>, extension: String, done: Box<dyn FnOnce(Result<String, String>) + Send> },
}

pub(crate) struct LinkService {
    host: Option<RunningHost>,
    host_error: Option<String>,
    /// Connections opened by hand (not auto connect).
    manual: HashSet<String>,
    /// Connection settings each open connection uses (address and token).
    opened: HashMap<String, (String, u16, String)>,
    pub(crate) hosts: BTreeMap<String, HostView>,
    /// Host id to its window, and that window's remote to local pane ids.
    windows: HashMap<String, (WeakEntity<NebulaWorkspace>, Mirror)>,
    /// The local window a host view was entered from.
    origins: HashMap<String, WeakEntity<NebulaWorkspace>>,
    pub(crate) tests: HashMap<String, Option<Result<test_runner::TestReport, String>>>,
    events: UnboundedSender<ServiceEvent>,
}

impl Global for LinkService {}

/// Starts the service: the event pump, and a settings observer that starts or
/// stops the host and the auto connections.
pub(crate) fn init(cx: &mut App) {
    let (events, mut received) = unbounded();
    cx.set_global(LinkService {
        host: None,
        host_error: None,
        manual: HashSet::new(),
        opened: HashMap::new(),
        hosts: BTreeMap::new(),
        windows: HashMap::new(),
        origins: HashMap::new(),
        tests: HashMap::new(),
        events,
    });
    cx.spawn(async move |cx| {
        while let Some(event) = received.next().await {
            cx.update(|cx| handle(event, cx));
        }
    })
    .detach();
    cx.observe_global::<crate::gpui_shell::config::Settings>(reconcile).detach();
    reconcile(cx);
    // Remote tabs closed by the user are closed on the host too; checked at a
    // gentle pace because nothing in the workspace reports tab closes.
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            cx.update(sync_all_windows);
        }
    })
    .detach();
}

fn settings(cx: &App) -> LinkSettings {
    crate::gpui_shell::config::ceteris(cx).map(|c| c.link.clone()).unwrap_or_default()
}

pub(crate) fn service(cx: &App) -> &LinkService {
    cx.global::<LinkService>()
}

impl LinkService {
    pub(crate) fn host_listening(&self) -> Option<SocketAddr> {
        self.host.as_ref().map(|running| running.host.address())
    }

    pub(crate) fn host_error(&self) -> Option<&str> {
        self.host_error.as_deref()
    }

    pub(crate) fn host_clients(&self) -> Vec<crate::ceteris::link::host::ClientInfo> {
        self.host.as_ref().map(|running| running.host.clients()).unwrap_or_default()
    }

    pub(crate) fn kick(&self, client: u64) {
        if let Some(running) = &self.host {
            running.host.kick(client);
        }
    }

    pub(crate) fn connected(&self, host: &str) -> bool {
        self.opened.contains_key(host)
    }

    pub(crate) fn host_window_entity(&self, host: &str) -> Option<Entity<NebulaWorkspace>> {
        self.windows.get(host).and_then(|(weak, _)| weak.upgrade())
    }

    /// The local pane showing host pane `remote`, when its window has one.
    pub(crate) fn local_pane(&self, host: &str, remote: u64) -> Option<u64> {
        self.windows.get(host).and_then(|(_, mirror)| mirror.local_pane(remote))
    }

    /// The host this window shows, `None` for a local window.
    pub(crate) fn view_of(&self, workspace: &Entity<NebulaWorkspace>) -> Option<&str> {
        self.windows
            .iter()
            .find(|(_, (weak, _))| weak.upgrade().is_some_and(|w| w == *workspace))
            .map(|(host, _)| host.as_str())
    }
}

/// The address the host listens on for `bind`.
pub(crate) fn bind_address(bind: &BindChoice, port: u16) -> Result<SocketAddr, String> {
    let ip = match bind {
        BindChoice::Auto => tailscale_ipv4().map(IpAddr::V4).unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST)),
        BindChoice::Loopback => IpAddr::V4(Ipv4Addr::LOCALHOST),
        BindChoice::Lan => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        BindChoice::Address(text) => text
            .parse()
            .map_err(|_| format!("{text} is not an IP address; use Auto, This machine only, or an IP"))?,
    };
    Ok(SocketAddr::new(ip, port))
}

/// This machine's Tailscale address (100.64.0.0/10), when it has one.
fn tailscale_ipv4() -> Option<Ipv4Addr> {
    let interfaces = if_addrs::get_if_addrs().map_err(|e| log::warn!("link: interfaces: {e}")).ok()?;
    interfaces.into_iter().find_map(|interface| match interface.ip() {
        IpAddr::V4(ip) if ip.octets()[0] == 100 && (ip.octets()[1] & 0xC0) == 64 => Some(ip),
        _ => None,
    })
}

fn machine_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Ceteris".into())
}

/// Brings the host and the connections in line with the settings.
fn reconcile(cx: &mut App) {
    let link = settings(cx);
    reconcile_host(&link, cx);
    reconcile_clients(&link, cx);
}

fn reconcile_host(link: &LinkSettings, cx: &mut App) {
    let wanted = link.host_enabled.then(|| (link.bind.clone(), link.port, link.token.0.clone()));
    let service = cx.global_mut::<LinkService>();
    let current = service.host.as_ref().map(|running| running.signature.clone());
    if wanted == current && (wanted.is_some() || service.host_error.is_none()) {
        return;
    }
    if let Some(running) = service.host.take() {
        running.feed_stop.store(true, Ordering::Release);
        drop(running.host);
    }
    service.host_error = None;
    let Some((bind, port, token)) = wanted else {
        cx.refresh_windows();
        return;
    };
    let events = service.events.clone();
    let started = bind_address(&bind, port).and_then(|address| {
        start_host(address, token.clone(), events).map_err(|e| e.to_string())
    });
    let service = cx.global_mut::<LinkService>();
    match started {
        Ok((host, feed_stop)) => {
            service.host = Some(RunningHost { host, feed_stop, signature: (bind, port, token) })
        },
        Err(error) => {
            log::warn!("link: host did not start: {error}");
            service.host_error = Some(error);
        },
    }
    cx.refresh_windows();
}

fn start_host(
    address: SocketAddr,
    token: String,
    events: UnboundedSender<ServiceEvent>,
) -> std::io::Result<(Host, Arc<AtomicBool>)> {
    let board = Arc::new(TabsBoard::default());
    let commands: CommandRunner = Arc::new(|method, params| {
        crate::runtime_api::ceteris_link::call(method, params, Duration::from_secs(20))
            .map_err(|error| format!("{}: {}", error.code, error.message))
    });
    let image_events = events.clone();
    let images: ImageStager = Arc::new(move |pane, bytes, extension, done| {
        if let Err(refused) = image_events.unbounded_send(ServiceEvent::PasteImage { pane, bytes, extension, done }) {
            let ServiceEvent::PasteImage { done, .. } = refused.into_inner() else { unreachable!() };
            done(Err("paste image: this Ceteris is shutting down".into()));
        }
    });
    let host = Host::start(
        HostOptions {
            bind: address,
            token,
            host_name: machine_name(),
            version: env!("VERSION").to_owned(),
        },
        Arc::clone(&board),
        commands,
        images,
        Box::new(move || {
            let _ = events.unbounded_send(ServiceEvent::HostClients);
        }),
    )?;
    let stop = Arc::new(AtomicBool::new(false));
    let feed_stop = Arc::clone(&stop);
    std::thread::Builder::new().name("ceteris-link-feed".into()).spawn(move || {
        while !stop.load(Ordering::Acquire) {
            let result = crate::runtime_api::ceteris_link::follow_snapshots(&stop, |snapshot| {
                board.update(link_tabs(&snapshot, connections::is_remote));
                true
            });
            if let Err(error) = result {
                log::warn!("link host: tab feed: {error}; retrying in 2 s");
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    })?;
    Ok((host, feed_stop))
}

fn reconcile_clients(link: &LinkSettings, cx: &mut App) {
    let service = cx.global_mut::<LinkService>();
    let saved: HashMap<&str, &SavedHost> = link.hosts.iter().map(|h| (h.id.as_str(), h)).collect();
    service.hosts.retain(|id, _| saved.contains_key(id.as_str()));
    service.manual.retain(|id| saved.contains_key(id.as_str()));
    for host in &link.hosts {
        service.hosts.entry(host.id.clone()).or_insert_with(|| HostView {
            state: ClientState::Closed,
            laggy: false,
            tabs: Vec::new(),
            round_trip: None,
        });
    }
    let wanted: HashMap<String, (String, u16, String)> = link
        .hosts
        .iter()
        .filter(|host| host.auto_connect || service.manual.contains(&host.id))
        .map(|host| (host.id.clone(), (host.host.clone(), host.port, host.token.0.clone())))
        .collect();
    let stale: Vec<String> = service
        .opened
        .iter()
        .filter(|(id, config)| wanted.get(*id) != Some(config))
        .map(|(id, _)| id.clone())
        .collect();
    for id in stale {
        service.opened.remove(&id);
        connections::remove(&id);
        if let Some(view) = service.hosts.get_mut(&id) {
            view.state = ClientState::Closed;
            view.laggy = false;
        }
    }
    let events = service.events.clone();
    let to_open: Vec<(String, (String, u16, String))> =
        wanted.into_iter().filter(|(id, _)| !service.opened.contains_key(id)).collect();
    for (id, config) in to_open {
        let (address, port, token) = config.clone();
        let host_events = events.clone();
        let host_id = id.clone();
        let opened = Connection::open(
            ClientOptions {
                address: format!("{address}:{port}"),
                token,
                name: machine_name(),
                version: env!("VERSION").to_owned(),
                client_id: machine_name(),
            },
            Box::new(move |event| {
                let _ = host_events.unbounded_send(ServiceEvent::Client { host: host_id.clone(), event });
            }),
        );
        match opened {
            Ok(connection) => {
                connections::insert(&id, Arc::new(connection));
                service.opened.insert(id, config);
            },
            Err(error) => log::error!("link: cannot start the connection thread for {id}: {error}"),
        }
    }
    cx.refresh_windows();
}

/// Connects or disconnects a saved host by hand.
pub(crate) fn set_connected(host: &str, on: bool, cx: &mut App) {
    let service = cx.global_mut::<LinkService>();
    if on {
        service.manual.insert(host.to_owned());
    } else {
        service.manual.remove(host);
        // An auto connect host stays connected unless its setting is turned off.
    }
    reconcile(cx);
}

fn handle(event: ServiceEvent, cx: &mut App) {
    match event {
        ServiceEvent::HostClients => {},
        ServiceEvent::PasteImage { pane, bytes, extension, done } => {
            stage_pasted_image(pane, bytes, &extension, done, cx);
            return;
        },
        ServiceEvent::Test { host, result } => {
            cx.global_mut::<LinkService>().tests.insert(host, Some(result));
        },
        ServiceEvent::Client { host, event } => {
            let service = cx.global_mut::<LinkService>();
            if !service.opened.contains_key(&host) {
                return;
            }
            let Some(view) = service.hosts.get_mut(&host) else { return };
            match event {
                ClientEvent::State(state) => {
                    if matches!(state, ClientState::Failed { .. }) {
                        service.opened.remove(&host);
                        service.manual.remove(&host);
                        connections::remove(&host);
                    }
                    view.state = state;
                },
                ClientEvent::Laggy(laggy) => view.laggy = laggy,
                ClientEvent::RoundTrip(ms) => view.round_trip = Some(ms),
                ClientEvent::Tabs(tabs) => {
                    let previous = std::mem::replace(&mut view.tabs, tabs.clone());
                    super::link_notify::tabs_changed(&host, &previous, &tabs, cx);
                    sync_window(&host, cx);
                    qa_switch(&host, cx);
                },
            }
        },
    }
    cx.refresh_windows();
}

/// Saves a client's pasted image the way pane `pane` saves its own paste.
fn stage_pasted_image(
    pane: u64,
    bytes: Vec<u8>,
    extension: &str,
    done: Box<dyn FnOnce(Result<String, String>) + Send>,
    cx: &mut App,
) {
    let Some(view) = crate::gpui_shell::workspace::windowing::notification_view(pane, cx) else {
        done(Err(format!("paste image: pane {pane} is no longer open on the host")));
        return;
    };
    let extension = if extension == "jpg" { "jpg" } else { "png" };
    let staged = view.update(cx, |view, cx| view.ceteris_link_stage_image(bytes, extension, cx));
    cx.spawn(async move |_| done(staged.await)).detach();
}

fn sync_all_windows(cx: &mut App) {
    let hosts: Vec<String> = cx.global::<LinkService>().windows.keys().cloned().collect();
    for host in hosts {
        sync_window(&host, cx);
    }
}

/// Makes the host window mirror the host's tabs and their splits
/// (`workspace/ceteris_link.rs`).
fn sync_window(host: &str, cx: &mut App) {
    let service = cx.global::<LinkService>();
    let Some((weak, map)) = service.windows.get(host).cloned() else { return };
    let Some(workspace) = weak.upgrade() else {
        cx.global_mut::<LinkService>().windows.remove(host);
        return;
    };
    let Some(view) = service.hosts.get(host) else { return };
    if !matches!(view.state, ClientState::Connected { .. }) {
        return;
    }
    let label = settings(cx).hosts.iter().find(|h| h.id == host).map(|h| h.label.clone()).unwrap_or_default();
    let tabs = view.tabs.clone();
    let handle = workspace.read(cx).ceteris_window_handle();
    let synced = handle.update(cx, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.ceteris_link_sync(host, &label, &tabs, map, window, cx)
        })
    });
    match synced {
        Ok(new_map) => {
            if let Some((_, current)) = cx.global_mut::<LinkService>().windows.get_mut(host) {
                *current = new_map;
            }
        },
        Err(error) => log::warn!("link: cannot update the window of {host}: {error}"),
    }
}

/// The window that shows `host`, opening one when there is none.
fn host_window(host: &str, cx: &mut App) -> Option<Entity<NebulaWorkspace>> {
    if let Some(existing) = cx.global::<LinkService>().windows.get(host).and_then(|(w, _)| w.upgrade()) {
        return Some(existing);
    }
    match crate::gpui_shell::workspace::windowing::ceteris_link::open_empty_window(cx) {
        Ok(workspace) => {
            cx.global_mut::<LinkService>()
                .windows
                .insert(host.to_owned(), (workspace.downgrade(), Mirror::default()));
            sync_window(host, cx);
            Some(workspace)
        },
        Err(error) => {
            log::error!("link: cannot open a window for host {host}: {error}");
            None
        },
    }
}

/// Switches `from` to show `target` (`None` = this machine).
pub(crate) fn switch_view(from: &Entity<NebulaWorkspace>, target: Option<&str>, cx: &mut App) {
    let current = cx.global::<LinkService>().view_of(from).map(str::to_owned);
    if current.as_deref() == target {
        return;
    }
    let destination = match target {
        Some(host) => {
            if current.is_none() {
                cx.global_mut::<LinkService>().origins.insert(host.to_owned(), from.downgrade());
            }
            host_window(host, cx)
        },
        None => local_window(current.as_deref(), cx),
    };
    let Some(destination) = destination else { return };
    crate::gpui_shell::workspace::windowing::ceteris_link::swap_windows(from, &destination, cx);
}

/// The local window to go back to: where the host view was entered from, else
/// any local window, else a new one.
fn local_window(from_host: Option<&str>, cx: &mut App) -> Option<Entity<NebulaWorkspace>> {
    let service = cx.global::<LinkService>();
    if let Some(origin) = from_host.and_then(|host| service.origins.get(host)).and_then(WeakEntity::upgrade) {
        return Some(origin);
    }
    let link_windows: Vec<Entity<NebulaWorkspace>> =
        service.windows.values().filter_map(|(w, _)| w.upgrade()).collect();
    crate::gpui_shell::workspace::windowing::ceteris_link::any_window_except(&link_windows, cx)
        .or_else(|| crate::gpui_shell::workspace::windowing::ceteris_link::open_local_window(cx))
}

/// Runs the connection test for a saved host on a background thread.
pub(crate) fn run_test(host: &str, cx: &mut App) {
    let link = settings(cx);
    let Some(saved) = link.hosts.iter().find(|h| h.id == host).cloned() else { return };
    let service = cx.global_mut::<LinkService>();
    service.tests.insert(host.to_owned(), None);
    let events = service.events.clone();
    let host_id = host.to_owned();
    let connection = connections::get(host);
    let spawned = std::thread::Builder::new().name("ceteris-link-test".into()).spawn(move || {
        let result = test_runner::run(&saved.host, saved.port, connection.as_deref());
        let _ = events.unbounded_send(ServiceEvent::Test { host: host_id, result });
    });
    if let Err(error) = spawned {
        log::error!("link: cannot start the test thread: {error}");
    }
    cx.refresh_windows();
}

/// Opt-in desktop acceptance probe: with `CETERIS_LINK_QA_VIEW=<host id>` the
/// first window switches to that host's view once its tabs arrive, so a
/// sandbox run can check connect, tab sync and the window swap without
/// clicking. Never set in a product run.
fn qa_switch(host: &str, cx: &mut App) {
    static DONE: AtomicBool = AtomicBool::new(false);
    if std::env::var("CETERIS_LINK_QA_VIEW").ok().as_deref() != Some(host) || DONE.swap(true, Ordering::AcqRel) {
        return;
    }
    let link_windows: Vec<Entity<NebulaWorkspace>> =
        cx.global::<LinkService>().windows.values().filter_map(|(w, _)| w.upgrade()).collect();
    let Some(first) = crate::gpui_shell::workspace::windowing::ceteris_link::any_window_except(&link_windows, cx) else {
        return;
    };
    log::info!("link: QA switch to host {host}");
    switch_view(&first, Some(host), cx);
}
