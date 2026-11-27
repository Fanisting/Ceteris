//! The wave under a running tab (ADR-021): shape targets and their easing.
//!
//! Its shape says what kind of work the agent does and its speed how fast it
//! generates: quick tight ripples while generating (faster with more tokens
//! per second), a long slow breathing swell while waiting, a nearly flat line
//! with a travelling pulse while a tool runs, and the steady plain wave for a
//! shell or an agent whose screen shows no work kind (Codex). When the tab
//! stops running the wave flattens, then fades.
//!
//! Pure math, ported from Electron `AgentWave.tsx`; the GPUI element in
//! `gpui_shell/ceteris/agent_wave.rs` owns frames and painting.

use std::f32::consts::TAU;

use super::agent_phase::AgentWork;

/// Height of the wave strip in logical pixels.
pub(crate) const HEIGHT: f32 = 8.0;
const MID: f32 = HEIGHT / 2.0;
/// Below this amplitude (and pulse) the line counts as gone.
const VISIBLE_EPSILON: f32 = 0.15;

/// The shape a wave eases toward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WaveShape {
    pub amp: f32,
    /// Wavelength in pixels.
    pub lam: f32,
    /// Cycles per second.
    pub speed: f32,
    /// Strength of the travelling pulse, 0 to 1.
    pub pulse: f32,
    pub breathe: bool,
}

pub(crate) fn target_shape(running: bool, work: Option<AgentWork>, pace: Option<f32>) -> WaveShape {
    if !running {
        return WaveShape { amp: 0.0, lam: 16.0, speed: 0.3, pulse: 0.0, breathe: false };
    }
    match work {
        Some(AgentWork::Generating) => {
            let pace = pace.unwrap_or(0.5);
            WaveShape {
                amp: 2.0 + 0.8 * pace,
                lam: 11.0,
                speed: 0.8 + 2.4 * pace,
                pulse: 0.0,
                breathe: false,
            }
        },
        Some(AgentWork::Waiting) => {
            WaveShape { amp: 1.8, lam: 30.0, speed: 0.45, pulse: 0.0, breathe: true }
        },
        Some(AgentWork::Tool) => {
            WaveShape { amp: 0.5, lam: 14.0, speed: 1.0, pulse: 1.0, breathe: false }
        },
        None => WaveShape { amp: 2.6, lam: 16.0, speed: 1.0 / 0.65, pulse: 0.0, breathe: false },
    }
}

/// The live values a frame loop eases toward the target. Kept across frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WaveLive {
    pub amp: f32,
    pub lam: f32,
    pub speed: f32,
    pub pulse: f32,
    pub phase: f32,
    /// Pulse position, 0..1 across the tab, then a short gap up to 1.4.
    pub pulse_at: f32,
    /// Seconds since the wave started; drives breathing.
    pub t: f32,
}

impl Default for WaveLive {
    fn default() -> Self {
        Self { amp: 0.0, lam: 16.0, speed: 1.0, pulse: 0.0, phase: 0.0, pulse_at: 0.0, t: 0.0 }
    }
}

impl WaveLive {
    /// Advances by `dt` seconds toward `target`. Shape values ease with an
    /// exponential rate, so a change of work morphs instead of jumping.
    pub(crate) fn step(&mut self, target: WaveShape, running: bool, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        let k = |rate: f32| 1.0 - (-dt * rate).exp();
        self.t += dt;
        self.amp += (target.amp - self.amp) * k(if running { 6.0 } else { 5.0 });
        self.lam += (target.lam - self.lam) * k(5.0);
        self.speed += (target.speed - self.speed) * k(5.0);
        self.pulse += (target.pulse - self.pulse) * k(6.0);
        self.phase = (self.phase + dt * TAU * self.speed).rem_euclid(TAU);
        self.pulse_at = (self.pulse_at + dt * 0.85) % 1.4;
    }

    /// Reduced motion: jump to the target and stay still, no pulse.
    pub(crate) fn settle(&mut self, target: WaveShape) {
        self.amp = target.amp;
        self.lam = target.lam;
        self.speed = target.speed;
        self.pulse = 0.0;
    }

    pub(crate) fn visible(&self) -> bool {
        self.amp > VISIBLE_EPSILON || self.pulse > VISIBLE_EPSILON
    }

    /// Points of the line, one per logical pixel, `y` within `0..HEIGHT`.
    pub(crate) fn points(&self, width: f32, breathe: bool) -> Vec<(f32, f32)> {
        let width = width.max(10.0);
        let breath = if breathe { 0.8 + 0.2 * (self.t * 2.2).sin() } else { 1.0 };
        let lam = self.lam.max(1.0);
        (0..=width as usize)
            .map(|x| {
                let x = x as f32;
                let z = (x / width - (self.pulse_at - 0.2)) / 0.09;
                let envelope = self.pulse * 2.6 * (-z * z).exp();
                let y = (self.amp * breath + envelope) * (TAU * x / lam - self.phase).sin();
                (x, (MID - y).clamp(0.0, HEIGHT))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_kinds_have_their_own_shapes() {
        let plain = target_shape(true, None, None);
        let fast = target_shape(true, Some(AgentWork::Generating), Some(1.0));
        let slow = target_shape(true, Some(AgentWork::Generating), Some(0.25));
        assert!(fast.speed > slow.speed && fast.amp > slow.amp);
        assert!(target_shape(true, Some(AgentWork::Waiting), None).breathe);
        assert_eq!(target_shape(true, Some(AgentWork::Tool), None).pulse, 1.0);
        assert_eq!(plain.pulse, 0.0);
        assert_eq!(target_shape(false, Some(AgentWork::Tool), None).amp, 0.0);
    }

    #[test]
    fn a_stopped_wave_flattens_then_fades_out() {
        let mut live = WaveLive::default();
        let running = target_shape(true, None, None);
        for _ in 0..60 {
            live.step(running, true, 1.0 / 60.0);
        }
        assert!(live.visible(), "a second of running shows the wave");
        let stopped = target_shape(false, None, None);
        let mut frames = 0;
        while live.visible() {
            live.step(stopped, false, 1.0 / 60.0);
            frames += 1;
            assert!(frames < 120, "the wave must be gone within two seconds");
        }
    }

    #[test]
    fn points_stay_inside_the_strip_and_cover_the_width() {
        let mut live = WaveLive::default();
        live.settle(target_shape(true, Some(AgentWork::Tool), None));
        live.pulse = 1.0;
        let points = live.points(120.0, true);
        assert_eq!(points.len(), 121);
        assert!(points.iter().all(|&(_, y)| (0.0..=HEIGHT).contains(&y)));
    }

    #[test]
    fn huge_frame_gaps_do_not_jump() {
        let mut live = WaveLive::default();
        live.step(target_shape(true, None, None), true, 10.0);
        assert!(live.amp < 1.0, "dt is capped at 50 ms");
    }
}
