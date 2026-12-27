//! Shared motion of the GPUI shell: the Ceteris "Silk" curves and timings
//! (option A, picked by the user on 2026-12-12 from four styles), the
//! interruptible [`Glide`] for slots that fold and slide, the [`flow()`] of rows
//! that glide to new places and fade in and out, and the input focus underline.
//!
//! Silk: soft deceleration, about 280 ms in and 180 ms out, a small 6 px drift.
//! Call sites take their numbers from here instead of inventing their own.
//! Not covered on purpose: the agent wave and the finish burst (the user kept
//! today's), the terminal itself (its output never waits for motion), and the
//! dialogs drawn by gpui-component.

mod flow;
pub(crate) use flow::{Flow, flow, key};

use gpui::{
    Animation, AnimationExt as _, App, ElementId, Hsla, IntoElement as _, Styled as _, Task,
    Window, div, px, relative,
};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

/// Something arriving: a tab, a menu, a viewer, a page.
pub(crate) const ENTER: Duration = Duration::from_millis(280);
/// Something leaving. Shorter than [`ENTER`], so a dismissed thing never lingers.
pub(crate) const EXIT: Duration = Duration::from_millis(180);
/// A slot folding or unfolding: the sidebar, the details panel, a tab list.
pub(crate) const FOLD: Duration = Duration::from_millis(320);
/// How far a small arriving thing drifts into place, in logical pixels.
pub(crate) const DRIFT: f32 = 6.0;

/// Silk arrival curve, CSS `cubic-bezier(0.2, 0.7, 0.2, 1)`: starts at a
/// moderate speed and settles slowly, with no lurch in the middle.
pub(crate) fn silk(t: f32) -> f32 {
    crate::motion::cubic_bezier(0.2, 0.7, 0.2, 1.0, t)
}

/// Silk departure curve, CSS `cubic-bezier(0.4, 0, 0.6, 1)`: eases out of
/// rest and away.
pub(crate) fn silk_exit(t: f32) -> f32 {
    crate::motion::cubic_bezier(0.4, 0.0, 0.6, 1.0, t)
}

/// A value that moves to its target along the Silk curve and, when the target
/// changes mid way, carries on from where it is instead of restarting (a
/// quick second click on a fold button reverses it smoothly).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Glide {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
}

impl Glide {
    /// At rest on `value`.
    pub(crate) fn at(value: f32, now: Instant) -> Self {
        Self { from: value, to: value, start: now, duration: Duration::ZERO }
    }

    /// Head for `to` over `duration`, starting from the current value. A target
    /// it already heads for changes nothing, so calling this every frame is fine.
    pub(crate) fn aim(&mut self, to: f32, duration: Duration, now: Instant) {
        if (to - self.to).abs() <= f32::EPSILON {
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.start = now;
        self.duration = duration;
    }

    /// Jump to `to` (reduced motion, the instant setting).
    pub(crate) fn snap(&mut self, to: f32) {
        self.from = to;
        self.to = to;
        self.duration = Duration::ZERO;
    }

    pub(crate) fn value(&self, now: Instant) -> f32 {
        let progress = self.progress(now);
        if progress >= 1.0 { self.to } else { self.from + (self.to - self.from) * silk(progress) }
    }

    pub(crate) fn settled(&self, now: Instant) -> bool {
        self.progress(now) >= 1.0
    }

    fn progress(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32()
    }
}

/// Whether nothing may move: reduced motion or the "instant" tab motion setting.
pub(crate) fn still(cx: &App) -> bool {
    cx.reduce_motion() || crate::gpui_shell::config::tab_reveal_instant(cx)
}

/// Asks for one more frame of the view it is drawn in. Add it as a child while
/// something moves on a [`Glide`] and no `Window` is at hand.
pub(crate) fn next_frame() -> impl gpui::IntoElement {
    gpui::canvas(|_, window, _| window.request_animation_frame(), |_, _, _, _| {})
        .absolute()
        .size_0()
}

/// The current value of the glide stored under `key`, heading for `target`.
/// A new key starts at rest on `start`. Asks for the next frame while it
/// moves. Reduced motion and the "instant" tab motion setting snap.
///
/// Call it on every frame the animated element is drawn: the state lives only
/// while drawn in consecutive frames (`use_keyed_state`), so a slot that stops
/// drawing starts over from `start` next time.
pub(crate) fn glide(
    window: &mut Window,
    cx: &mut App,
    key: impl Into<ElementId>,
    start: f32,
    target: f32,
    duration: Duration,
) -> f32 {
    let now = cx.background_executor().now();
    let instant = still(cx);
    let state = window.use_keyed_state(key, cx, |_, _| Glide::at(start, now));
    let (value, moving) = state.update(cx, |glide, _| {
        if instant {
            glide.snap(target);
        } else {
            glide.aim(target, duration, now);
        }
        (glide.value(now), !glide.settled(now))
    });
    if moving {
        window.request_animation_frame();
    }
    value
}

/// Time between two frames of a decoration that keeps moving on its own.
pub(crate) const DECOR_FRAME: Duration = Duration::from_millis(16);
/// The same for a decoration that runs as long as an agent works.
pub(crate) const AMBIENT_FRAME: Duration = Duration::from_millis(33);

/// Redraws the current view once, `after` from now, for a decoration that
/// moves on its own (the tab wave, the launch buttons, the loader).
///
/// `Window::request_animation_frame` follows the display, and every frame
/// draws the whole window: on a 240 Hz screen one small endless animation
/// then costs a large part of a core. Short answers to a click keep that call.
///
/// Each draw starts the wait again, so output that redraws the window faster
/// than this adds no frames of its own. The wait ends with the element.
pub(crate) fn frame_after(
    window: &mut Window,
    cx: &mut App,
    key: impl Into<ElementId>,
    after: Duration,
) {
    let view = window.current_view();
    let slot = window.use_keyed_state(key, cx, |_, _| None::<Task<()>>);
    slot.update(cx, |slot, cx| {
        let timer = cx.background_executor().timer(after);
        *slot = Some(cx.spawn(async move |_, cx| {
            timer.await;
            cx.update(|cx| cx.notify(view));
        }));
    });
}

#[derive(Default)]
pub(super) struct FocusUnderline {
    focused: bool,
    generation: usize,
    from: f32,
    progress: Rc<Cell<f32>>,
}

impl FocusUnderline {
    pub(super) fn set_focused(&mut self, focused: bool) {
        if self.focused != focused {
            self.from = self.progress.get();
            self.focused = focused;
            self.generation = self.generation.wrapping_add(1);
        }
    }

