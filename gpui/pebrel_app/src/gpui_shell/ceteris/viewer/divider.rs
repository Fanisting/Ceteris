//! The line between a file and the terminal beside it ([`Placement::Half`]):
//! drag it to share the width differently, double click for even halves.
//!
//! Key design:
//! - Like the line between split terminals, a drag only moves a coloured line;
//!   both sides take their new width when it is let go, so the terminal and
//!   the program in it are resized once.
//! - The share belongs to the pane and lasts until Ceteris quits: closing a
//!   file and opening another there keeps it.
//! - Moves and the release are listened to on the window, not on the line, so
//!   a drag that leaves the area still ends.
//!
//! Do not store pixels here: a share survives a window of another size.
//!
//! [`Placement::Half`]: crate::ceteris::file_viewer::Placement::Half

use std::collections::HashMap;

use gpui::{
    AnyElement, App, DispatchPhase, Global, InteractiveElement as _, IntoElement as _, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Styled as _, canvas, div, px,
    relative,
};
use gpui_component::ActiveTheme as _;

use crate::ceteris::file_viewer::{HALF, file_share};

/// How far the line can be grabbed over the file and over the terminal. Less
/// over the file, whose scroll bar runs along this edge.
const GRAB_FILE: f32 = 2.0;
const GRAB_TERMINAL: f32 = 7.0;

#[derive(Default)]
struct Dividers {
    /// Share of the width the file takes, by pane; [`HALF`] when missing.
    shares: HashMap<u64, f32>,
    /// The pane whose line is held, and where the line is now.
    held: Option<(u64, f32)>,
}

impl Global for Dividers {}

/// The share of the width the file beside `pane_id` takes.
pub(super) fn share(pane_id: u64, cx: &App) -> f32 {
    cx.try_global::<Dividers>()
        .and_then(|dividers| dividers.shares.get(&pane_id).copied())
        .unwrap_or(HALF)
}

/// Let go without a change, for a viewer that closes during a drag.
pub(super) fn release(pane_id: u64, cx: &mut App) {
    if held(pane_id, cx).is_some() {
        cx.global_mut::<Dividers>().held = None;
    }
}

fn held(pane_id: u64, cx: &App) -> Option<f32> {
    let (pane, share) = cx.try_global::<Dividers>()?.held?;
    (pane == pane_id).then_some(share)
}

fn commit(pane_id: u64, cx: &mut App) {
    let dividers = cx.global_mut::<Dividers>();
    if let Some((_, share)) = dividers.held.take() {
        dividers.shares.insert(pane_id, share);
    }
}

/// The grab area on the line, and the coloured line while it is held. Lay it
/// over the whole area the file and the terminal share.
pub(super) fn render(pane_id: u64, cx: &App) -> AnyElement {
    let share = share(pane_id, cx);
    let held = held(pane_id, cx);
    let line = cx.theme().primary;
    let grab = div()
        .debug_selector(|| "ceteris-viewer-divider".to_owned())
        .absolute()
        .top_0()
        .h_full()
        .left(relative(share))
        .ml(px(-GRAB_FILE))
        .w(px(GRAB_FILE + GRAB_TERMINAL))
        .occlude()
        .cursor_col_resize()
        .group("ceteris-viewer-divider")
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .left(px(GRAB_FILE - 1.0))
                .w(px(2.0))
                .group_hover("ceteris-viewer-divider", move |mark| mark.bg(line.opacity(0.6))),
        )
        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
            let dividers = cx.default_global::<Dividers>();
            if event.click_count >= 2 {
                dividers.held = None;
                dividers.shares.remove(&pane_id);
            } else {
                let share = dividers.shares.get(&pane_id).copied().unwrap_or(HALF);
                dividers.held = Some((pane_id, share));
            }
            gpui_component::GlobalState::suppress_text_selection(cx);
            cx.stop_propagation();
            window.refresh();
        });
    let layer = div().absolute().inset_0().child(grab);
    let Some(at) = held else { return layer.into_any_element() };
    let follow = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let view = window.current_view();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Capture || self::held(pane_id, cx).is_none() {
                    return;
                }
                if event.pressed_button == Some(MouseButton::Left) {
                    let x = f32::from(event.position.x - bounds.left());
                    let share = file_share(x, f32::from(bounds.size.width));
                    cx.global_mut::<Dividers>().held = Some((pane_id, share));
                } else {
                    // Let go where no window could tell us.
                    commit(pane_id, cx);
                }
                cx.stop_propagation();
                cx.notify(view);
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture
                    && event.button == MouseButton::Left
                    && self::held(pane_id, cx).is_some()
                {
                    commit(pane_id, cx);
                    cx.stop_propagation();
                    cx.notify(view);
                }
            });
        },
    )
    .absolute()
    .inset_0();
    layer
        // Keeps the resize cursor and holds hover effects off both sides.
        .child(div().absolute().inset_0().occlude().cursor_col_resize())
        .child(
            div().absolute().top_0().h_full().left(relative(at)).ml(px(-1.0)).w(px(2.0)).bg(line),
        )
        .child(follow)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, Context, IntoElement, Modifiers, Render, Window, point, size};

    use super::*;
    use crate::ceteris::file_viewer::Placement;
    use crate::gpui_shell::ceteris::viewer::{open_beside, place};

    const PANE: u64 = 31;

    struct Beside;

    impl Render for Beside {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let terminal =
                div().size_full().debug_selector(|| "terminal".to_owned()).into_any_element();
            div().size_full().child(place(PANE, Placement::Half, terminal, cx))
        }
    }

    #[gpui::test]
    fn dragging_the_line_shares_the_width_and_a_double_click_evens_it(
        cx: &mut gpui::TestAppContext,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.txt");
        std::fs::write(&file, "text").unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::math_view::register(cx);
            crate::gpui_shell::file_editor::init(cx);
        });
        let (view, cx) = cx.add_window_view(|_, _| Beside);
        cx.simulate_resize(size(px(1000.0), px(600.0)));
        cx.update(|window, cx| open_beside(PANE, vec![file], window, cx));
        // Past the opening slide.
        cx.executor().advance_clock(std::time::Duration::from_secs(2));
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let terminal = |cx: &mut gpui::VisualTestContext| {
            let bounds = cx.debug_bounds("terminal").unwrap();
            (f32::from(bounds.left()).round(), f32::from(bounds.size.width).round())
        };
        assert_eq!(terminal(cx), (500.0, 500.0));

        let none = Modifiers::default();
        cx.simulate_mouse_down(point(px(502.0), px(300.0)), MouseButton::Left, none);
        cx.simulate_mouse_move(point(px(700.0), px(300.0)), MouseButton::Left, none);
        cx.run_until_parked();
        assert_eq!(terminal(cx), (500.0, 500.0), "only the line moves during the drag");
        cx.simulate_mouse_up(point(px(700.0), px(300.0)), MouseButton::Left, none);
        cx.run_until_parked();
        assert_eq!(terminal(cx), (700.0, 300.0));

        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(702.0), px(300.0)),
            modifiers: none,
            click_count: 2,
            first_mouse: false,
        });
        cx.run_until_parked();
        assert_eq!(terminal(cx), (500.0, 500.0));
    }
}
