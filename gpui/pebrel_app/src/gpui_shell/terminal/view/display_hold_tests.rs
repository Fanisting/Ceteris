//! Display hold rules: one test per arrow of the state picture in `display_hold.rs`.

use super::display_hold::HoldInput;
use super::startup_tests::open;
use super::*;
use gpui::Entity;
use gpui::{TestAppContext, VisualTestContext};
use pebrel_terminal::event_loop::Msg;
use std::sync::mpsc::Receiver;

const FONT: Pixels = px(16.0);
const DESKTOP: Size<Pixels> = Size { width: px(2560.0), height: px(1440.0) };
const PHONE: Size<Pixels> = Size { width: px(1000.0), height: px(1600.0) };
const WIDE: Size<Pixels> = Size { width: px(1600.0), height: px(800.0) };
const NARROW: Size<Pixels> = Size { width: px(900.0), height: px(1500.0) };

/// One frame of the element with a font whose cells are half as wide as its size.
fn frame(
    view: &Entity<TerminalView>,
    window: &mut VisualTestContext,
    display: Size<Pixels>,
    content: Size<Pixels>,
) -> (usize, usize, f32) {
    let measure = |size: Pixels| (size.as_f32() * 0.5, size.as_f32() * 1.25);
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.remember_desktop_grid(Some(display), &[display]);
            let input = HoldInput { content, displays: &[display], font_size: FONT, scale: 1.0 };
            let content = view.hold_desktop_grid(input, measure, cx);
            let (advance, height) = measure(view.font_size);
            let cell = view.cell_width_for_advance(advance, 1.0);
            let line = view.line_height_for_metrics(height, 1.0);
            view.set_layout(point(px(0.0), px(0.0)), cell, line, content, 1.0, cx);
            (view.cols, view.rows, view.font_size.as_f32())
        })
    })
}

fn settle(window: &mut VisualTestContext) {
    window.run_until_parked();
    window.executor().advance_clock(std::time::Duration::from_millis(500));
    window.run_until_parked();
}

/// Grid sizes the agent or the local grid was told about.
fn sizes(receiver: &Receiver<Msg>) -> Vec<(usize, usize)> {
    receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Resize(size) | Msg::ResizeGrid(size) => {
                Some((usize::from(size.num_cols), usize::from(size.num_lines)))
            },
            _ => None,
        })
        .collect()
}

/// A terminal that has settled on the desktop.
fn at_desktop(
    cx: &mut TestAppContext,
) -> (Entity<TerminalView>, &mut VisualTestContext, Receiver<Msg>, (usize, usize)) {
    let (view, window, receiver) = open(cx);
    window.update(|_, cx| view.update(cx, |view, _| view.mark_structural_resize()));
    let (cols, rows, _) = frame(&view, window, DESKTOP, WIDE);
    settle(window);
    frame(&view, window, DESKTOP, WIDE);
    sizes(&receiver);
    (view, window, receiver, (cols, rows))
}

#[gpui::test]
fn a_smaller_display_keeps_the_grid_and_the_return_restores_the_font(cx: &mut TestAppContext) {
    let (view, window, receiver, grid) = at_desktop(cx);
    let (cols, rows, font) = frame(&view, window, PHONE, NARROW);
    assert_eq!((cols, rows), grid);
    assert!(font < FONT.as_f32(), "the text shrinks instead of the grid");
    settle(window);
    let (cols, rows, font) = frame(&view, window, DESKTOP, WIDE);
    settle(window);
    assert_eq!((cols, rows, font), (grid.0, grid.1, FONT.as_f32()));
    assert!(sizes(&receiver).iter().all(|size| *size == grid), "the agent never saw a new grid");
}

#[gpui::test]
fn a_smaller_window_on_the_same_display_still_resizes_the_agent(cx: &mut TestAppContext) {
    let (view, window, receiver, grid) = at_desktop(cx);
    let (cols, rows, font) = frame(&view, window, DESKTOP, NARROW);
    settle(window);
    assert_ne!((cols, rows), grid);
    assert_eq!(font, FONT.as_f32());
    assert_eq!(sizes(&receiver).last(), Some(&(cols, rows)));
}

#[gpui::test]
fn a_window_that_stays_small_after_the_return_is_released(cx: &mut TestAppContext) {
    let (view, window, _receiver, grid) = at_desktop(cx);
    frame(&view, window, PHONE, NARROW);
    let (cols, rows, _) = frame(&view, window, DESKTOP, NARROW);
    assert_eq!((cols, rows), grid, "the window gets time to grow back");
    window.run_until_parked();
    window.executor().advance_clock(std::time::Duration::from_secs(3));
    window.run_until_parked();
    let (cols, _, font) = frame(&view, window, DESKTOP, NARROW);
    assert!(cols < grid.0);
    assert_eq!(font, FONT.as_f32());
}

#[gpui::test]
fn a_display_too_small_to_read_resizes_and_keeps_the_desktop_grid(cx: &mut TestAppContext) {
    let (view, window, _receiver, grid) = at_desktop(cx);
    let tiny = gpui::size(px(300.0), px(600.0));
    let (cols, _, font) = frame(&view, window, tiny, tiny);
    assert!(cols < grid.0);
    assert_eq!(font, FONT.as_f32());
    settle(window);
    frame(&view, window, tiny, tiny);
    let (cols, rows, _) = frame(&view, window, PHONE, NARROW);
    assert_eq!((cols, rows), grid, "a readable display goes back to the desktop grid");
}
