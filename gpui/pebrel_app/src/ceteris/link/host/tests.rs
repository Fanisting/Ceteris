//! Host and client in one process on 127.0.0.1: handshake, tabs, attach,
//! live output, input, resize, commands, resume after a drop, and a screen
//! instead of a backlog when the ring moved on.

use std::sync::atomic::AtomicU64;
use std::sync::mpsc::Receiver;

use pebrel_terminal::Term;
use pebrel_terminal::event::VoidListener;
use pebrel_terminal::event_loop::{EventLoopSender, Msg};
use pebrel_terminal::grid::Dimensions;
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::term::Config;
use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};

use super::super::client::{ClientEvent, ClientOptions, ClientState, Connection, PaneSink};
use super::super::message::LinkPane;
use super::super::ring::RING_BYTES;
use super::*;

struct Size(usize, usize);

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

/// A pane as the PTY reader would drive it: bytes go into the terminal and
/// the tap under one lock.
struct FakePane {
    term: Arc<FairMutex<Term<VoidListener>>>,
    pane: Arc<LocalPane>,
    parser: Processor<StdSyncHandler>,
    input: Receiver<Msg>,
}

static NEXT_PANE: AtomicU64 = AtomicU64::new(9_100_000);

impl FakePane {
    fn new() -> Self {
        let term = Arc::new(FairMutex::new(Term::new(Config::default(), &Size(40, 6), VoidListener)));
        let (sender, input) = EventLoopSender::standalone().unwrap();
        let id = NEXT_PANE.fetch_add(1, Ordering::Relaxed);
        let screen: Arc<dyn super::super::screen::PaneTerm> = term.clone();
        let pane = panes::register(id, screen, sender);
        Self { term, pane, parser: Processor::new(), input }
    }

    fn id(&self) -> u64 {
        self.pane.id
    }

    fn print(&mut self, bytes: &[u8]) {
        let mut term = self.term.lock();
        self.parser.advance(&mut *term, bytes);
        self.pane.tap(bytes);
    }

    fn next_input(&self) -> Msg {
        self.input.recv_timeout(Duration::from_secs(5)).expect("the host forwarded nothing")
    }
}

#[derive(Default)]
struct Recorded {
    screens: Vec<Option<Vec<u8>>>,
    output: Vec<u8>,
    sizes: Vec<(u16, u16)>,
    gone: bool,
}

#[derive(Default)]
struct Sink(Mutex<Recorded>);

impl PaneSink for Sink {
    fn attached(&self, screen: Option<&[u8]>, _cols: u16, _rows: u16) {
        let mut recorded = self.0.lock().unwrap();
        recorded.screens.push(screen.map(<[u8]>::to_vec));
        if screen.is_some() {
            recorded.output.clear();
        }
    }
    fn output(&self, bytes: &[u8]) {
        self.0.lock().unwrap().output.extend_from_slice(bytes);
    }
    fn size(&self, cols: u16, rows: u16) {
        self.0.lock().unwrap().sizes.push((cols, rows));
    }
    fn gone(&self) {
        self.0.lock().unwrap().gone = true;
    }
}

fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn tab_with(pane: u64) -> LinkTab {
    LinkTab {
        id: "w1:t1".into(),
        title: "agent".into(),
        active: true,
        layout: None,
        panes: vec![LinkPane {
            id: pane,
            title: "claude".into(),
            cwd: "~/projects/example".into(),
            program: None,
            agent: Some("claude".into()),
            state: crate::runtime_api::RuntimeTaskState::Idle,
            state_seq: 0,
            streamable: true,
        }],
        window: 1,
    }
}

struct Setup {
    host: Host,
    board: Arc<TabsBoard>,
    calls: Arc<Mutex<Vec<String>>>,
}

fn start_host(token: &str) -> Setup {
    let board = Arc::new(TabsBoard::default());
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&calls);
    let commands: CommandRunner = Arc::new(move |method: &str, params: Value| {
        seen.lock().unwrap().push(method.to_owned());
        Ok(serde_json::json!({ "echo": params }))
    });
    let host = Host::start(
        HostOptions {
            bind: "127.0.0.1:0".parse().unwrap(),
            token: token.into(),
            host_name: "test-host".into(),
            version: "0.0.0".into(),
        },
        Arc::clone(&board),
        commands,
        Arc::new(|pane, bytes: Vec<u8>, extension, done: Box<dyn FnOnce(Result<String, String>) + Send>| {
            done(Ok(format!("/tmp/{pane}-{}.{extension}", bytes.len())))
        }),
        Box::new(|| {}),
    )
    .unwrap();
    Setup { host, board, calls }
}

