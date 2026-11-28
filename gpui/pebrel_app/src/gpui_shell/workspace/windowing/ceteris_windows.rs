//! Other windows' workspaces for the Ceteris folder sidebar, which lists the
//! tabs of a folder across all windows (Electron: sessions held by another
//! window show faded and a click focuses that window).
//!
//! Lives under `windowing` only because `WindowRegistry` entries are private
//! to it. Do not put sidebar logic here.

use gpui::{App, Entity, EntityId};

use super::{NebulaWorkspace, WindowRegistry};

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
