//! Right drawer side panels of Ceteris features.
//!
//! To add a panel: define `pub(crate) const ID: crate::ceteris::PanelId` and
//! a render function in the feature's own file, then append a [`PanelSpec`]
//! to [`PANELS`]. Open it with `NebulaWorkspace::toggle_ceteris_panel(ID, cx)`.
//! The drawer's width, resize handle and open animation are shared with the
//! Files and Git panels (`workspace/details_panel.rs`).
//!
//! Do not add `PanelView` variants for Ceteris panels; use
//! `PanelView::Ceteris(id)`.

use gpui::{AnyElement, Context, Window};

use crate::ceteris::PanelId;
use crate::gpui_shell::workspace::NebulaWorkspace;

pub(crate) type RenderFn =
    fn(&mut NebulaWorkspace, &mut Window, &mut Context<NebulaWorkspace>) -> AnyElement;

pub(crate) struct PanelSpec {
    pub id: PanelId,
    pub render: RenderFn,
    /// Header button of the drawer (`workspace/ceteris_access.rs`).
    pub icon: gpui_component::IconName,
    pub title: crate::i18n::Message,
}

/// Registered panels. Append one entry per feature.
static PANELS: &[PanelSpec] = &[
    super::prompts::PANEL,
    super::skills::PANEL,
    crate::gpui_shell::workspace::ceteris_shelf::PANEL,
];

/// Every registered panel, in header order.
pub(crate) fn specs() -> &'static [PanelSpec] {
    PANELS
}

/// Render the drawer body for `id`.
///
/// # Panics
/// When `id` is not registered in [`PANELS`]: a feature opened a panel it
/// never registered. Register the panel's `PanelSpec` here.
pub(crate) fn render(
    id: PanelId,
    workspace: &mut NebulaWorkspace,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let Some(spec) = PANELS.iter().find(|spec| spec.id == id) else {
        panic!(
            "Ceteris side panel {id:?} is not registered; add its PanelSpec to \
             gpui_shell/ceteris/panels.rs"
        );
    };
    (spec.render)(workspace, window, cx)
}

#[cfg(test)]
mod tests {
    #[test]
    fn panel_ids_are_unique() {
        let ids: Vec<_> = super::PANELS.iter().map(|spec| spec.id).collect();
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len());
    }
}
