//! Ceteris split layout picker (features/split-pane-resize.md, 软件定义书 6.4):
//! six buttons at the bottom right of a terminal tab, each a small drawing of
//! the panes it gives, as in the Electron `PaneLayoutBar`: one, top and bottom,
//! left and right, one left with two right, two left with one right, grid.
//!
//! Fewer panes (user decision 2026-12-06): an extra pane that is an idle
//! shell is closed, which frees its terminal; a pane running something (an
//! agent or a command, `busy_process`) moves to its own tab right after this
//! one (the live `detach_pane_to_new_tab` path), so no work is lost. More
//! panes: the tabs this tab parked come back first, then new shells in the
//! focused pane's folder. Without the reuse, 4, 1, 4, 1 piled up shells.
//! Pebrel's dividers stay draggable afterwards; the picker only sets the shape.
//!
//! Do not add keyboard shortcuts for the picker (Ceteris red line).

use super::*;
use crate::gpui_shell::ceteris::look;
use pebrel_split::{SplitNav, SplitTree};

/// Busy panes a layout change moved to their own tabs, keyed by window and
/// the pane that stayed, so picking more panes brings them back.
#[derive(Default)]
struct Parked(HashMap<(gpui::EntityId, u64), Vec<u64>>);

impl gpui::Global for Parked {}

/// The layouts the picker offers, in Electron's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PaneLayout {
    Single,
    Rows,
    Cols,
    MainLeft,
    MainRight,
    Grid,
}

impl PaneLayout {
    pub(super) const ALL: [PaneLayout; 6] =
        [Self::Single, Self::Rows, Self::Cols, Self::MainLeft, Self::MainRight, Self::Grid];

    pub(super) fn panes(self) -> usize {
        match self {
            Self::Single => 1,
            Self::Rows | Self::Cols => 2,
            Self::MainLeft | Self::MainRight => 3,
            Self::Grid => 4,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Rows => "rows",
            Self::Cols => "cols",
            Self::MainLeft => "main-left",
            Self::MainRight => "main-right",
            Self::Grid => "grid",
        }
    }

    fn title(self) -> crate::i18n::Message {
        use crate::i18n::Message;
        match self {
            Self::Single => Message::CeterisLayoutSingle,
            Self::Rows => Message::CeterisLayoutRows,
            Self::Cols => Message::CeterisLayoutCols,
            Self::MainLeft => Message::CeterisLayoutMainLeft,
            Self::MainRight => Message::CeterisLayoutMainRight,
            Self::Grid => Message::CeterisLayoutGrid,
        }
    }

    /// Divider lines inside the icon frame, in frame fractions: `(vertical,
    /// at, from, to)`. Electron draws them as SVG paths in a 14 x 12 frame.
    fn lines(self) -> &'static [(bool, f32, f32, f32)] {
        match self {
            Self::Single => &[],
            Self::Rows => &[(false, 0.5, 0.0, 1.0)],
            Self::Cols => &[(true, 0.5, 0.0, 1.0)],
            Self::MainLeft => &[(true, 0.5, 0.0, 1.0), (false, 0.5, 0.5, 1.0)],
            Self::MainRight => &[(true, 0.5, 0.0, 1.0), (false, 0.5, 0.0, 0.5)],
            Self::Grid => &[(true, 0.5, 0.0, 1.0), (false, 0.5, 0.0, 1.0)],
        }
    }
}

