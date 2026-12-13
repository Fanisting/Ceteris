//! The waiting animation (ADR-054): one filled shape that morphs through seven
//! Material shapes while it turns. Pure math, ported from Electron
//! `ShapeLoader.tsx`; the GPUI element in `gpui_shell/ceteris/shape_loader.rs`
//! owns frames, colours and painting.
//!
//! Timing follows androidx compose material3 `LoadingIndicator.kt`: a new morph
//! every 650 ms driven by a spring (damping ratio 0.6, stiffness 200), a quarter
//! turn per morph, plus a full turn every 4666 ms.
//!
//! Why a closed form spring and not stepped integration like the Electron
//! build: the frame is a pure function of the time since the loader clock
//! started, so every loader in every window draws the same frame without a
//! shared mutable integrator, and a late frame can never make the spring
//! unstable.
//!
//! Shapes are polar radius functions sampled at [`POINTS`] angles, so any two
//! morph by mixing radii point by point. They approximate Material's rounded
//! polygons (SoftBurst, Cookie9Sided, Pentagon, Pill, Sunny, Cookie4Sided, Oval).
//!
//! Do not decide here when something is loading; callers show the loader only
//! while they wait.

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;
use std::time::Duration;

/// Samples around each shape outline.
pub(crate) const POINTS: usize = 120;
// Ceteris Silk motion: an unhurried morph and turn with only a whisper of
// overshoot (was 650 ms, 4.7 s and a 0.6 damping ratio, which bounced).
pub(crate) const MORPH_INTERVAL: Duration = Duration::from_millis(800);
const TURN_MS: f32 = 5600.0;
const STIFFNESS: f32 = 120.0;
const DAMPING_RATIO: f32 = 0.85;
/// Shape radius inside the circle: 38 of 48 px, and 0.86 leaves room for the
/// spring overshoot.
pub(crate) const CONTAINED_SCALE: f32 = (38.0 / 48.0) * 0.86;
pub(crate) const BARE_SCALE: f32 = 0.92;
/// Waits shorter than this show nothing, so fast loads never flash a loader.
pub(crate) const DEFAULT_DELAY: Duration = Duration::from_millis(300);
/// Fade in when the loader appears (Silk enter).
pub(crate) const FADE_IN: Duration = Duration::from_millis(280);

const SHAPE_COUNT: usize = 7;

fn lobes(count: f32, depth: f32, t: f32) -> f32 {
    1.0 - depth + depth * (count * t).cos()
}

fn rounded_polygon(sides: f32, rounding: f32, t: f32) -> f32 {
    let step = TAU / sides;
    let a = t.rem_euclid(step) - step / 2.0;
    ((PI / sides).cos() / a.cos()) * (1.0 - rounding) + rounding * 0.9
}

fn superellipse(a: f32, b: f32, power: f32, turn: f32, t: f32) -> f32 {
    let u = t - turn;
    ((u.cos() / a).abs().powf(power) + (u.sin() / b).abs().powf(power)).powf(-1.0 / power)
}

fn sunny(t: f32) -> f32 {
    0.8 + 0.2 * (((8.0 * t).cos() + 1.0) / 2.0).powf(1.6)
}

/// Radius of shape `index` at angle `t`, before normalisation.
fn raw_radius(index: usize, t: f32) -> f32 {
    match index {
        0 => lobes(10.0, 0.1, t),
        1 => lobes(9.0, 0.08, t),
        2 => rounded_polygon(5.0, 0.35, t),
        3 => superellipse(1.0, 0.56, 3.2, PI / 4.0, t),
        4 => sunny(t),
        5 => lobes(4.0, 0.14, t),
        6 => superellipse(1.0, 0.68, 2.0, -PI / 4.0, t),
        _ => unreachable!("shape loader: no shape {index}; there are {SHAPE_COUNT}"),
    }
}

/// The seven outlines, each scaled so its largest radius is 1.
fn shapes() -> &'static [[f32; POINTS]; SHAPE_COUNT] {
    static SHAPES: OnceLock<[[f32; POINTS]; SHAPE_COUNT]> = OnceLock::new();
    SHAPES.get_or_init(|| {
        std::array::from_fn(|index| {
            let mut radii: [f32; POINTS] =
                std::array::from_fn(|i| raw_radius(index, i as f32 / POINTS as f32 * TAU));
            let max = radii.iter().copied().fold(f32::MIN, f32::max);
            for radius in &mut radii {
                *radius /= max;
            }
            radii
        })
    })
}