fn connect(setup: &Setup, token: &str) -> (Connection, Receiver<ClientEvent>) {
    let (events, received) = mpsc::channel();
    let events = Mutex::new(events);
    let connection = Connection::open(
        ClientOptions {
            address: setup.host.address().to_string(),
            token: token.into(),
            name: "test-client".into(),
            version: "0.0.0".into(),
            client_id: "client-1".into(),
        },
        Box::new(move |event| {
            let _ = events.lock().unwrap().send(event);
        }),
    )
    .unwrap();
    (connection, received)
}

fn wait_event(events: &Receiver<ClientEvent>, what: &str, mut matches: impl FnMut(&ClientEvent) -> bool) -> ClientEvent {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let event = events.recv_timeout(left).unwrap_or_else(|_| panic!("no {what} event"));
        if matches(&event) {
            return event;
        }
    }
}

#[test]
fn a_client_sees_tabs_streams_a_pane_and_drives_it() {
    let mut pane = FakePane::new();
    pane.print(b"hello from the host\r\n$ ");
    let setup = start_host("token-1");
    setup.board.update(vec![tab_with(pane.id())]);
    let (connection, events) = connect(&setup, "token-1");
    wait_event(&events, "connected", |e| matches!(e, ClientEvent::State(ClientState::Connected { host_name, .. }) if host_name == "test-host"));
    let tabs = wait_event(&events, "tabs", |e| matches!(e, ClientEvent::Tabs(_)));
    let ClientEvent::Tabs(tabs) = tabs else { unreachable!() };
    assert_eq!(tabs[0].panes[0].id, pane.id());
    assert_eq!(setup.host.clients().len(), 1);

    let sink = Arc::new(Sink::default());
    connection.subscribe(pane.id(), sink.clone());
    wait_until("the first screen", || !sink.0.lock().unwrap().screens.is_empty());
    let screen = sink.0.lock().unwrap().screens[0].clone().expect("a fresh attach sends a screen");
    assert!(String::from_utf8_lossy(&screen).contains("hello from the host"));

    pane.print(b"live output");
    wait_until("live output", || sink.0.lock().unwrap().output == b"live output");

    assert!(connection.input(pane.id(), b"ls\r".to_vec()));
    match pane.next_input() {
        Msg::Input(bytes) => assert_eq!(&*bytes, b"ls\r"),
        other => panic!("expected input, got {other:?}"),
    }
    assert!(connection.resize(pane.id(), 100, 30));
    match pane.next_input() {
        Msg::Resize(size) => assert_eq!((size.num_cols, size.num_lines), (100, 30)),
        other => panic!("expected a resize, got {other:?}"),
    }

    let result = connection.command("tab.new", serde_json::json!({"cwd": "x"})).recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(result.unwrap()["echo"]["cwd"], "x");
    let refused = connection.command("window.close", serde_json::json!({})).recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(refused.unwrap_err().contains("not available"));
    assert_eq!(*setup.calls.lock().unwrap(), ["tab.new"]);

    setup.board.update(vec![]);
    wait_event(&events, "the emptied tab list", |e| matches!(e, ClientEvent::Tabs(tabs) if tabs.is_empty()));
}

#[test]
fn a_dropped_client_resumes_from_the_ring_without_a_new_screen() {
    let mut pane = FakePane::new();
    pane.print(b"before\r\n");
    let setup = start_host("token-2");
    setup.board.update(vec![tab_with(pane.id())]);
    let (connection, events) = connect(&setup, "token-2");
    let sink = Arc::new(Sink::default());
    connection.subscribe(pane.id(), sink.clone());
    wait_until("the first screen", || !sink.0.lock().unwrap().screens.is_empty());
    pane.print(b"one ");
    wait_until("first output", || sink.0.lock().unwrap().output == b"one ");

    let id = setup.host.clients()[0].id;
    setup.host.kick(id);
    wait_event(&events, "the drop", |e| matches!(e, ClientEvent::State(ClientState::Retrying { .. })));
    pane.print(b"two ");
    pane.print(b"three");
    wait_event(&events, "the reconnect", |e| matches!(e, ClientEvent::State(ClientState::Connected { .. })));
    wait_until("replayed output", || sink.0.lock().unwrap().output == b"one two three");
    let recorded = sink.0.lock().unwrap();
    assert_eq!(recorded.screens.len(), 2);
    assert!(recorded.screens[1].is_none(), "a resume inside the ring must not resend the screen");
}

