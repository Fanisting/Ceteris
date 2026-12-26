//! Debug builds only: show a local file as if it were a remote copy, for
//! sandbox screenshots without an SSH server (stubs `remote_access::mirror`).
//!
//! `CETERIS_DEV_REMOTE=<local file>|<server>|<remote path>|<state>`, where state
//! is `following`, `cannot` or `signin`. Applied once at startup beside the
//! active terminal pane.
//!
//! Do not compile this into release builds.

use std::path::PathBuf;

use gpui::{App, Window};

use crate::ceteris::remote_entry::{RemoteOrigin, RemoteState};

/// Applies the variable beside `pane_id`; returns whether it was set.
pub(crate) fn apply(pane_id: u64, window: &mut Window, cx: &mut App) -> bool {
    let Ok(value) = std::env::var("CETERIS_DEV_REMOTE") else { return false };
    let parts: Vec<&str> = value.split('|').collect();
    let [local, server, path, state] = parts[..] else {
        panic!("CETERIS_DEV_REMOTE={value}: expected <local>|<server>|<path>|<state>");
    };
    let local = PathBuf::from(local);
    let origin = RemoteOrigin { server: server.to_owned(), path: path.to_owned() };
    super::open_remote_beside(pane_id, local.clone(), origin, window, cx);
    let state = match state {
        "following" => RemoteState::Following,
        "cannot" => RemoteState::after_error("cannot stat on the server: connection reset"),
        "signin" => RemoteState::after_error(crate::ssh_prompt::LOGIN_REQUIRED),
        other => panic!("CETERIS_DEV_REMOTE: unknown state {other:?}"),
    };
    super::set_remote_state(pane_id, &local, state, cx);
    true
}
