//! Process wide lookup of open client connections and of the local panes that
//! show a remote pane.
//!
//! The UI (`gpui_shell/ceteris/link_service.rs`) opens and closes connections;
//! terminal sessions on background threads find theirs here by host id. The
//! remote pane set keeps those panes out of what this machine itself hosts
//! (no Link chains) and out of saved sessions.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::client::{Connection, PaneSink};

static CONNECTIONS: Mutex<Option<HashMap<String, Arc<Connection>>>> = Mutex::new(None);
/// Remote pane sinks by host, so a replaced connection serves them too.
static SINKS: Mutex<Option<HashMap<String, HashMap<u64, Arc<dyn PaneSink>>>>> = Mutex::new(None);
/// Local pane id to the (host id, host pane id) it shows.
static REMOTE_PANES: Mutex<Option<HashMap<u64, (String, u64)>>> = Mutex::new(None);

/// Registers a connection and subscribes every remote pane of that host.
pub(crate) fn insert(host: &str, connection: Arc<Connection>) {
    if let Some(sinks) = SINKS.lock().unwrap_or_else(|p| p.into_inner()).as_ref().and_then(|s| s.get(host)) {
        for (pane, sink) in sinks {
            connection.subscribe(*pane, Arc::clone(sink));
        }
    }
    CONNECTIONS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(host.to_owned(), connection);
}

/// Removes and returns the connection; dropping the last `Arc` closes it.
pub(crate) fn remove(host: &str) -> Option<Arc<Connection>> {
    CONNECTIONS.lock().unwrap_or_else(|p| p.into_inner()).as_mut().and_then(|map| map.remove(host))
}

pub(crate) fn get(host: &str) -> Option<Arc<Connection>> {
    CONNECTIONS.lock().unwrap_or_else(|p| p.into_inner()).as_ref().and_then(|map| map.get(host).cloned())
}

/// Streams host pane `pane` into `sink`, now and through reconnections.
pub(crate) fn subscribe(host: &str, pane: u64, sink: Arc<dyn PaneSink>) {
    SINKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashMap::new)
        .entry(host.to_owned())
        .or_default()
        .insert(pane, Arc::clone(&sink));
    if let Some(connection) = get(host) {
        connection.subscribe(pane, sink);
    }
}

/// Stops streaming `pane` into `sink`; a newer sink for the same pane stays.
pub(crate) fn unsubscribe(host: &str, pane: u64, sink: &Arc<dyn PaneSink>) {
    if let Some(sinks) = SINKS.lock().unwrap_or_else(|p| p.into_inner()).as_mut().and_then(|s| s.get_mut(host))
        && sinks.get(&pane).is_some_and(|current| Arc::ptr_eq(current, sink))
    {
        sinks.remove(&pane);
    }
    if let Some(connection) = get(host) {
        connection.unsubscribe(pane, sink);
    }
}

pub(crate) fn mark_remote(local_pane: u64, host: &str, remote: u64) {
    REMOTE_PANES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(local_pane, (host.to_owned(), remote));
}

pub(crate) fn unmark_remote(local_pane: u64) {
    if let Some(set) = REMOTE_PANES.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
        set.remove(&local_pane);
    }
}

/// True when the local pane shows a pane of another machine.
pub(crate) fn is_remote(local_pane: u64) -> bool {
    REMOTE_PANES.lock().unwrap_or_else(|p| p.into_inner()).as_ref().is_some_and(|set| set.contains_key(&local_pane))
}

/// The host id and host pane a local pane shows.
pub(crate) fn remote_of(local_pane: u64) -> Option<(String, u64)> {
    REMOTE_PANES.lock().unwrap_or_else(|p| p.into_inner()).as_ref()?.get(&local_pane).cloned()
}
