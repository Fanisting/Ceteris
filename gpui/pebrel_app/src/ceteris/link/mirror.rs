//! How a host tab's split layout is mirrored on the client.
//!
//! A host tab becomes one client tab with the same splits. Panes the host
//! cannot stream (SSH or serial tabs on the host) are pruned from the layout.
//! The signature names the structure without ratios: when it changes, the
//! client rebuilds that tab; when only ratios change, the client keeps its own
//! ratios (the user may have dragged a divider here).

use crate::runtime_api::{RuntimeLayout, RuntimeSplitDirection};

use super::message::LinkTab;

/// `layout` with only the panes `keep` accepts; `None` when none is kept.
pub(crate) fn prune(layout: &RuntimeLayout, keep: &impl Fn(u64) -> bool) -> Option<RuntimeLayout> {
    match layout {
        RuntimeLayout::Pane { pane_id } => keep(*pane_id).then(|| layout.clone()),
        RuntimeLayout::Split { direction, ratio, first, second } => {
            match (prune(first, keep), prune(second, keep)) {
                (Some(first), Some(second)) => Some(RuntimeLayout::Split {
                    direction: *direction,
                    ratio: *ratio,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            }
        },
    }
}

/// The layout the client builds for `tab`: the host's layout pruned to
/// streamable panes, or the streamable panes side by side when the host sent
/// no layout. `None` when nothing in the tab can be streamed.
pub(crate) fn tab_layout(tab: &LinkTab) -> Option<RuntimeLayout> {
    let streamable = |id: u64| tab.panes.iter().any(|pane| pane.id == id && pane.streamable);
    if let Some(layout) = &tab.layout {
        return prune(layout, &streamable);
    }
    let mut panes = tab.panes.iter().filter(|pane| pane.streamable).map(|pane| pane.id);
    let first = RuntimeLayout::Pane { pane_id: panes.next()? };
    Some(panes.fold(first, |left, id| RuntimeLayout::Split {
        direction: RuntimeSplitDirection::LeftRight,
        ratio: 0.5,
        first: Box::new(left),
        second: Box::new(RuntimeLayout::Pane { pane_id: id }),
    }))
}

/// The structure of `layout` without ratios.
pub(crate) fn signature(layout: &RuntimeLayout) -> String {
    match layout {
        RuntimeLayout::Pane { pane_id } => pane_id.to_string(),
        RuntimeLayout::Split { direction, first, second, .. } => {
            let axis = match direction {
                RuntimeSplitDirection::LeftRight => 'H',
                RuntimeSplitDirection::TopBottom => 'V',
            };
            format!("{axis}({},{})", signature(first), signature(second))
        },
    }
}

/// Host pane ids in depth first order.
pub(crate) fn leaves(layout: &RuntimeLayout) -> Vec<u64> {
    match layout {
        RuntimeLayout::Pane { pane_id } => vec![*pane_id],
        RuntimeLayout::Split { first, second, .. } => {
            let mut out = leaves(first);
            out.extend(leaves(second));
            out
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ceteris::link::message::LinkPane;

    fn pane(id: u64) -> RuntimeLayout {
        RuntimeLayout::Pane { pane_id: id }
    }

    fn split(direction: RuntimeSplitDirection, ratio: f32, a: RuntimeLayout, b: RuntimeLayout) -> RuntimeLayout {
        RuntimeLayout::Split { direction, ratio, first: Box::new(a), second: Box::new(b) }
    }

    fn tab(layout: Option<RuntimeLayout>, panes: &[(u64, bool)]) -> LinkTab {
        LinkTab {
            id: "w1:t".into(),
            title: "t".into(),
            active: false,
            layout,
            panes: panes
                .iter()
                .map(|(id, streamable)| LinkPane {
                    id: *id,
                    title: String::new(),
                    cwd: String::new(),
                    program: None,
                    agent: None,
                    state: crate::runtime_api::RuntimeTaskState::Idle,
                    state_seq: 0,
                    streamable: *streamable,
                })
                .collect(),
            window: 1,
        }
    }

    #[test]
    fn a_split_tab_keeps_its_structure_and_ratios() {
        let layout = split(RuntimeSplitDirection::LeftRight, 0.3, pane(1), split(RuntimeSplitDirection::TopBottom, 0.6, pane(2), pane(3)));
        let mirrored = tab_layout(&tab(Some(layout.clone()), &[(1, true), (2, true), (3, true)])).unwrap();
        assert_eq!(mirrored, layout);
        assert_eq!(signature(&mirrored), "H(1,V(2,3))");
        assert_eq!(leaves(&mirrored), [1, 2, 3]);
    }

    #[test]
    fn panes_the_host_cannot_stream_are_pruned() {
        let layout = split(RuntimeSplitDirection::LeftRight, 0.3, pane(1), split(RuntimeSplitDirection::TopBottom, 0.6, pane(2), pane(3)));
        let mirrored = tab_layout(&tab(Some(layout), &[(1, true), (2, false), (3, true)])).unwrap();
        assert_eq!(signature(&mirrored), "H(1,3)");
        assert!(tab_layout(&tab(Some(pane(4)), &[(4, false)])).is_none());
    }

    #[test]
    fn without_a_layout_panes_sit_side_by_side() {
        let mirrored = tab_layout(&tab(None, &[(5, true), (6, true)])).unwrap();
        assert_eq!(signature(&mirrored), "H(5,6)");
        assert!(tab_layout(&tab(None, &[])).is_none());
    }

    #[test]
    fn ratios_do_not_change_the_signature() {
        let a = split(RuntimeSplitDirection::LeftRight, 0.3, pane(1), pane(2));
        let b = split(RuntimeSplitDirection::LeftRight, 0.7, pane(1), pane(2));
        let c = split(RuntimeSplitDirection::TopBottom, 0.3, pane(1), pane(2));
        assert_eq!(signature(&a), signature(&b));
        assert_ne!(signature(&a), signature(&c));
    }
}
