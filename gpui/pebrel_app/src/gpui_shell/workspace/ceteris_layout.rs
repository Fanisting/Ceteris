//! Ceteris split layout picker (features/split-pane-resize.md, 软件定义书 6.4):
//! four buttons at the bottom right of a terminal tab choose 1, 2, 3 (one big
//! plus two) or 4 (grid) panes.
//!
//! Sessions are never closed by a layout change: extra panes move to their
//! own tabs right after this one (the live `detach_pane_to_new_tab` path), and
//! missing panes are new shells in the focused pane's folder. Pebrel's
//! dividers stay draggable afterwards; the picker only sets the shape.
//!
//! Do not add keyboard shortcuts for the picker (Ceteris red line).

use super::*;
use pebrel_split::SplitTree;

/// Layouts the picker offers, by pane count.
pub(super) const LAYOUTS: [usize; 4] = [1, 2, 3, 4];

/// Shape for `leaves` (1 to 4 of them, in reading order): 2 = side by side,
/// 3 = big left plus a right column of two, 4 = 2 x 2 grid.
pub(super) fn layout_tree(leaves: &[u64]) -> SplitTree<u64> {
    use SplitDirection::{LeftRight, TopBottom};
    let mut tree = SplitTree::leaf(leaves[0]);
    match *leaves {
        [_] => {},
        [a, b] => {
            tree.split_leaf(a, b, LeftRight, 0.5);
        },
        [a, b, c] => {
            tree.split_leaf(a, b, LeftRight, 0.5);
            tree.split_leaf(b, c, TopBottom, 0.5);
        },
        [a, b, c, d] => {
            tree.split_leaf(a, b, LeftRight, 0.5);
            tree.split_leaf(a, c, TopBottom, 0.5);
            tree.split_leaf(b, d, TopBottom, 0.5);
        },
        _ => unreachable!("layout_tree takes 1 to 4 panes, got {}", leaves.len()),
    }
    tree
}

impl NebulaWorkspace {
    fn active_terminal_leaves(&self) -> Option<Vec<u64>> {
        match self.tabs.get(self.active) {
            Some(WorkspaceTab::Terminal { tree, .. }) => Some(tree.leaves()),
            _ => None,
        }
    }

    /// Set the active terminal tab to `count` panes.
    pub(super) fn apply_ceteris_layout(
        &mut self,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.active;
        let Some(leaves) = self.active_terminal_leaves() else { return };
        let focused = match self.tabs.get(active) {
            Some(WorkspaceTab::Terminal { focused, .. }) => *focused,
            _ => return,
        };
        // Keep the focused pane; move the last extra panes out to new tabs.
        let mut keep: Vec<u64> = leaves.clone();
        while keep.len() > count {
            let ix = keep.iter().rposition(|&id| id != focused).expect("more than one pane");
            let id = keep.remove(ix);
            self.detach_pane_to_new_tab(active, id, window, cx);
        }
        self.activate_tab(active, window, cx);
        while self.active_terminal_leaves().is_some_and(|leaves| leaves.len() < count) {
            if let Err(error) = self.split_focused(SplitDirection::LeftRight, window, cx) {
                log::warn!("ceteris layout: adding a pane for layout {count} failed: {error:?}");
                break;
            }
        }
        let Some(leaves) = self.active_terminal_leaves() else { return };
        if let Some(WorkspaceTab::Terminal { tree, zoomed, .. }) = self.tabs.get_mut(active) {
            *tree = layout_tree(&leaves);
            *zoomed = false;
        }
        self.mark_structural_resize(active, cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Double click on a divider: back to an even split. The PTYs refit on
    /// the next frame like after a drag.
    pub(super) fn ceteris_reset_divider(&mut self, tab: usize, path: &[bool], cx: &mut Context<Self>) {
        let Some(WorkspaceTab::Terminal { tree, .. }) = self.tabs.get_mut(tab) else { return };
        if let Some(SplitTree::Split { ratio, preview_ratio, dragging, .. }) = tree.node_mut(path) {
            *ratio = 0.5;
            *preview_ratio = None;
            *dragging = false;
        }
        self.split_drag = None;
        self.mark_structural_resize(tab, cx);
        cx.notify();
    }

    /// Wrap terminal tab content with the picker in its bottom right corner.
    pub(super) fn with_ceteris_layout_picker(
        &self,
        content: gpui::AnyElement,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(leaves) = self.active_terminal_leaves() else { return content };
        let current = leaves.len();
        let theme = cx.theme();
        let (bg, border, muted, accent) =
            (theme.background, theme.border, theme.muted_foreground, theme.primary);
        let buttons = LAYOUTS.iter().map(|&count| {
            let selected = count == current;
            div()
                .id(SharedString::from(format!("ceteris-layout-{count}")))
                .debug_selector(move || format!("ceteris-layout-{count}"))
                .w(px(22.0))
                .h(px(18.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.0))
                .text_xs()
                .cursor_pointer()
                .text_color(if selected { accent } else { muted })
                .when(selected, |button| button.border_1().border_color(accent))
                .child(count.to_string())
                .on_click(cx.listener(move |workspace, _, window, cx| {
                    workspace.apply_ceteris_layout(count, window, cx);
                }))
        });
        div()
            .relative()
            .size_full()
            .child(content)
            .child(
                h_flex()
                    .absolute()
                    .right(px(8.0))
                    .bottom(px(6.0))
                    .gap_0p5()
                    .p_0p5()
                    .rounded(px(6.0))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .opacity(0.85)
                    .children(buttons),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects(tree: &SplitTree<u64>) -> Vec<(u64, (f32, f32, f32, f32))> {
        let layout = tree.layout(pebrel_split::Rect::new(0.0, 0.0, 100.0, 100.0), 1.0, 1.0, 0.0, false);
        layout.panes.iter().map(|(id, r)| (*id, (r.x, r.y, r.w, r.h))).collect()
    }

    #[test]
    fn shapes_match_the_electron_layouts() {
        assert_eq!(layout_tree(&[1]).leaves(), [1]);
        let two = rects(&layout_tree(&[1, 2]));
        assert_eq!(two, [(1, (0.0, 0.0, 50.0, 100.0)), (2, (50.0, 0.0, 50.0, 100.0))]);
        let three = rects(&layout_tree(&[1, 2, 3]));
        assert_eq!(three[0], (1, (0.0, 0.0, 50.0, 100.0)), "one big pane on the left");
        assert_eq!(three[1], (2, (50.0, 0.0, 50.0, 50.0)));
        assert_eq!(three[2], (3, (50.0, 50.0, 50.0, 50.0)));
        let four = rects(&layout_tree(&[1, 2, 3, 4]));
        assert_eq!(four.len(), 4);
        assert!(four.iter().all(|(_, (_, _, w, h))| *w == 50.0 && *h == 50.0), "grid");
    }
}
