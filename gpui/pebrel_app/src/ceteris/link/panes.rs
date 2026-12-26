//! The local panes the Link host can stream, keyed by pane id.
//!
//! `gpui_shell/terminal/session.rs::spawn` registers every local PTY pane and
//! installs [`LocalPane::tap`] in its event loop. The tap runs on the PTY
//! reader thread under the terminal lock, so the offset it counts and a screen
//! captured with [`LocalPane::capture`] always agree.
//!
//! Output is kept in a ring only while this machine hosts; otherwise the tap
//! only advances the offset (so a resume after hosting was off and on again
//! sees a gap, never a silent hole). Watchers (one per client connection and
//! pane) get a coalesced wake, never the bytes: each connection pulls from the
//! ring at its own pace, which is the output flow control (ADR-051).
//!
//! SSH panes have no PTY: `session.rs::spawn_ssh` registers them with
//! [`register_ssh`] and the SSH session taps its output under the same lock.
//!
//! The registry holds weak references: a pane disappears when its event loop
//! thread (or SSH session) ends and drops the tap. Do not keep a strong `Arc<LocalPane>` beyond
//! one operation outside the tap.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use pebrel_terminal::event::WindowSize;
use pebrel_terminal::event_loop::{EventLoopSender, Msg};

use super::ring::{OutputRing, RING_BYTES};
use super::screen::{Capture, PaneTerm};

/// Running hosts; rings record while it is above zero.
static HOSTS: AtomicUsize = AtomicUsize::new(0);
static PANES: Mutex<Option<HashMap<u64, Weak<LocalPane>>>> = Mutex::new(None);

/// A host started: rings record from now on.
pub(crate) fn hosting_started() {
    HOSTS.fetch_add(1, Ordering::AcqRel);
}

/// A host stopped. When it was the last one, the rings are emptied.
pub(crate) fn hosting_stopped() {
    let before = HOSTS.fetch_sub(1, Ordering::AcqRel);
    assert!(before > 0, "hosting_stopped without hosting_started");
    if before > 1 {
        return;
    }
    for pane in all() {
        let mut state = pane.lock();
        let end = state.ring.end();
        state.ring.skip_to(end);
        state.watchers.clear();
    }
}

pub(crate) fn hosting() -> bool {
    HOSTS.load(Ordering::Acquire) > 0
}

/// Called when a watched pane printed; must not block.
pub(crate) type Wake = Arc<dyn Fn(u64) + Send + Sync>;

struct Watcher {
    connection: u64,
    /// Set by the tap, cleared by the connection when it pulls; one wake per
    /// burst instead of one per read.
    pending: Arc<AtomicBool>,
    wake: Wake,
}

struct PaneState {
    ring: OutputRing,
    watchers: Vec<Watcher>,
}

pub(crate) struct LocalPane {
    pub id: u64,
    term: Arc<dyn PaneTerm>,
    sender: EventLoopSender,
    state: Mutex<PaneState>,
}

impl LocalPane {
    fn lock(&self) -> std::sync::MutexGuard<'_, PaneState> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Records PTY output; the event loop's output tap.
    pub(crate) fn tap(&self, bytes: &[u8]) {
        let mut state = self.lock();
        if hosting() {
            state.ring.push(bytes);
        } else {
            let end = state.ring.end() + bytes.len() as u64;
            state.ring.skip_to(end);
            return;
        }
        for watcher in &state.watchers {
            if !watcher.pending.swap(true, Ordering::AcqRel) {
                (watcher.wake)(self.id);
            }
        }
    }

    /// The pane's screen and the offset it matches.
    pub(crate) fn capture(&self) -> Capture {
        self.term.capture(&|| self.lock().ring.end())
    }

    pub(crate) fn size(&self) -> (u16, u16) {
        self.term.size()
    }

