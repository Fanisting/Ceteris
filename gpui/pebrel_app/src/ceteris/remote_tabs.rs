//! The start text of SSH panes opened in a Ceteris remote folder, by pane id.
//!
//! Key design:
//! - The workspace registers the prelude under the id the next pane will get,
//!   then creates the pane; `TerminalView` startup reads it when it spawns the
//!   SSH session. A side table keeps the start text out of Pebrel's
//!   `TerminalLaunch` and `TerminalView`, which many features share.
//! - Pane ids are unique per process, so an entry of a closed pane is inert.
//!   A reconnect ([`carry`]) copies the prelude and folder to the new pane,
//!   so the tab returns to the same folder and tmux session (Electron: the
//!   reconnect button reuses the path id and template).
//!
//! Do not build shell text here (`remote_launch.rs`) or open tabs here
//! (`gpui_shell/ceteris/remote_folders.rs`).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

fn table() -> &'static Mutex<HashMap<u64, String>> {
    static TABLE: OnceLock<Mutex<HashMap<u64, String>>> = OnceLock::new();
    TABLE.get_or_init(Default::default)
}

pub(crate) fn set_prelude(pane_id: u64, prelude: String) {
    table().lock().expect("remote tab table poisoned").insert(pane_id, prelude);
}

pub(crate) fn prelude(pane_id: u64) -> Option<String> {
    table().lock().expect("remote tab table poisoned").get(&pane_id).cloned()
}

/// A reconnect replaced `from` with `to`: keep its start text and folder.
pub(crate) fn carry(from: u64, to: u64) {
    if let Some(prelude) = prelude(from) {
        set_prelude(to, prelude);
    }
    if let Some(folder) = super::tab_folders::folder(from) {
        super::tab_folders::set_folder(to, folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reconnected_pane_keeps_prelude_and_folder() {
        let (old, new) = (7_200_001, 7_200_002);
        set_prelude(old, "cd; ".into());
        super::super::tab_folders::set_folder(old, "ssh:p:~".into());
        carry(old, new);
        assert_eq!(prelude(new).as_deref(), Some("cd; "));
        assert_eq!(super::super::tab_folders::folder(new).as_deref(), Some("ssh:p:~"));
        assert_eq!(prelude(7_200_003), None);
    }
}
