//! Ceteris window features that need the window registry: other windows'
//! workspaces for the folder sidebar (Electron: sessions held by another
//! window show faded and a click focuses that window), "Window N" titles, and
//! the tray menu's data and commands (`multi-window`, `tray-lifecycle`).
//!
//! Lives under `windowing` only because `WindowRegistry` entries are private
//! to it. Menu text, numbering rules and labels are in
//! `gpui_shell/ceteris/windows.rs`; do not put sidebar logic here either.

use gpui::{App, Entity, EntityId};

use super::{NebulaWorkspace, WindowEntry, WindowRegistry, WindowRole};
use crate::gpui_shell::ceteris::windows::{TrayInput, TraySession, WindowNumbers};
use crate::tray::TrayWindowCommand;

/// Live workspaces of every window except `except`, oldest window first.
pub(crate) fn other_workspaces(cx: &App, except: EntityId) -> Vec<Entity<NebulaWorkspace>> {
    let Some(registry) = cx.try_global::<WindowRegistry>() else { return Vec::new() };
    registry
        .entries
        .iter()
        .filter_map(|entry| entry.workspace.upgrade())
        .filter(|workspace| workspace.entity_id() != except)
        .collect()
}

/// Numbers a window that is about to open and returns its native title.
/// Only regular windows get a number; the quick terminal is titled with the
/// app label.
pub(super) fn number_window(runtime_window_id: u64, role: WindowRole, cx: &mut App) -> String {
    let number = (role == WindowRole::Regular)
        .then(|| cx.default_global::<WindowNumbers>().assign(runtime_window_id));
    crate::gpui_shell::ceteris::windows::window_title(
        number,
        crate::gpui_shell::config::ui_language(cx),
    )
}

/// Retitles every window, after the UI language changed.
pub(crate) fn retitle_all(cx: &mut App) {
    let Some(registry) = cx.try_global::<WindowRegistry>() else { return };
    let language = crate::gpui_shell::config::ui_language(cx);
    for entry in registry.entries.clone() {
        let number =
            crate::gpui_shell::ceteris::windows::window_number(entry.runtime_window_id, cx);
        let title = crate::gpui_shell::ceteris::windows::window_title(number, language);
        if let Err(error) = entry.handle.update(cx, |_, window, _| window.set_window_title(&title))
        {
            log::warn!(
                "ceteris windows: retitle window {} to {title:?} failed: {error}",
                entry.runtime_window_id
            );
        }
    }
}

/// Every regular window's terminal tabs, for the tray.
fn tray_input(cx: &App) -> TrayInput {
    let mut input = TrayInput::default();
    let Some(registry) = cx.try_global::<WindowRegistry>() else { return input };
    for entry in registry.entries.iter().filter(|entry| entry.role == WindowRole::Regular) {
        let Some(workspace) = entry.workspace.upgrade() else { continue };
        let workspace = workspace.read(cx);
        input.windows += 1;
        if !workspace.window_hidden {
            input.open_windows += 1;
        }
        let window =
            crate::gpui_shell::ceteris::windows::window_number(entry.runtime_window_id, cx)
                .expect("every regular window is numbered when it opens (number_window)");
        input.sessions.extend(workspace.ceteris_tabs(cx).into_iter().map(|tab| TraySession {
            pane: tab.key,
            title: tab.title.to_string(),
            folder: tab.folder,
            window,
            activity: tab.activity,
        }));
    }
    input
}

/// Publishes the tray menu for all windows. Every window's 1 Hz agent tick
/// calls this; the tray drops unchanged menus.
pub(crate) fn publish_tray(cx: &mut App) {
    let language = crate::gpui_shell::config::ui_language(cx);
    crate::tray::update_menu(crate::gpui_shell::ceteris::windows::tray_menu(
        &tray_input(cx),
        language,
    ));
}

/// Runs a window item of the tray menu. Session rows and Quit go through
/// `GpuiShellEvent::TrayFocus` and `TrayQuit` like Pebrel's tray.
pub(crate) fn run_tray_command(command: TrayWindowCommand, cx: &mut App) {
    log::info!("ceteris tray: {command:?}");
    match command {
        TrayWindowCommand::NewWindow => {
            if let Err(error) = super::open_new_window(cx, None) {
                log::error!(
                    "ceteris tray: New window failed: {error}; the GPU device or the window \
                     limit may be the cause, see the log lines above"
                );
            }
        },
        TrayWindowCommand::ShowAllWindows => show_all(cx),
        TrayWindowCommand::CloseAllWindows => close_all(cx),
        TrayWindowCommand::OpenSettings => open_settings(cx),
    }
}

/// Brings back every regular window, closed (hidden) ones included, and ends
/// with the most recent one in front.
fn show_all(cx: &mut App) {
    let entries = super::entries_by_mru(cx);
    for entry in entries.iter().rev() {
        super::focus_entry(entry, None, cx);
    }
}

/// Closes every open window exactly as its close button would: with "keep
/// sessions" on it hides and keeps its tabs, so the app lives on in the tray.
fn close_all(cx: &mut App) {
    for entry in super::entries_by_mru(cx) {
        let workspace = entry.workspace.clone();
        let result = entry.handle.update(cx, |_, window, cx| {
            workspace.update(cx, |workspace, cx| {
                if workspace.window_hidden {
                    return;
                }
                if workspace.should_close_window(window, cx) {
                    window.remove_window();
                }
            })
        });
        if let Err(error) = result {
            log::warn!(
                "ceteris tray: close window {} failed: {error}; it may have closed already",
                entry.runtime_window_id
            );
        }
    }
}

/// Opens Settings in the most recent open window; with every window closed,
/// the most recent closed one comes back; with none at all, a new one opens.
fn open_settings(cx: &mut App) {
    let entries = super::entries_by_mru(cx);
    let visible = entries.iter().find(|entry| {
        entry.workspace.upgrade().is_some_and(|workspace| !workspace.read(cx).window_hidden)
    });
    let entry: WindowEntry = match visible.or(entries.first()) {
        Some(entry) => entry.clone(),
        None => {
            let window_id = match super::open_new_window(cx, None) {
                Ok((window_id, _)) => window_id,
                Err(error) => {
                    log::error!(
                        "ceteris tray: Settings needs a window and opening one failed: {error}"
                    );
                    return;
                },
            };
            super::entries_by_mru(cx)
                .into_iter()
                .find(|entry| entry.runtime_window_id == window_id)
                .expect("open_new_window registers the window it opens")
        },
    };
    super::focus_entry(&entry, None, cx);
    let workspace = entry.workspace.clone();
    let result = entry.handle.update(cx, |_, window, cx| {
        workspace.update(cx, |workspace, cx| workspace.open_settings(window, cx))
    });
    if let Err(error) = result {
        log::error!(
            "ceteris tray: open Settings in window {} failed: {error}",
            entry.runtime_window_id
        );
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[path = "ceteris_windows_tests.rs"]
mod tests;
