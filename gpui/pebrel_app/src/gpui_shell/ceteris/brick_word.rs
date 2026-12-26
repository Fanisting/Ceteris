//! The word "ceteris" in small bricks above the launch buttons of the new tab
//! page. The letters stay still; the dot of the "i" is a firework.
//!
//! ```text
//! rest --> climb --> burst (sparks open, sink and fade) --> the dot fades back in --> rest
//! ```
//!
//! It only decorates: no clicks, no keys, no focus. It draws frames only
//! during the show, about two seconds in every eight, and none while the
//! window is in the background: an open page must not keep the GPU busy. With
//! reduced motion the dot stays where it is.
//!
//! Do not move the letters: the user had a snake that ate them removed.

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Bounds, Context, Corners, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Styled as _, Subscription, Task, Window,
    canvas, div, fill, point, px, size,
};
use gpui_component::ActiveTheme as _;

use crate::gpui_shell::motion::{DECOR_FRAME, silk, still};

/// Largest and smallest brick cell; under the smallest the page leaves it out.
const CELL_MAX: f32 = 10.0;
const CELL_MIN: f32 = 4.0;
/// Part of a cell a brick fills, and its corner radius as part of the brick.
const BRICK: f32 = 0.84;
const ROUND: f32 = 0.2;
/// Half size letters, `#` is two by two bricks. Same shapes for the row count:
/// six rows, the first only for the "t" and the dot of the "i".
const LETTERS: [[&str; 6]; 7] = [
    ["....", "####", "#...", "#...", "#...", "####"],
    ["....", "####", "#..#", "####", "#...", "####"],
    ["#..", "###", "#..", "#..", "#..", "###"],
    ["....", "####", "#..#", "####", "#...", "####"],
    ["....", "####", "#..#", "#...", "#...", "#..."],
    ["#", ".", "#", "#", "#", "#"],
    ["....", "####", "#...", "####", "...#", "####"],
];
/// Size of the word in cells, with one empty column between letters.
const WORD_W: u16 = 54;
const WORD_H: u16 = 12;
/// Free rows above the word for the firework. The highest sparks go a little
/// further, into the padding of the page.
const SKY: u16 = 5;
/// Middle of the dot of the "i", in cells of the word.
const DOT: (f32, f32) = (44.0, 1.0);

/// Seconds: one round, and the parts of the show inside it.
const ROUND_SECS: f32 = 8.0;
const CLIMB_AT: f32 = 0.7;
const BURST_AT: f32 = CLIMB_AT + 0.6;
const BURST_SECS: f32 = 1.4;
const BACK_AT: f32 = BURST_AT + 0.9;
const BACK_SECS: f32 = 0.6;
const SHOW_END: f32 = BURST_AT + BURST_SECS + 0.3;
/// How high the dot climbs, how far the sparks fly and sink, in cells.
const CLIMB: f32 = 4.5;
const REACH: f32 = 5.0;
const SINK: f32 = 2.5;
const OUTER: usize = 14;
const INNER: usize = 7;

/// Column and row of every brick, and whether it belongs to the dot.
fn bricks() -> Vec<(u16, u16, bool)> {
    let mut left = 0;
    let mut cells = Vec::new();
    for letter in LETTERS {
        for (y, line) in (0..).step_by(2).zip(letter) {
            for (x, mark) in (left..).step_by(2).zip(line.bytes()) {
                if mark == b'#' {
                    let dot = y == 0 && letter[0].len() == 1;
                    cells.extend(
                        [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].map(|(x, y)| (x, y, dot)),
                    );
                }
            }
        }
        left += letter[0].len() as u16 * 2 + 1;
    }
    cells
}

/// Cell edge for a column `width` wide: whole pixels, so bricks stay even.
fn cell_size(width: f32) -> Option<f32> {
    let cell = (width / f32::from(WORD_W)).floor().min(CELL_MAX);
    (cell >= CELL_MIN).then_some(cell)
}