    pub(super) fn underline(&self, color: Hsla) -> gpui::AnyElement {
        let target = if self.focused { 1.0 } else { 0.0 };
        let line = div().absolute().bottom_0().h(px(1.0)).bg(color);
        if self.from == target {
            return line
                .left(relative((1.0 - target) * 0.5))
                .w(relative(target))
                .into_any_element();
        }
        let from = self.from;
        let progress = self.progress.clone();
        line.with_animation(
            ("search-focus-line", self.generation),
            Animation::new(ENTER).with_easing(silk),
            move |line, delta| {
                let value = from + (target - from) * delta;
                progress.set(value);
                line.left(relative((1.0 - value) * 0.5)).w(relative(value))
            },
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silk_curves_keep_their_ends_and_never_turn_back() {
        for curve in [silk, silk_exit] {
            assert_eq!(curve(0.0), 0.0);
            assert_eq!(curve(1.0), 1.0);
            let samples = (0..=100).map(|step| curve(step as f32 / 100.0)).collect::<Vec<_>>();
            assert!(samples.windows(2).all(|pair| pair[0] <= pair[1] + 1e-6));
        }
        // Arrival is past half way early (deceleration); departure is not.
        assert!(silk(0.3) > 0.5);
        assert!(silk_exit(0.3) < 0.3);
    }

    #[test]
    fn a_glide_reversed_mid_way_carries_on_from_where_it_is() {
        let start = Instant::now();
        let mut glide = Glide::at(0.0, start);
        glide.aim(100.0, FOLD, start);
        let half = start + FOLD / 2;
        let reached = glide.value(half);
        assert!(reached > 0.0 && reached < 100.0);
        glide.aim(0.0, FOLD, half);
        assert!((glide.value(half) - reached).abs() < 1e-3, "no jump on reversal");
        assert!(glide.value(half + FOLD / 4) < reached);
        assert!(glide.settled(half + FOLD));
        assert_eq!(glide.value(half + FOLD), 0.0);
    }

    #[test]
    fn aiming_at_the_same_target_again_does_not_restart() {
        let start = Instant::now();
        let mut glide = Glide::at(0.0, start);
        glide.aim(10.0, ENTER, start);
        let later = start + ENTER / 2;
        let value = glide.value(later);
        glide.aim(10.0, ENTER, later);
        assert_eq!(glide.value(later), value);
        glide.snap(3.0);
        assert!(glide.settled(later));
        assert_eq!(glide.value(later), 3.0);
    }
}