/// Position of the morph spring `elapsed` seconds after a morph started: 0 at
/// the start, settling at 1 and overshooting it on the way (underdamped).
pub(crate) fn spring(elapsed: f32) -> f32 {
    let omega = STIFFNESS.sqrt();
    let damped = omega * (1.0 - DAMPING_RATIO * DAMPING_RATIO).sqrt();
    let decay = (-DAMPING_RATIO * omega * elapsed).exp();
    let ratio = DAMPING_RATIO / (1.0 - DAMPING_RATIO * DAMPING_RATIO).sqrt();
    1.0 - decay * ((damped * elapsed).cos() + ratio * (damped * elapsed).sin())
}

/// One frame of the loader: the outline as points in a box of side 1 centred
/// at (0.5, 0.5), y pointing down.
///
/// `since_start` is the time since the loader clock started (shared by every
/// loader on screen so they move in step). `still` draws the first shape
/// unturned, for reduced motion. `scale` is the shape radius as a share of half
/// the box: [`CONTAINED_SCALE`] inside the circle, [`BARE_SCALE`] without it.
pub(crate) fn frame(since_start: Duration, scale: f32, still: bool) -> Vec<(f32, f32)> {
    let shapes = shapes();
    let morph_ms = MORPH_INTERVAL.as_secs_f32() * 1000.0;
    let ms = since_start.as_secs_f32() * 1000.0;
    let (from, to, x, turned, spin_ms) = if still {
        (1, 1, 1.0, 0.0, 0.0)
    } else {
        let morphs = (ms / morph_ms).floor();
        let index = morphs as usize % SHAPE_COUNT;
        let x = spring((ms - morphs * morph_ms) / 1000.0);
        // The first morph starts a quarter turn in, as in the Electron build.
        let turned = ((morphs + 1.0) * 90.0) % 360.0;
        (index, (index + 1) % SHAPE_COUNT, x, turned, ms % TURN_MS)
    };
    // The morph itself does not bounce; the overshoot shows as a little extra
    // turn and size.
    let p = x.clamp(0.0, 1.0);
    let spin =
        if still { 0.0 } else { (x * 90.0 + turned + spin_ms / TURN_MS * 360.0).to_radians() };
    let r0 = 0.5 * scale * if still { 1.0 } else { 1.0 + (x - p) * 0.25 };
    let (a, b) = (&shapes[from], &shapes[to]);
    (0..POINTS)
        .map(|i| {
            let t = i as f32 / POINTS as f32 * TAU + spin;
            let r = r0 * (a[i] + (b[i] - a[i]) * p);
            (0.5 + r * t.cos(), 0.5 + r * t.sin())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_starts_at_zero_barely_overshoots_and_settles_within_a_morph() {
        assert!(spring(0.0).abs() < 1e-6);
        let end = MORPH_INTERVAL.as_secs_f32();
        let peak = (0..800).map(|ms| spring(ms as f32 / 1000.0)).fold(f32::MIN, f32::max);
        // Silk: a whisper of overshoot, not a bounce.
        assert!(peak > 1.0 && peak < 1.02, "peak {peak}");
        assert!((spring(end) - 1.0).abs() < 0.005, "settled {}", spring(end));
    }

    #[test]
    fn every_shape_is_normalised_and_stays_inside_the_box_with_overshoot() {
        for shape in shapes() {
            let max = shape.iter().copied().fold(f32::MIN, f32::max);
            let min = shape.iter().copied().fold(f32::MAX, f32::min);
            assert!((max - 1.0).abs() < 1e-6);
            assert!(min > 0.5, "a shape collapses toward its centre: {min}");
        }
        for ms in (0..10_000).step_by(17) {
            for &scale in &[CONTAINED_SCALE, BARE_SCALE] {
                let frame = frame(Duration::from_millis(ms), scale, false);
                assert_eq!(frame.len(), POINTS);
                assert!(
                    frame
                        .iter()
                        .all(|&(x, y)| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y))
                );
            }
        }
    }

    #[test]
    fn still_frame_ignores_time_and_moving_frames_change() {
        let a = frame(Duration::from_millis(0), BARE_SCALE, true);
        let b = frame(Duration::from_millis(5_000), BARE_SCALE, true);
        assert_eq!(a, b);
        let c = frame(Duration::from_millis(100), BARE_SCALE, false);
        let d = frame(Duration::from_millis(400), BARE_SCALE, false);
        assert_ne!(c, d);
    }

    #[test]
    fn morph_ends_on_the_next_shape_without_a_jump() {
        // Just before a morph boundary the outline is nearly the next shape;
        // just after it starts from that same shape.
        let before = frame(MORPH_INTERVAL - Duration::from_millis(1), BARE_SCALE, false);
        let after = frame(MORPH_INTERVAL, BARE_SCALE, false);
        let radius = |points: &[(f32, f32)]| -> Vec<f32> {
            points.iter().map(|&(x, y)| (x - 0.5).hypot(y - 0.5)).collect()
        };
        let (rb, ra) = (radius(&before), radius(&after));
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        assert!((mean(&rb) - mean(&ra)).abs() < 0.01);
    }
}