/// Shape of `layout` for `leaves` (its pane count of them, in reading order).
pub(super) fn layout_tree(layout: PaneLayout, leaves: &[u64]) -> SplitTree<u64> {
    use SplitDirection::{LeftRight, TopBottom};
    assert_eq!(leaves.len(), layout.panes(), "layout_tree: {layout:?} needs that many panes");
    let mut tree = SplitTree::leaf(leaves[0]);
    match (layout, leaves) {
        (PaneLayout::Single, _) => {},
        (PaneLayout::Rows, &[a, b]) => {
            tree.split_leaf(a, b, TopBottom, 0.5);
        },
        (PaneLayout::Cols, &[a, b]) => {
            tree.split_leaf(a, b, LeftRight, 0.5);
        },
        (PaneLayout::MainLeft, &[a, b, c]) => {
            tree.split_leaf(a, b, LeftRight, 0.5);
            tree.split_leaf(b, c, TopBottom, 0.5);
        },
        (PaneLayout::MainRight, &[a, b, c]) => {
            tree.split_leaf(a, c, LeftRight, 0.5);
            tree.split_leaf(a, b, TopBottom, 0.5);
        },
        (PaneLayout::Grid, &[a, b, c, d]) => {
            tree.split_leaf(a, b, LeftRight, 0.5);
            tree.split_leaf(a, c, TopBottom, 0.5);
            tree.split_leaf(b, d, TopBottom, 0.5);
        },
        _ => unreachable!("pane count checked above"),
    }
    tree
}

/// Same splits in the same directions, whatever the ratios and pane ids: a
/// layout stays selected after its dividers are dragged.
fn same_shape(a: &SplitTree<u64>, b: &SplitTree<u64>) -> bool {
    match (a, b) {
        (SplitTree::Leaf(_), SplitTree::Leaf(_)) => true,
        (
            SplitTree::Split { direction: da, first: fa, second: sa, .. },
            SplitTree::Split { direction: db, first: fb, second: sb, .. },
        ) => da == db && same_shape(fa, fb) && same_shape(sa, sb),
        _ => false,
    }
}

/// The picker layout `tree` has, if any (a tab split by hand may have none).
pub(super) fn current_layout(tree: &SplitTree<u64>) -> Option<PaneLayout> {
    let leaves = tree.leaves();
    PaneLayout::ALL
        .into_iter()
        .filter(|layout| layout.panes() == leaves.len())
        .find(|&layout| same_shape(tree, &layout_tree(layout, &leaves)))
}

/// The button drawing of `layout`: a rounded frame and its divider lines, as
/// tall as the model and effort outlines at the other end of the row.
fn layout_icon(layout: PaneLayout, color: gpui::Hsla) -> gpui::Div {
    const W: f32 = 23.0;
    const H: f32 = look::BAR_MARK;
    const STROKE: f32 = 1.5;
    // Children sit inside the border, so lines are placed in the inner box.
    let (iw, ih) = (W - 2.0 * STROKE, H - 2.0 * STROKE);
    let lines = layout.lines().iter().map(move |&(vertical, at, from, to)| {
        let line = div().absolute().bg(color);
        if vertical {
            line.left(px(iw * at - STROKE / 2.0)).top(px(ih * from)).w(px(STROKE)).h(px(ih * (to - from)))
        } else {
            line.top(px(ih * at - STROKE / 2.0)).left(px(iw * from)).h(px(STROKE)).w(px(iw * (to - from)))
        }
    });
    div()
        .relative()
        .w(px(W))
        .h(px(H))
        .border(px(STROKE))
        .border_color(color)
        // A drawing of a window inside a 30 px button, not a control: a thin
        // decorative mark keeps 2 px (shape-spacing.md, corners rule 4).
        .rounded(px(2.0))
        .overflow_hidden()
        .children(lines)
}

impl NebulaWorkspace {
    fn active_terminal_leaves(&self) -> Option<Vec<u64>> {
        match self.tabs.get(self.active) {
            Some(WorkspaceTab::Terminal { tree, .. }) => Some(tree.leaves()),
            _ => None,
        }
    }

