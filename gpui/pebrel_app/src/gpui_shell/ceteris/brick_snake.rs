//! The snake (贪吃蛇) above the launch buttons of the new tab page: draws
//! `crate::ceteris::brick_snake::Game` and runs its timer. It only decorates:
//! it plays by itself and takes no clicks, keys or focus.
//!
//! The view redraws once per step, not per frame, not during a nap and not
//! while the window is in the background: an open page must not keep the GPU
//! busy. With reduced motion the snake stays asleep.
//!
//! Do not put rules here; they are tested in `crate::ceteris::brick_snake`.

use gpui::{
    App, AppContext as _, Bounds, Context, Corners, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Styled as _, Subscription, Task, Window,
    canvas, div, fill, point, px, size,
};
use gpui_component::ActiveTheme as _;

use crate::ceteris::brick_snake::{Cell, Direction, FIELD_H, FIELD_W, Game, Phase};

/// Largest and smallest cell edge; under the smallest the page leaves it out.
const CELL_MAX: f32 = 10.0;
const CELL_MIN: f32 = 4.0;
/// Part of a cell a brick fills, and a body piece of the snake.
const BRICK: f32 = 0.84;
const BODY: f32 = 0.96;
/// Strength of the mark an eaten brick leaves.
const SOCKET: f32 = 0.13;

/// Cell edge for a column `width` wide: whole pixels, so bricks stay even.
fn cell_size(width: f32) -> Option<f32> {
    let cell = (width / f32::from(FIELD_W)).floor().min(CELL_MAX);
    (cell >= CELL_MIN).then_some(cell)
}

pub(super) struct BrickSnake {
    game: Game,
    cell: f32,
    timer: Option<Task<()>>,
    _activation: Subscription,
}

/// The snake for a page column `width` wide, or `None` when it is too narrow.
/// It lives as long as the page is shown, so each opening starts with a meal.
pub(super) fn snake(width: f32, window: &mut Window, cx: &mut App) -> Option<Entity<BrickSnake>> {
    let cell = cell_size(width)?;
    let holder = window.use_keyed_state("ceteris-brick-snake", cx, |window, cx| {
        cx.new(|cx| BrickSnake::new(cell, window, cx))
    });
    let view = holder.read(cx).clone();
    view.update(cx, |view, _| view.cell = cell);
    Some(view)
}

impl BrickSnake {
    fn new(cell: f32, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let activation = cx.observe_window_activation(window, |view, window, cx| {
            view.schedule(window.is_window_active(), cx);
        });
        let mut game = Game::new();
        if !cx.reduce_motion() {
            game.wake();
        }
        let mut view = Self { game, cell, timer: None, _activation: activation };
        view.schedule(window.is_window_active(), cx);
        view
    }

    /// Waits for the next step, or stops the snake where it is when `active`
    /// is off. Replaces the running timer, so there is never more than one.
    fn schedule(&mut self, active: bool, cx: &mut Context<Self>) {
        let wait = self.game.interval();
        self.timer = (active && !cx.reduce_motion()).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                // Err: the page closed before the step.
                let _ = this.update(cx, |view, cx| {
                    view.game.step();
                    view.schedule(true, cx);
                    cx.notify();
                });
            })
        });
    }
}

/// What the canvas needs for one picture.
struct Picture {
    word: Vec<(Cell, bool)>,
    snake: Vec<Cell>,
    direction: Direction,
    asleep: bool,
    brick: Hsla,
    skin: Hsla,
    eye: Hsla,
    pupil: Hsla,
}

/// A square of `edge` cells around the point (`x`, `y`) in cells.
fn square(
    origin: gpui::Point<Pixels>,
    cell: f32,
    (x, y): (f32, f32),
    edge: f32,
    round: f32,
    color: Hsla,
    window: &mut Window,
) {
    let corner = point(px((x - edge / 2.0) * cell), px((y - edge / 2.0) * cell));
    let bounds = Bounds { origin: origin + corner, size: size(px(edge * cell), px(edge * cell)) };
    let mut quad = fill(bounds, color);
    quad.corner_radii = Corners::all(px(edge * cell * round));
    window.paint_quad(quad);
}

impl Picture {
    fn paint(&self, bounds: Bounds<Pixels>, cell: f32, window: &mut Window) {
        let origin = bounds.origin;
        let middle = |(x, y): Cell| (f32::from(x) + 0.5, f32::from(y) + 0.5);
        for &(at, there) in &self.word {
            let color = if there { self.brick } else { self.brick.opacity(SOCKET) };
            square(origin, cell, middle(at), BRICK, 0.2, color, window);
        }
        // Tail first, so the head lies on top. The tail thins out.
        let last = self.snake.len() - 1;
        for (ix, &at) in self.snake.iter().enumerate().skip(1).rev() {
            let edge = BODY - 0.14 * (3usize.saturating_sub(last - ix)) as f32;
            square(origin, cell, middle(at), edge, 0.3, self.skin, window);
        }
        let head = middle(self.snake[0]);
        square(origin, cell, head, 1.5, 0.35, self.skin, window);
        let (dx, dy) = self.direction.delta();
        let (dx, dy) = (f32::from(dx), f32::from(dy));
        for side in [-1.0, 1.0] {
            // Ahead of the middle and to each side of the way it looks.
            let eye = (head.0 + dx * 0.2 - dy * side * 0.36, head.1 + dy * 0.2 + dx * side * 0.36);
            if self.asleep {
                square(origin, cell, eye, 0.2, 0.5, self.eye, window);
            } else {
                square(origin, cell, eye, 0.56, 0.5, self.eye, window);
                let pupil = (eye.0 + dx * 0.1, eye.1 + dy * 0.1);
                square(origin, cell, pupil, 0.28, 0.5, self.pupil, window);
            }
        }
    }
}

impl Render for BrickSnake {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let cell = self.cell;
        let picture = Picture {
            word: self.game.word().collect(),
            snake: self.game.snake().iter().copied().collect(),
            direction: self.game.direction(),
            asleep: self.game.phase() == Phase::Napping,
            brick: theme.primary,
            skin: theme.success,
            eye: theme.background,
            pupil: theme.foreground,
        };
        div()
            .debug_selector(|| "ceteris-brick-snake".into())
            .w_full()
            .flex()
            .justify_center()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| picture.paint(bounds, cell, window),
                )
                .w(px(cell * f32::from(FIELD_W)))
                .h(px(cell * f32::from(FIELD_H))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::cell_size;

    #[test]
    fn cells_are_whole_pixels_and_a_narrow_page_has_no_snake() {
        assert_eq!(cell_size(624.0), Some(10.0));
        assert_eq!(cell_size(400.0), Some(6.0));
        assert_eq!(cell_size(200.0), None);
    }
}
