//! The title bar pebble as a GPUI element (ADR-027). Mood rules live in
//! `crate::ceteris::pebble`.
//!
//! Hooks:
//! - `terminal/view/ceteris_phase.rs` reports every pane's phase through
//!   [`observe`] from the 1 Hz agent watchdog;
//! - `workspace/sidebar.rs` puts [`title_pebble`] first in the title bar's
//!   right controls. It takes no clicks and the window still drags through it.
//!
//! Shown only while both Settings switches are on (celebrations and pebble;
//! the pebble is off by default). It costs no frames while it dozes or
//! watches; a smile hops once (500 ms), skipped under reduced motion, and the
//! face changes back when the smile ends.
//!
//! Do not add clicks, bubbles or sounds: it is a quiet companion.

use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Global, Hsla, InteractiveElement as _,
    IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, canvas, div, point, px,
};
use gpui_component::ActiveTheme as _;

use crate::ceteris::agent_phase::AgentPhase;
use crate::ceteris::pebble::{Mood, Pebble, SMILE};

const SIZE: f32 = 16.0;
const HOP: Duration = Duration::from_millis(500);
/// Blush of the smiling face (`--color-accent-secondary` default).
const BLUSH: u32 = 0xff7aa8;

#[derive(Default)]
struct PebbleGlobal(Pebble);
impl Global for PebbleGlobal {}

/// One pane's phase, from the agent watchdog. Redraws every window when the
/// mood changes, and once more when a smile ends.
pub(crate) fn observe(pane: u64, phase: Option<AgentPhase>, cx: &mut App) {
    let now = Instant::now();
    let pebble = &mut cx.default_global::<PebbleGlobal>().0;
    let smile_before = pebble.smile_until();
    if !pebble.observe(pane, phase, now) {
        return;
    }
    let smile_started = pebble.smile_until() != smile_before;
    cx.refresh_windows();
    if smile_started {
        let timer = cx.background_executor().timer(SMILE);
        cx.spawn(async move |cx| {
            timer.await;
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    }
}

fn enabled(cx: &App) -> bool {
    crate::gpui_shell::config::ceteris(cx)
        .is_some_and(|ceteris| ceteris.agent_notices.celebrations && ceteris.agent_notices.pebble)
}

/// The pebble for the title bar, or `None` while the setting is off.
pub(crate) fn title_pebble(cx: &App) -> Option<AnyElement> {
    if !enabled(cx) {
        return None;
    }
    let now = Instant::now();
    let pebble = cx.try_global::<PebbleGlobal>().map(|global| &global.0);
    let mood = pebble.map_or(Mood::Doze, |pebble| pebble.mood(now));
    let theme = cx.theme();
    let colors = Colors {
        body: theme.primary,
        face: theme.primary_foreground,
        blush: Hsla::from(gpui::rgb(BLUSH)).opacity(0.6),
    };
    let face = div()
        .size(px(SIZE))
        .relative()
        .debug_selector(move || format!("ceteris-pebble-{mood:?}").to_lowercase())
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| paint(bounds.origin, mood, colors, window),
            )
            .absolute()
            .inset_0(),
        );
    let slot = div().flex().items_center().px(px(8.0));
    let smile_start = pebble.and_then(|pebble| pebble.smile_until()).map(|until| until - SMILE);
    match smile_start {
        Some(start) if mood == Mood::Smile && !cx.reduce_motion() => {
            // The id carries the smile, so each finish hops once from the start.
            let id = start.saturating_duration_since(process_start()).as_millis() as u64;
            Some(
                slot.child(face.with_animation(
                    ("ceteris-pebble-hop", id),
                    Animation::new(HOP),
                    |face, t| face.mt(px(-4.0 * (std::f32::consts::PI * t).sin())),
                ))
                .into_any_element(),
            )
        },
        _ => Some(slot.child(face).into_any_element()),
    }
}

fn process_start() -> Instant {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *START.get_or_init(Instant::now)
}

#[derive(Clone, Copy)]
struct Colors {
    body: Hsla,
    face: Hsla,
    blush: Hsla,
}

/// Draws the 16 x 16 pebble of the Electron SVG at `origin`.
fn paint(origin: Point<Pixels>, mood: Mood, colors: Colors, window: &mut gpui::Window) {
    let at = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
    let mut body = gpui::PathBuilder::fill();
    body.move_to(at(8.0, 2.2));
    body.cubic_bezier_to(at(14.4, 8.8), at(11.6, 2.2), at(14.4, 5.2));
    body.cubic_bezier_to(at(8.0, 13.8), at(14.4, 12.0), at(11.6, 13.8));
    body.cubic_bezier_to(at(1.6, 8.8), at(4.4, 13.8), at(1.6, 12.0));
    body.cubic_bezier_to(at(8.0, 2.2), at(1.6, 5.2), at(4.4, 2.2));
    body.close();
    fill(body, colors.body, window);
    match mood {
        Mood::Doze => {
            for x in [4.8, 9.4] {
                let mut eye = gpui::PathBuilder::stroke(px(1.4));
                eye.move_to(at(x, 8.6));
                eye.line_to(at(x + 1.8, 8.6));
                fill(eye, colors.face, window);
            }
        },
        Mood::Watch => {
            for x in [5.9, 10.3] {
                dot(at(x, 8.2), 1.1, colors.face, window);
            }
        },
        Mood::Smile => {
            for x in [4.8, 9.4] {
                let mut eye = gpui::PathBuilder::stroke(px(1.4));
                eye.move_to(at(x, 8.9));
                eye.line_to(at(x + 0.9, 7.9));
                eye.line_to(at(x + 1.8, 8.9));
                fill(eye, colors.face, window);
            }
            for x in [4.2, 11.8] {
                dot(at(x, 10.4), 1.0, colors.blush, window);
            }
        },
    }
}

fn dot(center: Point<Pixels>, radius: f32, color: Hsla, window: &mut gpui::Window) {
    let mut path = gpui::PathBuilder::fill();
    let steps = 12;
    for step in 0..=steps {
        let angle = step as f32 / steps as f32 * std::f32::consts::TAU;
        let at = point(center.x + px(radius * angle.cos()), center.y + px(radius * angle.sin()));
        if step == 0 { path.move_to(at) } else { path.line_to(at) }
    }
    path.close();
    fill(path, color, window);
}

fn fill(path: gpui::PathBuilder, color: Hsla, window: &mut gpui::Window) {
    match path.build() {
        Ok(path) => window.paint_path(path, color),
        Err(error) => log::warn!("ceteris pebble: cannot build a path: {error}"),
    }
}
