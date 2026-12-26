//! Silk motion of split panes (`gpui_shell/motion.rs`): a new pane slides out
//! from its dividing line, a closed one slides back into it.
//!
//! Only position and clipping move. Every terminal gets its final size in the
//! first frame, so its grid and PTY resize once (`mark_structural_resize`),
//! never step by step. Do not animate a pane's width or height here.
//!
//! Hooks: `split_focused` calls [`PaneMotion::arrive`]; `close_pane` calls
//! `ceteris_pane_leaving` before the tree changes and `ceteris_pane_left`
//! after; `render_split_node` and `render.rs` draw both. Panes moved between
//! tabs carry no motion.

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, Context, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Pixels, Styled as _, Subscription, div, relative,
};
use pebrel_split::{SplitDirection, SplitTree};

use super::pane_header::HeaderCorners;
use super::{NebulaWorkspace, TerminalPane, WorkspaceTab};
use crate::gpui_shell::motion::{EXIT, FOLD, Glide, next_frame, still};

/// The side of a pane its dividing line is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

fn divider_side(tree: &SplitTree<u64>, pane: u64) -> Option<Side> {
    let SplitTree::Split { direction, first, second, .. } = tree else { return None };
    match (direction, &**first, &**second) {
        (SplitDirection::LeftRight, SplitTree::Leaf(id), _) if *id == pane => Some(Side::Right),
        (SplitDirection::LeftRight, _, SplitTree::Leaf(id)) if *id == pane => Some(Side::Left),
        (SplitDirection::TopBottom, SplitTree::Leaf(id), _) if *id == pane => Some(Side::Bottom),
        (SplitDirection::TopBottom, _, SplitTree::Leaf(id)) if *id == pane => Some(Side::Top),
        _ => divider_side(first, pane).or_else(|| divider_side(second, pane)),
    }
}

/// `content` at its full size, showing `share` of itself from `side` on.
fn drawn_out(content: AnyElement, side: Side, share: f32) -> gpui::Div {
    let hidden = 1.0 - share;
    let inner = div().relative().size_full();
    let inner = match side {
        Side::Left => inner.left(relative(-hidden)),
        Side::Right => inner.left(relative(hidden)),
        Side::Top => inner.top(relative(-hidden)),
        Side::Bottom => inner.top(relative(hidden)),
    };
    div().size_full().overflow_hidden().child(inner.child(content))
}

#[derive(Default)]
pub(super) struct PaneMotion {
    arriving: HashMap<u64, Glide>,
    leaving: Vec<Leaving>,
}

/// Where a pane was when it closed.
pub(super) struct Spot {
    side: Side,
    /// Relative to the terminal area of the tab.
    area: Bounds<Pixels>,
    ordinal: usize,
    focused: bool,
}

struct Leaving {
    /// Its shell is already shut down; only the last picture is needed.
    pane: TerminalPane,
    spot: Spot,
    /// A pane that stayed: names the tab, whose index may change.
    beside: u64,
    glide: Glide,
}

impl PaneMotion {
    pub(super) fn arrive(&mut self, pane: u64, cx: &App) {
        let now = cx.background_executor().now();
        self.arriving.retain(|_, glide| !glide.settled(now));
        if still(cx) {
            return;
        }
        let mut glide = Glide::at(0.0, now);
        glide.aim(1.0, FOLD, now);
        self.arriving.insert(pane, glide);
    }

    fn arriving(&self, pane: u64, now: Instant) -> Option<f32> {
        self.arriving.get(&pane).filter(|glide| !glide.settled(now)).map(|glide| glide.value(now))
    }
}

impl NebulaWorkspace {
    /// `element`, the pane `pane` of tab `tab_ix`, moved if it is arriving.
    pub(super) fn ceteris_pane_arriving(
        &self,
        tab_ix: usize,
        pane: u64,
        element: AnyElement,
        cx: &App,
    ) -> AnyElement {
        let Some(share) = self.pane_motion.arriving(pane, cx.background_executor().now()) else {
            return element;
        };
        let Some(WorkspaceTab::Terminal { tree, .. }) = self.tabs.get(tab_ix) else {
            return element;
        };
        let Some(side) = divider_side(tree, pane) else { return element };
        drawn_out(element, side, share).child(next_frame()).into_any_element()
    }

