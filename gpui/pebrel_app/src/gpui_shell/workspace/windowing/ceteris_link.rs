//! Window helpers for Ceteris Link views (`gpui_shell/ceteris/link_service.rs`):
//! open a window for a host view, find a local window, and swap the visible
//! window when the user switches views.
//!
//! Do not decide here which window shows what; the service owns that.

use super::*;

/// A regular window with no tabs, opened hidden; [`swap_windows`] shows it.
pub(crate) fn open_empty_window(cx: &mut App) -> gpui::Result<Entity<NebulaWorkspace>> {
    open_workspace_window_with_visibility(
        cx,
        WorkspaceStartup::Empty,
        None,
        None,
        false,
        WindowRole::Regular,
        true,
    )
    .map(|(_, workspace)| workspace)
}

/// A new local window with one terminal, opened hidden.
pub(crate) fn open_local_window(cx: &mut App) -> Option<Entity<NebulaWorkspace>> {
    open_workspace_window_with_visibility(
        cx,
        WorkspaceStartup::NewTerminal { cwd: None },
        None,
        None,
        false,
        WindowRole::Regular,
        true,
    )
    .map_err(|error| log::error!("link: cannot open a local window: {error}"))
    .ok()
    .map(|(_, workspace)| workspace)
}

/// The most recently active regular window not in `exclude`.
pub(crate) fn any_window_except(
    exclude: &[Entity<NebulaWorkspace>],
    cx: &App,
) -> Option<Entity<NebulaWorkspace>> {
    cx.global::<WindowRegistry>()
        .entries
        .iter()
        .filter(|entry| entry.role == WindowRole::Regular)
        .filter_map(|entry| entry.workspace.upgrade().map(|w| (entry.last_activated, w)))
        .filter(|(_, workspace)| !exclude.contains(workspace))
        .max_by_key(|(at, _)| *at)
        .map(|(_, workspace)| workspace)
}

/// Shows and focuses `to`, then hides `from`. Deferred: the caller usually
/// runs inside `from`'s own update (a click), where its window cannot be
/// updated again.
pub(crate) fn swap_windows(
    from: &Entity<NebulaWorkspace>,
    to: &Entity<NebulaWorkspace>,
    cx: &mut App,
) {
    let (from, to) = (from.clone(), to.clone());
    cx.defer(move |cx| {
        let to_handle = to.read(cx).window_handle;
        let shown = to_handle.update(cx, |_, window, cx| {
            to.update(cx, |workspace, _| focus_workspace_window(workspace, window));
        });
        if let Err(error) = shown {
            log::error!("link: cannot show the target window: {error}");
            return;
        }
        let from_handle = from.read(cx).window_handle;
        let hidden = from_handle.update(cx, |_, window, cx| {
            from.update(cx, |workspace, _| {
                workspace.window_hidden = crate::gpui_shell::hide_native_window(window);
            });
        });
        if let Err(error) = hidden {
            log::warn!("link: cannot hide the previous window: {error}");
        }
    });
}
