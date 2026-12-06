//! Ceteris split layout picker (features/split-pane-resize.md, 软件定义书 6.4):
//! four buttons at the bottom right of a terminal tab choose 1, 2, 3 (one big
//! plus two) or 4 (grid) panes.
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
use pebrel_split::{SplitNav, SplitTree};

/// Busy panes a layout change moved to their own tabs, keyed by window and
/// the pane that stayed, so picking more panes brings them back.
#[derive(Default)]
struct Parked(HashMap<(gpui::EntityId, u64), Vec<u64>>);

impl gpui::Global for Parked {}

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
            *tree = layout_tree(&leaves);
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
                    tree: layout_tree(&ids),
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
            workspace.update(cx, |workspace, cx| workspace.apply_ceteris_layout(1, window, cx))
        });
        assert_eq!(
            leaves_of(&workspace, &mut window),
            vec![vec![ids[0]], vec![ids[1]]],
            "idle shells 3 and 4 closed, the busy pane moved to its own tab"
        );
        window.update(|window, cx| {
            workspace.update(cx, |workspace, cx| workspace.apply_ceteris_layout(2, window, cx))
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
