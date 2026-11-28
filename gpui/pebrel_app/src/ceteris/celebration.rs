//! Celebration burst on a finished tab (ADR-027): three particles fly off the
//! done dot and fade in under a second, styled by theme.
//!
//! Hearts for cute themes, petals for Rose Pine and Meizi, a ring of light for
//! the pearl themes, a plain check for Business and Windows Terminal, stars
//! for every other theme (custom themes included). Pure: theme id in, glyphs
//! and paths out; the GPUI element lives in `gpui_shell/ceteris/celebration.rs`.

/// How long one burst lasts.
pub(crate) const BURST_MS: u64 = 1000;
/// Launch angles in degrees, measured from the positive x axis, y up.
const ANGLES: [f32; 3] = [150.0, 90.0, 30.0];
/// How far a particle travels, in logical pixels.
const DISTANCE: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CelebrationStyle {
    Sparkle,
    Heart,
    Petal,
    Shimmer,
    Check,
}

impl CelebrationStyle {
    /// Theme id as the settings store it, any case, with spaces, dashes or
    /// underscores ("Rose Pine Dawn", "rose-pine-dawn", "RosePineDawn").
    pub(crate) fn for_theme(theme: &str) -> Self {
        let id: String =
            theme.chars().filter(|ch| ch.is_alphanumeric()).flat_map(char::to_lowercase).collect();
        if id.starts_with("pearl") {
            return Self::Shimmer;
        }
        match id.as_str() {
            "cutie" | "lightpink" | "fairyfloss" => Self::Heart,
            "rosepine" | "rosepinedawn" | "rosepinemoon" | "meizi" => Self::Petal,
            "business" | "windowsterminal" => Self::Check,
            _ => Self::Sparkle,
        }
    }

    /// The particle glyph. The check style draws one still mark instead of a burst.
    pub(crate) fn glyph(self) -> &'static str {
        match self {
            Self::Sparkle => "✦",
            Self::Heart => "♥",
            Self::Petal => "✿",
            Self::Shimmer => "◦",
            Self::Check => "✓",
        }
    }

    pub(crate) fn particles(self) -> usize {
        if self == Self::Check { 1 } else { ANGLES.len() }
    }
}

/// Offset of particle `index` from the dot at progress `t` (0..1), x right and
/// y down, plus its opacity. Particles ease out and fade over the second half.
pub(crate) fn particle(style: CelebrationStyle, index: usize, t: f32) -> (f32, f32, f32) {
    let t = t.clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - t).powi(3);
    let opacity = if t < 0.5 { 1.0 } else { 1.0 - (t - 0.5) * 2.0 };
    if style == CelebrationStyle::Check {
        return (0.0, -4.0 * eased, opacity);
    }
    let angle = ANGLES[index % ANGLES.len()].to_radians();
    let reach = if style == CelebrationStyle::Shimmer { DISTANCE * 0.6 } else { DISTANCE };
    (angle.cos() * reach * eased, -angle.sin() * reach * eased, opacity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_pick_their_style_and_unknown_themes_get_stars() {
        assert_eq!(CelebrationStyle::for_theme("Cutie"), CelebrationStyle::Heart);
        assert_eq!(CelebrationStyle::for_theme("rose-pine-dawn"), CelebrationStyle::Petal);
        assert_eq!(CelebrationStyle::for_theme("Meizi"), CelebrationStyle::Petal);
        assert_eq!(CelebrationStyle::for_theme("pearl-sand"), CelebrationStyle::Shimmer);
        assert_eq!(CelebrationStyle::for_theme("Windows Terminal"), CelebrationStyle::Check);
        assert_eq!(CelebrationStyle::for_theme("Nord"), CelebrationStyle::Sparkle);
        assert_eq!(CelebrationStyle::for_theme("custom:my-theme"), CelebrationStyle::Sparkle);
    }

    #[test]
    fn particles_fly_up_and_out_then_fade() {
        let (x0, y0, a0) = particle(CelebrationStyle::Sparkle, 0, 0.0);
        assert_eq!((x0, y0, a0), (0.0, 0.0, 1.0));
        let (left, up, _) = particle(CelebrationStyle::Sparkle, 0, 1.0);
        assert!(left < 0.0 && up < 0.0, "first particle goes up and left");
        let (_, straight_up, _) = particle(CelebrationStyle::Sparkle, 1, 1.0);
        assert!((straight_up + DISTANCE).abs() < 1e-4);
        assert_eq!(particle(CelebrationStyle::Heart, 2, 1.0).2, 0.0, "gone at the end");
        assert_eq!(CelebrationStyle::Check.particles(), 1);
    }
}
