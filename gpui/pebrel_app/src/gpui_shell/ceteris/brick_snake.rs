//! The snake (贪吃蛇) above the launch buttons of the new tab page: draws
//! `crate::ceteris::brick_snake::Game`, runs its timer and takes the keys.
//!
//! It plays by itself once when the page opens, then sleeps. A click starts a
//! game: arrow keys or WASD steer, Space pauses, Escape stops. The keys only
//! count while the field has focus, so nothing here is an app shortcut, and
//! losing focus or a click elsewhere pauses.
//!
//! The view redraws once per step, not per frame, and not at all while the
//! snake sleeps: an open page must not keep the GPU busy. With reduced motion
//! there is no demo; a game the user starts still runs.
//!
//! Do not put rules here; they are tested in `crate::ceteris::brick_snake`.

use gpui::{
    App, AppContext as _, Bounds, ClickEvent, Context, Corners, Entity, FocusHandle, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, canvas,
    div, fill, point, px, size,
};
use gpui_component::{ActiveTheme as _, v_flex};

use crate::ceteris::brick_snake::{Cell, Direction, FIELD_H, FIELD_W, Game, Phase};
use crate::i18n::Message;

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
    focus: FocusHandle,
    cell: f32,
    timer: Option<Task<()>>,
    _focus_out: Subscription,
}

/// The snake for a page column `width` wide, or `None` when it is too narrow.
/// It lives as long as the page is shown, so each opening plays the demo once.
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
        let focus = cx.focus_handle();
        let focus_out = cx.on_focus_out(&focus, window, |view, _, _, cx| {
            view.pause(cx);
        });
        let mut game = Game::new();
        if !cx.reduce_motion() {
            game.demo();
        }
        let mut view = Self { game, focus, cell, timer: None, _focus_out: focus_out };
        view.schedule(cx);
        view
    }

    /// Waits for the next step. Replaces the running timer, so there is one.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        self.timer = self.game.interval().map(|wait| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                // Err: the page closed before the step.
                let _ = this.update(cx, |view, cx| {
                    view.game.step();
                    view.schedule(cx);
                    cx.notify();
                });
            })
        });
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        self.game.set_paused(true);
        cx.notify();
    }

    fn click(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        match self.game.phase() {
            Phase::Playing => return,
            Phase::Paused => self.game.set_paused(false),
            _ => self.game.play(),
        }
        self.schedule(cx);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return;
        }
        let phase = self.game.phase();
        let key = event.keystroke.key.as_str();
        match (key, phase) {
            ("space", Phase::Playing) => self.game.set_paused(true),
            ("space", Phase::Paused) => self.game.set_paused(false),
            ("space" | "enter", Phase::Crashed | Phase::Won | Phase::Resting) => self.game.play(),
            ("escape", Phase::Playing | Phase::Paused | Phase::Crashed | Phase::Won) => {
                self.game.rest();
            },
            _ => {
                let Some(direction) = Direction::from_key(key) else { return };
                if phase == Phase::Playing {
                    self.game.turn(direction);
                }
                // The timer keeps its pace: a turn must not delay the step.
                cx.stop_propagation();
                return;
            },
        }
        self.schedule(cx);
        cx.stop_propagation();
        cx.notify();
    }

    fn caption(&self, cx: &App) -> String {
        let language = crate::gpui_shell::config::ui_language(cx);
        let count = self.game.score().to_string();
        let scored = |message| language.format(message, &[("count", &count)]);
        match self.game.phase() {
            Phase::Resting | Phase::Demo | Phase::Homing => {
                language.text(Message::CeterisNewTabPageSnakeStart).to_string()
            },
            Phase::Playing => scored(Message::CeterisNewTabPageSnakePlaying),
            Phase::Paused => scored(Message::CeterisNewTabPageSnakePaused),
            Phase::Crashed => scored(Message::CeterisNewTabPageSnakeCrashed),
            Phase::Won => language.text(Message::CeterisNewTabPageSnakeWon).to_string(),
        }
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
            asleep: matches!(self.game.phase(), Phase::Resting | Phase::Crashed),
            brick: theme.primary,
            skin: theme.success,
            eye: theme.background,
            pupil: theme.foreground,
        };
        let muted = theme.muted_foreground;
        let caption = SharedString::from(self.caption(cx));
        v_flex()
            .id("ceteris-brick-snake")
            .debug_selector(|| "ceteris-brick-snake".into())
            .w_full()
            .items_center()
            .gap(px(super::look::TITLE_GAP))
            .cursor_pointer()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, event, _, cx| view.key(event, cx)))
            // An empty part of the page takes no focus, so a click there has
            // to pause by itself.
            .on_mouse_down_out(cx.listener(|view, _, _, cx| view.pause(cx)))
            .on_click(cx.listener(|view, event: &ClickEvent, window, cx| {
                // Space and Enter also arrive as clicks; `key` handles them,
                // and a second answer would undo a pause.
                if !event.is_keyboard() {
                    view.click(window, cx);
                }
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| picture.paint(bounds, cell, window),
                )
                .w(px(cell * f32::from(FIELD_W)))
                .h(px(cell * f32::from(FIELD_H))),
            )
            .child(div().text_size(px(12.0)).text_color(muted).child(caption))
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