/// The dot `at` seconds into the round: how far it climbed in cells, its size
/// as a part of its usual one, and its opacity.
fn dot(at: f32) -> (f32, f32, f32) {
    if at < CLIMB_AT {
        (0.0, 1.0, 1.0)
    } else if at < BURST_AT {
        let up = silk((at - CLIMB_AT) / (BURST_AT - CLIMB_AT));
        (CLIMB * up, 1.0 - 0.55 * up, 1.0)
    } else {
        let back = silk(((at - BACK_AT) / BACK_SECS).clamp(0.0, 1.0));
        (0.0, 0.6 + 0.4 * back, back)
    }
}

/// Spark `index` at progress `t` (0 to 1) of the burst: its place from the
/// middle of the burst in cells (y down), its edge in cells and its opacity.
fn spark(index: usize, t: f32) -> ((f32, f32), f32, f32) {
    let (turn, reach) = if index < OUTER {
        (index as f32 / OUTER as f32, REACH)
    } else {
        ((index - OUTER) as f32 / INNER as f32 + 0.04, REACH * 0.55)
    };
    let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
    let out = reach * silk(t);
    let fade = ((t - 0.35) / 0.65).clamp(0.0, 1.0);
    ((cos * out, sin * out + SINK * t * t), 0.7 - 0.4 * t, 1.0 - fade * fade)
}

/// How long to wait before the next picture, `at` seconds into the round.
fn next_picture(at: f32) -> Duration {
    if at < CLIMB_AT {
        Duration::from_secs_f32(CLIMB_AT - at).max(DECOR_FRAME)
    } else if at < SHOW_END {
        DECOR_FRAME
    } else {
        Duration::from_secs_f32(ROUND_SECS + CLIMB_AT - at)
    }
}

pub(super) struct BrickWord {
    cell: f32,
    /// Start of the first round, `None` while the dot rests for good (reduced
    /// motion, or a window in the background).
    started: Option<Instant>,
    timer: Option<Task<()>>,
    _activation: Subscription,
}

/// The word for a page column `width` wide, or `None` when it is too narrow.
/// It lives as long as the page is shown, so each opening starts a new round.
pub(super) fn word(width: f32, window: &mut Window, cx: &mut App) -> Option<Entity<BrickWord>> {
    let cell = cell_size(width)?;
    let holder = window.use_keyed_state("ceteris-brick-word", cx, |window, cx| {
        cx.new(|cx| BrickWord::new(cell, window, cx))
    });
    let view = holder.read(cx).clone();
    view.update(cx, |view, _| view.cell = cell);
    Some(view)
}

impl BrickWord {
    fn new(cell: f32, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let activation = cx.observe_window_activation(window, |view, window, cx| {
            view.play(window.is_window_active(), cx);
            cx.notify();
        });
        let mut view = Self { cell, started: None, timer: None, _activation: activation };
        view.play(window.is_window_active(), cx);
        view
    }

    /// Starts a new round, or puts the dot back and stops.
    fn play(&mut self, active: bool, cx: &mut Context<Self>) {
        self.started = (active && !still(cx)).then(|| cx.background_executor().now());
        self.schedule(cx);
    }

    /// Seconds into the current round; 0 while resting for good.
    fn at(&self, cx: &App) -> f32 {
        let now = cx.background_executor().now();
        self.started.map_or(0.0, |started| {
            now.saturating_duration_since(started).as_secs_f32() % ROUND_SECS
        })
    }

    /// Replaces the running timer, so there is never more than one.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        let wait = next_picture(self.at(cx));
        self.timer = self.started.map(|_| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                // Err: the page closed before the next picture.
                let _ = this.update(cx, |view, cx| {
                    view.schedule(cx);
                    cx.notify();
                });
            })
        });
    }
}

/// A square of `edge` cells around `middle`, both in cells of the word.
fn square(
    bounds: Bounds<Pixels>,
    cell: f32,
    middle: (f32, f32),
    edge: f32,
    color: Hsla,
    window: &mut Window,
) {
    let left = (middle.0 - edge / 2.0) * cell;
    let top = (f32::from(SKY) + middle.1 - edge / 2.0) * cell;
    let edge = px(edge * cell);
    let brick = Bounds { origin: bounds.origin + point(px(left), px(top)), size: size(edge, edge) };
    let mut quad = fill(brick, color);
    quad.corner_radii = Corners::all(edge * ROUND);
    window.paint_quad(quad);
}