#[test]
fn a_client_too_far_behind_gets_a_fresh_screen() {
    let mut pane = FakePane::new();
    let setup = start_host("token-3");
    setup.board.update(vec![tab_with(pane.id())]);
    let (connection, events) = connect(&setup, "token-3");
    let sink = Arc::new(Sink::default());
    connection.subscribe(pane.id(), sink.clone());
    wait_until("the first screen", || !sink.0.lock().unwrap().screens.is_empty());
    setup.host.kick(setup.host.clients()[0].id);
    wait_event(&events, "the drop", |e| matches!(e, ClientEvent::State(ClientState::Retrying { .. })));
    let line = [b'x'; 1024];
    for _ in 0..(RING_BYTES / 1024 + 64) {
        pane.print(&line);
    }
    pane.print(b"\r\nend marker");
    wait_until("a second screen", || sink.0.lock().unwrap().screens.len() == 2);
    let recorded = sink.0.lock().unwrap();
    let screen = recorded.screens[1].as_ref().expect("past the ring the host sends a screen");
    assert!(String::from_utf8_lossy(screen).contains("end marker"));
}

#[test]
fn a_wrong_token_fails_without_retrying() {
    let setup = start_host("right");
    let (_connection, events) = connect(&setup, "wrong");
    let failed = wait_event(&events, "the failure", |e| matches!(e, ClientEvent::State(ClientState::Failed { .. })));
    let ClientEvent::State(ClientState::Failed { error }) = failed else { unreachable!() };
    assert!(error.contains("token"), "{error}");
    assert!(setup.host.clients().is_empty());
}

#[test]
fn a_closed_pane_is_reported_gone() {
    let pane = FakePane::new();
    let id = pane.id();
    let setup = start_host("token-4");
    let (connection, events) = connect(&setup, "token-4");
    wait_event(&events, "connected", |e| matches!(e, ClientEvent::State(ClientState::Connected { .. })));
    drop(pane);
    let sink = Arc::new(Sink::default());
    connection.subscribe(id, sink.clone());
    wait_until("gone", || sink.0.lock().unwrap().gone);
}

#[test]
fn link_tabs_keeps_terminal_tabs_and_drops_remote_panes() {
    use crate::runtime_api::{RuntimePane, RuntimeSnapshot, RuntimeTab, RuntimeTaskState, RuntimeWindow};
    let pane = |id: u64| RuntimePane {
        id,
        active: true,
        title: format!("p{id}"),
        cwd: String::new(),
        branch: String::new(),
        ssh_destination: None,
        running_program: None,
        agent: None,
        task_state: RuntimeTaskState::Idle,
        state_change_seq: 0,
        active_run: None,
        last_run: None,
    };
    let tab = |index: usize, kind: &str, panes: Vec<RuntimePane>| RuntimeTab {
        tab_id: Some(format!("t{index}")),
        file: None,
        index,
        active: index == 0,
        label: format!("tab {index}"),
        kind: kind.into(),
        bell: false,
        focused_pane_id: None,
        zoomed_pane_id: None,
        layout: None,
        panes,
    };
    let snapshot = RuntimeSnapshot::new(
        0,
        vec![RuntimeWindow {
            id: 3,
            focused: true,
            session_exempt: false,
            active_tab: 0,
            focused_pane_id: None,
            tabs: vec![
                tab(0, "shell", vec![pane(1), pane(2)]),
                tab(1, "settings", vec![]),
                tab(2, "shell", vec![pane(5)]),
            ],
        }],
    );
    let tabs = link_tabs(&snapshot, |id| id == 2 || id == 5);
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].id, "w3:t0");
    assert_eq!(tabs[0].panes.iter().map(|p| p.id).collect::<Vec<_>>(), [1]);
    assert!(tabs[0].active);
}

#[test]
fn a_pasted_image_comes_back_as_the_path_the_host_saved() {
    let setup = start_host("token-5");
    let (connection, events) = connect(&setup, "token-5");
    wait_event(&events, "connected", |e| matches!(e, ClientEvent::State(ClientState::Connected { .. })));
    let saved = connection.paste_image(42, &[7u8; 300], "png").recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(saved.unwrap(), "/tmp/42-300.png");
    let refused = connection.paste_image(42, &[7u8; 3], "gif").recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(refused.unwrap_err().contains("unsupported"));
}