    /// Output after `after`, or `None` when the ring no longer holds all of it.
    /// Clears this connection's pending flag first, so output arriving during
    /// the copy wakes it again.
    pub(crate) fn pull(&self, connection: u64, after: u64) -> Option<(Vec<u8>, u64)> {
        let state = self.lock();
        if let Some(watcher) = state.watchers.iter().find(|w| w.connection == connection) {
            watcher.pending.store(false, Ordering::Release);
        }
        let end = state.ring.end();
        state.ring.since(after).map(|bytes| (bytes, end))
    }

    pub(crate) fn watch(&self, connection: u64, wake: Wake) {
        let mut state = self.lock();
        state.watchers.retain(|watcher| watcher.connection != connection);
        state.watchers.push(Watcher { connection, pending: Arc::new(AtomicBool::new(false)), wake });
    }

    pub(crate) fn unwatch(&self, connection: u64) {
        self.lock().watchers.retain(|watcher| watcher.connection != connection);
    }

    /// Writes client keys to the PTY, the same path a local key press takes.
    pub(crate) fn input(&self, bytes: Vec<u8>) -> Result<(), String> {
        self.sender
            .send(Msg::Input(bytes.into()))
            .map_err(|error| format!("pane {} input: the PTY has closed ({error:?})", self.id))
    }

    /// Resizes the PTY and the host's grid to the client's pane.
    pub(crate) fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        if cols == 0 || rows == 0 {
            return Err(format!("pane {} resize: {cols}x{rows} is not a terminal size", self.id));
        }
        let size = WindowSize { num_lines: rows, num_cols: cols, cell_width: 8, cell_height: 16 };
        self.sender
            .send(Msg::Resize(size))
            .map_err(|error| format!("pane {} resize: the PTY has closed ({error:?})", self.id))
    }
}

/// Registers a pane and returns the strong handle its output tap keeps.
pub(crate) fn register(id: u64, term: Arc<dyn PaneTerm>, sender: EventLoopSender) -> Arc<LocalPane> {
    let pane = Arc::new(LocalPane {
        id,
        term,
        sender,
        state: Mutex::new(PaneState { ring: OutputRing::new(RING_BYTES), watchers: Vec::new() }),
    });
    let mut panes = PANES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let panes = panes.get_or_insert_with(HashMap::new);
    panes.retain(|_, weak| weak.strong_count() > 0);
    panes.insert(id, Arc::downgrade(&pane));
    pane
}

/// SSH panes by the address of their terminal: the SSH session finds its
/// tap there (`ssh_session/lifecycle.rs`), across reconnects of the same
/// pane. Held strongly until the session ends ([`release_ssh`]).
static SSH_TAPS: Mutex<Option<HashMap<usize, Arc<LocalPane>>>> = Mutex::new(None);

/// Registers an SSH pane, whose bytes come from the SSH session instead of a
/// PTY event loop. `key` is the address of its terminal.
pub(crate) fn register_ssh(id: u64, term: Arc<dyn PaneTerm>, sender: EventLoopSender, key: usize) {
    let pane = register(id, term, sender);
    SSH_TAPS.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(HashMap::new).insert(key, pane);
}

/// The SSH pane whose terminal sits at `key`.
pub(crate) fn ssh_tap(key: usize) -> Option<Arc<LocalPane>> {
    SSH_TAPS.lock().unwrap_or_else(|p| p.into_inner()).as_ref()?.get(&key).cloned()
}

/// The SSH session of the terminal at `key` ended; the pane leaves the host.
pub(crate) fn release_ssh(key: usize) {
    if let Some(map) = SSH_TAPS.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
        map.remove(&key);
    }
}

/// The live pane with this id.
pub(crate) fn get(id: u64) -> Option<Arc<LocalPane>> {
    PANES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .and_then(|panes| panes.get(&id))
        .and_then(Weak::upgrade)
}

fn all() -> Vec<Arc<LocalPane>> {
    PANES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .map(|panes| panes.values().filter_map(Weak::upgrade).collect())
        .unwrap_or_default()
}

/// Drops every watcher of a closed connection.
pub(crate) fn forget_connection(connection: u64) {
    for pane in all() {
        pane.unwatch(connection);
    }
}
