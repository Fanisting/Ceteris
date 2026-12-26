//! GPUI element for the tab wave and the blocked breath (ADR-021).
//!
//! Each tab keeps its live wave values in window keyed state, so a change of
//! work morphs the line instead of jumping and a stopped wave can flatten and
//! fade after the tab stopped running. The element asks for the next frame
//! only while the line moves, at most 30 a second; idle tabs cost nothing. Reduced motion draws a
//! still wave and a still warning line.
//!
//! Do not decide the work kind or pace here; they come from the pane's
//! `PhaseTracker` (`crate::ceteris::agent_phase`).

use std::time::Instant;

use gpui::{
    AnyElement, App, Hsla, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window,
    canvas, div, point, px,
};

use crate::ceteris::agent_phase::AgentWork;
use crate::ceteris::agent_wave::{HEIGHT, WaveLive, target_shape};

/// Space kept free at each end of the tab, so the line sits under the label.
const INSET: f32 = 10.0;
/// How far the line hangs below the tab's box: its middle sits on the tab's
/// bottom edge, in the gap above the row's divider (the tab is about 7 px
/// shorter than the row on each side, and does not clip).
const DROP: f32 = HEIGHT / 2.0;
/// One breath of the blocked line, in seconds.
const BREATH_PERIOD: f32 = 1.6;

#[derive(Default)]
struct WaveState {
    live: WaveLive,
    last: Option<Instant>,
    breath: f32,
}

/// What a tab wave shows this frame.
pub(crate) struct TabWave {
    /// Unique per tab and window; keys the live state.
    pub key: SharedString,
    pub running: bool,
    pub blocked: bool,
    pub work: Option<AgentWork>,
    pub pace: Option<f32>,
    /// The tab cannot be seen (hidden or minimised window): no frames.
    pub offscreen: bool,
    pub color: Hsla,
    pub warning: Hsla,
}

/// The wave strip for one tab, or `None` once there is nothing to draw.
pub(crate) fn tab_wave(wave: TabWave, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let reduced = cx.reduce_motion();
    let now = cx.background_executor().now();
    let state = window.use_keyed_state(wave.key.clone(), cx, |_, _| WaveState::default());
    let target = target_shape(wave.running, wave.work, wave.pace);
    let (live, breath, moving) = state.update(cx, |state, _| {
        let dt = state.last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32());
        state.last = Some(now);
        if reduced || wave.offscreen {
            state.live.settle(target);
        } else {
            state.live.step(target, wave.running, dt);
            state.breath = (state.breath + dt / BREATH_PERIOD).rem_euclid(1.0);
        }
        let moving = !reduced && (wave.running || wave.blocked || state.live.visible());
        (state.live, state.breath, moving)
    });
    if moving && !wave.offscreen {
        crate::gpui_shell::motion::frame_after(
            window,
            cx,
            format!("{}-frame", wave.key),
            crate::gpui_shell::motion::AMBIENT_FRAME,
        );
    }
    if wave.blocked {
        let alpha = if reduced {
            0.8
        } else {
            0.45 + 0.45 * (0.5 - 0.5 * (breath * std::f32::consts::TAU).cos())
        };
        let color = wave.warning.opacity(alpha);
        return Some(
            strip()
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(px(2.0))
                        .rounded_full()
                        .bg(color),
                )
                .into_any_element(),
        );
    }
    if !wave.running && !live.visible() {
        return None;
    }
    let breathe = target.breathe;
    let color = wave.color;
    Some(
        strip()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let width = f32::from(bounds.size.width);
                        let mut path = gpui::PathBuilder::stroke(px(1.25));
                        for (ix, (x, y)) in live.points(width, breathe).into_iter().enumerate() {
                            let at = point(bounds.origin.x + px(x), bounds.origin.y + px(y));
                            if ix == 0 { path.move_to(at) } else { path.line_to(at) }
                        }
                        match path.build() {
                            Ok(path) => window.paint_path(path, color),
                            Err(error) => log::warn!("ceteris wave: cannot build path: {error}"),
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element(),
    )
}

fn strip() -> gpui::Div {
    div().absolute().bottom(px(-DROP)).left(px(INSET)).right(px(INSET)).h(px(HEIGHT))
}
