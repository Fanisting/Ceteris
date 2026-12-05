//! Ceteris tab roles and folders per pane, the app side of the ceteris-next-tabs tools.
//!
//! A pane marked Coordinator may control the other panes of its folder through the
//! `tabctl.*` runtime methods (`runtime_api/tab_control.rs`): list, open, close, rename,
//! type into, read and wait for them. Every pane may show files and save prompts. The role
//! is the user's consent; only the user sets it (the tab menu), never an agent, which is
//! why no runtime method writes it.
//!
//! Key design:
//! - Keyed by pane id. GPUI pane ids are unique within the process (windows partition
//!   the id space) and never reused, so an entry for a closed pane is inert: every request
//!   resolves targets against the live runtime snapshot first.
//! - Folder: the Ceteris sidebar folder a pane belongs to, when the app registered one.
//!   Until the sidebar folders exist in this build, a pane without one is grouped by its
//!   window, which is the closest group the user can see. `folder_key` is the one place
//!   that rule lives.
//! - Template: the launch template a pane was opened with through `tabctl.create`, so a
//!   worker still reads as "claude-code" before the app recognizes the agent in it.
//!
//! Do not put request handling or permission checks here; that is
//! `runtime_api/tab_control.rs`. Do not persist roles here; restore at launch belongs to
//! the session restore feature, which can call [`set_role`] for the panes it reopens.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Role {
    #[default]
    Worker,
    Coordinator,
    /// Ceteris ADR-024: the tab that tunes the user's setup; it may control tabs too.
    Fintuner,
}

impl Role {
    pub(crate) const ALL: [Self; 3] = [Self::Worker, Self::Coordinator, Self::Fintuner];

    /// Whether the agent in the pane may control the tabs of its folder. Coordinator and
    /// Fintuner may (Electron `session-role.ts`); a Worker may not.
    pub(crate) fn controls_tabs(self) -> bool {
        matches!(self, Self::Coordinator | Self::Fintuner)
    }

    /// The tab name a role gives (`SESSION_ROLE_NAMES`); Worker keeps the tab's own name.
    pub(crate) fn tab_name(self) -> Option<&'static str> {
        match self {
            Self::Worker => None,
            Self::Coordinator => Some("Coordinator"),
            Self::Fintuner => Some("Fintuner"),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct PaneMeta {
    role: Role,
    folder: Option<PathBuf>,
    template_id: Option<String>,
}

type PaneTable = Mutex<Option<HashMap<u64, PaneMeta>>>;

#[cfg(not(test))]
static PANES: PaneTable = Mutex::new(None);

// Test workspaces all number their panes from 1, so one process wide table let a folder
// recorded by one test give another test's pane a FOLDERS row (and a second spinner).
// Each test thread gets its own table; the app keeps one per process.
#[cfg(test)]
thread_local! {
    static PANES: &'static PaneTable = Box::leak(Box::new(Mutex::new(None)));
}

fn panes() -> MutexGuard<'static, Option<HashMap<u64, PaneMeta>>> {
    #[cfg(not(test))]
    let table: &'static PaneTable = &PANES;
    #[cfg(test)]
    let table: &'static PaneTable = PANES.with(|table| *table);
    table.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn update(pane_id: u64, change: impl FnOnce(&mut PaneMeta)) {
    let mut guard = panes();
    change(guard.get_or_insert_with(HashMap::new).entry(pane_id).or_default());
}

fn read<T>(pane_id: u64, get: impl FnOnce(&PaneMeta) -> T) -> Option<T> {
    panes().as_ref().and_then(|map| map.get(&pane_id)).map(get)
}

/// Sets the role of a pane. Called from the tab menu (the user's choice) and by restore.
pub(crate) fn set_role(pane_id: u64, role: Role) {
    log::info!("tab_control role pane_id={pane_id} role={role:?}");
    update(pane_id, |meta| meta.role = role);
}

pub(crate) fn role(pane_id: u64) -> Role {
    read(pane_id, |meta| meta.role).unwrap_or_default()
}

/// Records the sidebar folder a pane was opened in.
pub(crate) fn set_folder(pane_id: u64, folder: PathBuf) {
    update(pane_id, |meta| meta.folder = Some(folder));
}

pub(crate) fn folder(pane_id: u64) -> Option<PathBuf> {
    read(pane_id, |meta| meta.folder.clone()).flatten()
}

/// Records the launch template a pane was opened with.
pub(crate) fn set_template(pane_id: u64, template_id: &str) {
    update(pane_id, |meta| meta.template_id = Some(template_id.to_owned()));
}

pub(crate) fn template(pane_id: u64) -> Option<String> {
    read(pane_id, |meta| meta.template_id.clone()).flatten()
}

/// The group a pane's tools see: its folder path, or its window while the sidebar folders
/// are not ported. Two panes see each other exactly when their keys are equal.
pub(crate) fn folder_key(pane_id: u64, window_id: u64) -> String {
    match folder(pane_id) {
        Some(folder) => folder.display().to_string(),
        None => format!("window {window_id}"),
    }
}

#[cfg(test)]
pub(crate) fn forget(pane_id: u64) {
    if let Some(map) = panes().as_mut() {
        map.remove(&pane_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_panes_are_workers_grouped_by_window() {
        let pane = 9_000_001;
        assert_eq!(role(pane), Role::Worker);
        assert_eq!(folder_key(pane, 3), "window 3");
        set_role(pane, Role::Coordinator);
        set_folder(pane, PathBuf::from("C:/work"));
        set_template(pane, "codex");
        assert_eq!(role(pane), Role::Coordinator);
        assert_eq!(folder_key(pane, 3), "C:/work");
        assert_eq!(template(pane).as_deref(), Some("codex"));
        forget(pane);
        assert_eq!(role(pane), Role::Worker);
    }

    #[test]
    fn parallel_tests_do_not_share_pane_records() {
        // Another test thread records pane 1, the first pane of every test workspace.
        std::thread::spawn(|| set_folder(1, PathBuf::from("C:/other-test")))
            .join()
            .expect("recording thread");
        assert_eq!(folder(1), None);
    }
}