    /// Give the active terminal tab `layout`.
    pub(super) fn apply_ceteris_layout(
        &mut self,
        layout: PaneLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = layout.panes();
        let active = self.active;
        let Some(leaves) = self.active_terminal_leaves() else { return };
        let focused = match self.tabs.get(active) {
            Some(WorkspaceTab::Terminal { focused, .. }) => *focused,
            _ => return,
        };
        // Keep the focused pane; close idle extras, park busy ones in tabs.
        let mut keep: Vec<u64> = leaves.clone();
        let mut parked = Vec::new();
        while keep.len() > count {
            let ix = keep.iter().rposition(|&id| id != focused).expect("more than one pane");
            let id = keep.remove(ix);
            if self.ceteris_pane_busy(active, id, cx) {
                self.detach_pane_to_new_tab(active, id, window, cx);
                parked.push(id);
            } else {
                self.close_pane(active, id, window, cx);
            }
        }
        if !parked.is_empty() {
            let key = (cx.entity_id(), focused);
            cx.default_global::<Parked>().0.entry(key).or_default().extend(parked);
        }
        self.activate_tab(active, window, cx);
        while self.active_terminal_leaves().is_some_and(|leaves| leaves.len() < count) {
            let Some(source) = self.take_parked_tab(cx) else { break };
            self.dock_tab_into_active(source, DockTarget { pane: None, nav: SplitNav::Right }, window, cx);
            // Docking focuses the incoming pane; new shells split the old one.
            if let Some(WorkspaceTab::Terminal { focused: now, .. }) = self.tabs.get_mut(self.active) {
                *now = focused;
            }
        }
        let active = self.active;
        while self.active_terminal_leaves().is_some_and(|leaves| leaves.len() < count) {
            if let Err(error) = self.split_focused(SplitDirection::LeftRight, window, cx) {
                log::warn!("ceteris layout: adding a pane for layout {count} failed: {error:?}");
                break;
            }
        }
        let Some(leaves) = self.active_terminal_leaves() else { return };
        if let Some(WorkspaceTab::Terminal { tree, zoomed, .. }) = self.tabs.get_mut(active) {
            *tree = layout_tree(layout, &leaves);
            *zoomed = false;
        }
        self.mark_structural_resize(active, cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// A pane runs something worth keeping: a child of its shell (an agent
    /// counts, even idle at its prompt) or a command the shell reported.
    fn ceteris_pane_busy(&self, tab: usize, pane: u64, cx: &App) -> bool {
        let Some(WorkspaceTab::Terminal { panes, .. }) = self.tabs.get(tab) else { return false };
        panes.iter().filter(|p| p.id == pane).any(|p| {
            let view = p.view.read(cx);
            view.busy_process().is_some()
                || view.running_program.as_deref().is_some_and(|program| {
                    !crate::process_tree::is_interactive_shell_command(program)
                })
        })
    }

    /// The tab of the next pane this tab parked that can come back: still
    /// open, not this tab, and still a single pane (one the user split again
    /// stays where it is). Stale entries are dropped on the way.
    fn take_parked_tab(&mut self, cx: &mut Context<Self>) -> Option<usize> {
        let leaves = self.active_terminal_leaves()?;
        let window_id = cx.entity_id();
        loop {
            let parked = cx.default_global::<Parked>();
            let key = leaves
                .iter()
                .map(|&leaf| (window_id, leaf))
                .find(|key| parked.0.get(key).is_some_and(|list| !list.is_empty()))?;
            let list = parked.0.get_mut(&key).expect("key found above");
            let pane = list.remove(0);
            if list.is_empty() {
                parked.0.remove(&key);
            }
            let Some(tab) = self.tab_of_pane(pane) else { continue };
            let single = matches!(
                self.tabs.get(tab),
                Some(WorkspaceTab::Terminal { panes, .. }) if panes.len() == 1
            );
            if tab != self.active && single {
                return Some(tab);
            }
        }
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
        let current = match self.tabs.get(self.active) {
            Some(WorkspaceTab::Terminal { tree, .. }) => current_layout(tree),
            _ => return content,
        };
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        let (muted, fg, hover, accent) =
            (theme.muted_foreground, theme.foreground, theme.list_hover, theme.primary);
        let buttons = PaneLayout::ALL.into_iter().map(|layout| {
            let selected = current == Some(layout);
            let id = layout.id();
            let tip = language.text(layout.title());
            div()
                .id(SharedString::from(format!("ceteris-layout-{id}")))
                .debug_selector(move || format!("ceteris-layout-{id}"))
                .size(px(look::BAR_BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .rounded(crate::gpui_shell::ceteris::look::block_radius())
                .cursor_pointer()
                // No fill at rest, the chosen one included: the accent icon marks it.
                .hover(move |s| s.bg(hover))
                .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(tip).build(window, cx))
                .child(
                    div()
                        .relative()
                        .child(layout_icon(layout, if current.is_none() { fg } else { muted }))
                        .child(crate::gpui_shell::ceteris::switch_motion::fade(
                            "layout-on",
                            selected,
                            layout_icon(layout, accent),
                        )),
                )
                .on_click(cx.listener(move |workspace, _, window, cx| {
                    workspace.apply_ceteris_layout(layout, window, cx);
                }))
        });
        div()
            .relative()
            .size_full()
            .child(content)
            // Bare buttons, no frame or backdrop around the row (user, 2026-12-07).
            // The model buttons sit on the same line: `terminal/view/ceteris_model.rs`.
            .child(
                h_flex()
                    .absolute()
                    .right(px(look::BAR_INSET_X))
                    .bottom(px(look::BAR_INSET_BOTTOM))
                    .gap(px(crate::display::ui::tokens::space::XXS))
                    .children(buttons),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui_shell::terminal::view::TerminalLaunch;
    use gpui::TestAppContext;

    /// A window with one terminal tab of four fake panes in the grid; no
    /// shell is started (the shell path does not exist).
    fn grid_of_four(cx: &mut TestAppContext) -> (Entity<NebulaWorkspace>, gpui::VisualTestContext, Vec<u64>) {
        cx.update(|cx| {
            crate::gpui_shell::init(cx, Default::default());
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
            cx.set_reduce_motion(true);
        });
        let mut workspace = None;
        let mut ids = Vec::new();
        let (_, window) = cx.add_window_view(|window, cx| {
            let entity = cx.new(|cx| {
                let mut workspace = NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                );
                let panes: Vec<_> = (0..4)
                    .map(|_| {
                        let pane = workspace.new_pane(
                            (80, 24),
                            TerminalLaunch::Local {
                                cwd: None,
                                shell: Some(pebrel_terminal::tty::Shell::new(
                                    "pebrel-test-missing-shell-executable".into(),
                                    vec![],
                                )),
                                shell_name: None,
                            },
                            None,
                            window,
                            cx,
                        );
                        pane.view.update(cx, |view, _| {
                            let _ = view.install_completion_test_session();
                        });
                        pane
                    })
                    .collect();
                ids = panes.iter().map(|pane| pane.id).collect();
                workspace.tabs.push(WorkspaceTab::Terminal {
                    tree: layout_tree(PaneLayout::Grid, &ids),
                    focused: ids[0],
                    panes,
                    zoomed: false,
                    broadcast: false,
                });
                workspace.tab_meta.push(TabMeta::default());
                workspace
            });
            workspace = Some(entity.clone());
            gpui_component::Root::new(entity, window, cx)
        });
        (workspace.expect("window built the workspace"), window.clone(), ids)
    }

    fn leaves_of(workspace: &Entity<NebulaWorkspace>, cx: &mut gpui::VisualTestContext) -> Vec<Vec<u64>> {
        cx.update(|_, cx| {
            workspace.read(cx).tabs.iter().filter_map(|tab| match tab {
                WorkspaceTab::Terminal { tree, .. } => Some(tree.leaves()),
                _ => None,
            }).collect()
        })
    }

    #[gpui::test]
    fn fewer_panes_close_idle_shells_park_busy_ones_and_more_brings_them_back(
        cx: &mut TestAppContext,
    ) {
        let (workspace, mut window, ids) = grid_of_four(cx);
        window.update(|_, cx| {
            let WorkspaceTab::Terminal { panes, .. } = &workspace.read(cx).tabs[0] else {
                unreachable!()
            };
            panes[1].view.clone().update(cx, |view, _| {
                view.running_program = Some("cargo build".into());
            });
        });
        window.update(|window, cx| {
            workspace.update(cx, |workspace, cx| workspace.apply_ceteris_layout(PaneLayout::Single, window, cx))
        });
        assert_eq!(
            leaves_of(&workspace, &mut window),
            vec![vec![ids[0]], vec![ids[1]]],
            "idle shells 3 and 4 closed, the busy pane moved to its own tab"
        );
        window.update(|window, cx| {
            workspace.update(cx, |workspace, cx| workspace.apply_ceteris_layout(PaneLayout::Cols, window, cx))
        });
        let tabs = leaves_of(&workspace, &mut window);
        assert_eq!(tabs.len(), 1, "the parked tab came back instead of a new shell");
        assert_eq!(tabs[0].len(), 2);
        assert!(tabs[0].contains(&ids[0]) && tabs[0].contains(&ids[1]));
        window.update(|_, cx| {
            let WorkspaceTab::Terminal { focused, .. } = &workspace.read(cx).tabs[0] else {
                unreachable!()
            };
            assert_eq!(*focused, ids[0], "focus stays on the pane that was kept");
        });
    }

    fn rects(tree: &SplitTree<u64>) -> Vec<(u64, (f32, f32, f32, f32))> {
        let layout = tree.layout(pebrel_split::Rect::new(0.0, 0.0, 100.0, 100.0), 1.0, 1.0, 0.0, false);
        layout.panes.iter().map(|(id, r)| (*id, (r.x, r.y, r.w, r.h))).collect()
    }

    #[test]
    fn shapes_match_the_electron_layouts() {
        use PaneLayout::*;
        assert_eq!(layout_tree(Single, &[1]).leaves(), [1]);
        let rows = rects(&layout_tree(Rows, &[1, 2]));
        assert_eq!(rows, [(1, (0.0, 0.0, 100.0, 50.0)), (2, (0.0, 50.0, 100.0, 50.0))]);
        let cols = rects(&layout_tree(Cols, &[1, 2]));
        assert_eq!(cols, [(1, (0.0, 0.0, 50.0, 100.0)), (2, (50.0, 0.0, 50.0, 100.0))]);
        let left = rects(&layout_tree(MainLeft, &[1, 2, 3]));
        assert_eq!(left[0], (1, (0.0, 0.0, 50.0, 100.0)), "one big pane on the left");
        assert_eq!(left[1], (2, (50.0, 0.0, 50.0, 50.0)));
        assert_eq!(left[2], (3, (50.0, 50.0, 50.0, 50.0)));
        let right = rects(&layout_tree(MainRight, &[1, 2, 3]));
        assert!(right.contains(&(1, (0.0, 0.0, 50.0, 50.0))), "two on the left: {right:?}");
        assert!(right.contains(&(2, (0.0, 50.0, 50.0, 50.0))));
        assert!(right.contains(&(3, (50.0, 0.0, 50.0, 100.0))), "one big pane on the right");
        let four = rects(&layout_tree(Grid, &[1, 2, 3, 4]));
        assert_eq!(four.len(), 4);
        assert!(four.iter().all(|(_, (_, _, w, h))| *w == 50.0 && *h == 50.0), "grid");
    }

    #[test]
    fn the_current_layout_survives_dragged_dividers_and_hand_splits_have_none() {
        for layout in PaneLayout::ALL {
            let ids: Vec<u64> = (1..=layout.panes() as u64).collect();
            let mut tree = layout_tree(layout, &ids);
            if let Some(SplitTree::Split { ratio, .. }) = tree.node_mut(&[]) {
                *ratio = 0.3;
            }
            assert_eq!(current_layout(&tree), Some(layout));
        }
        let mut odd = SplitTree::leaf(1u64);
        odd.split_leaf(1, 2, SplitDirection::TopBottom, 0.5);
        odd.split_leaf(2, 3, SplitDirection::TopBottom, 0.5);
        assert_eq!(current_layout(&odd), None, "three rows is no picker layout");
    }
}