    /// Where `pane` is now, asked just before it leaves the tree. `None` when
    /// it is not on screen as a split pane.
    pub(super) fn ceteris_pane_leaving(&self, tab_ix: usize, pane: u64, cx: &App) -> Option<Spot> {
        if tab_ix != self.active || self.settings_open || still(cx) {
            return None;
        }
        let Some(WorkspaceTab::Terminal { tree, focused, zoomed: false, .. }) =
            self.tabs.get(tab_ix)
        else {
            return None;
        };
        let side = divider_side(tree, pane)?;
        let root = *self.split_bounds.borrow().get(&(tab_ix, Vec::new()))?;
        let mut area = *self.pane_bounds.borrow().get(&pane)?;
        area.origin = area.origin - root.origin;
        let ordinal = super::pane_header::pane_order(tree).iter().position(|id| *id == pane)? + 1;
        Some(Spot { side, area, ordinal, focused: *focused == pane })
    }

    /// Keep the closed `pane` for its way out.
    pub(super) fn ceteris_pane_left(
        &mut self,
        mut pane: TerminalPane,
        spot: Spot,
        beside: u64,
        cx: &mut Context<Self>,
    ) {
        // The workspace must not hear from a pane that is gone.
        pane._subscription = Subscription::new(|| {});
        let id = pane.id;
        let now = cx.background_executor().now();
        let mut glide = Glide::at(1.0, now);
        glide.aim(0.0, EXIT, now);
        self.pane_motion.leaving.push(Leaving { pane, spot, beside, glide });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(EXIT).await;
            // An error means the window closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                this.pane_motion.leaving.retain(|leaving| leaving.pane.id != id);
                // Drawing the leaving pane recorded its bounds again.
                this.pane_bounds.borrow_mut().remove(&id);
                cx.notify();
            });
        })
        .detach();
    }

    /// The active tab's `content` with the panes that just closed on top.
    pub(super) fn ceteris_with_leaving_panes(
        &self,
        content: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(WorkspaceTab::Terminal { tree, .. }) = self.tabs.get(self.active) else {
            return content;
        };
        let now = cx.background_executor().now();
        let leaving = self
            .pane_motion
            .leaving
            .iter()
            .filter(|leaving| tree.contains(leaving.beside) && !leaving.glide.settled(now))
            .map(|Leaving { pane, spot, glide, .. }| {
                let pane = self.render_terminal_pane(
                    self.active,
                    pane,
                    spot.ordinal,
                    true,
                    spot.focused,
                    false,
                    false,
                    HeaderCorners { top_left: false, top_right: false },
                    cx,
                );
                div()
                    .absolute()
                    .left(spot.area.origin.x)
                    .top(spot.area.origin.y)
                    .w(spot.area.size.width)
                    .h(spot.area.size.height)
                    .child(drawn_out(pane, spot.side, glide.value(now)))
                    // No clicks on a pane that is gone.
                    .child(div().absolute().inset_0().occlude())
            })
            .collect::<Vec<_>>();
        if leaving.is_empty() {
            return content;
        }
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(content)
            .children(leaving)
            .child(next_frame())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pane_of_a_grid_finds_its_own_dividing_line() {
        let mut tree = SplitTree::leaf(1);
        tree.split_leaf(1, 2, SplitDirection::LeftRight, 0.5);
        assert_eq!(divider_side(&tree, 1), Some(Side::Right));
        assert_eq!(divider_side(&tree, 2), Some(Side::Left));
        tree.split_leaf(2, 3, SplitDirection::TopBottom, 0.5);
        assert_eq!(divider_side(&tree, 2), Some(Side::Bottom));
        assert_eq!(divider_side(&tree, 3), Some(Side::Top));
        assert_eq!(divider_side(&tree, 9), None);
        assert_eq!(divider_side(&SplitTree::leaf(1), 1), None);
    }
}