/// `colors`: the bricks first, then the other spark colours.
fn paint(bounds: Bounds<Pixels>, cell: f32, at: f32, colors: [Hsla; 3], window: &mut Window) {
    let (up, scale, opacity) = dot(at);
    for (x, y, in_dot) in bricks() {
        let (x, y) = (f32::from(x) + 0.5, f32::from(y) + 0.5);
        if !in_dot {
            square(bounds, cell, (x, y), BRICK, colors[0], window);
        } else if opacity > 0.0 {
            let place = (DOT.0 + (x - DOT.0) * scale, DOT.1 - up + (y - DOT.1) * scale);
            square(bounds, cell, place, BRICK * scale, colors[0].opacity(opacity), window);
        }
    }
    if at > CLIMB_AT && at < BURST_AT {
        // The tail: where the dot was a moment ago, thinner and paler.
        for step in 1..=5u8 {
            let back = f32::from(step);
            let (was, ..) = dot((at - back * 0.035).max(CLIMB_AT));
            let color = colors[2].opacity(0.6 - 0.1 * back);
            if up - was > 0.2 {
                let place = (DOT.0, DOT.1 - was + 0.6);
                square(bounds, cell, place, 0.7 - 0.09 * back, color, window);
            }
        }
    }
    let t = (at - BURST_AT) / BURST_SECS;
    if (0.0..1.0).contains(&t) {
        for index in 0..OUTER + INNER {
            let ((dx, dy), edge, opacity) = spark(index, t);
            let color = colors[index % colors.len()].opacity(opacity);
            square(bounds, cell, (DOT.0 + dx, DOT.1 - CLIMB + dy), edge, color, window);
        }
    }
}

impl Render for BrickWord {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (cell, at) = (self.cell, self.at(cx));
        let theme = cx.theme();
        let colors = [theme.primary, theme.success, theme.warning];
        div().debug_selector(|| "ceteris-brick-word".into()).w_full().flex().justify_center().child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| paint(bounds, cell, at, colors, window),
            )
            .w(px(cell * f32::from(WORD_W)))
            .h(px(cell * f32::from(SKY + WORD_H))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_fills_its_box_and_only_the_i_has_a_dot() {
        let cells = bricks();
        assert_eq!(cells.iter().map(|cell| cell.0).max(), Some(WORD_W - 1));
        assert_eq!(cells.iter().map(|cell| cell.1).max(), Some(WORD_H - 1));
        let dot: Vec<_> = cells.iter().filter(|cell| cell.2).map(|cell| (cell.0, cell.1)).collect();
        assert_eq!(dot, [(43, 0), (44, 0), (43, 1), (44, 1)]);
    }

    #[test]
    fn cells_are_whole_pixels_and_a_narrow_page_has_no_word() {
        assert_eq!(cell_size(624.0), Some(10.0));
        assert_eq!(cell_size(400.0), Some(7.0));
        assert_eq!(cell_size(200.0), None);
    }

    #[test]
    fn the_dot_climbs_bursts_and_is_back_before_the_page_rests() {
        assert_eq!(dot(0.0), (0.0, 1.0, 1.0));
        assert!(dot(BURST_AT - 0.01).0 > CLIMB * 0.95);
        assert_eq!(dot(BURST_AT).2, 0.0);
        assert_eq!(dot(SHOW_END), (0.0, 1.0, 1.0));
        assert_eq!(spark(0, 1.0).2, 0.0, "sparks are gone at the end");
    }

    #[test]
    fn frames_are_drawn_only_during_the_show() {
        assert_eq!(next_picture(BURST_AT), DECOR_FRAME);
        assert!(next_picture(SHOW_END) > Duration::from_secs(5));
    }
}
