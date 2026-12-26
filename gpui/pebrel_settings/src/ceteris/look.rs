//! Settings of the Ceteris look (`fonts-zoom`): the terminal line height.
//!
//! Terminal font family and size, the UI font and the UI font size already
//! exist as Pebrel settings (`font_family`, `font_size`, `ui_font_family`,
//! `ui_font_size`) and are not duplicated here.

use crate::{RawSettings, UiValueKind};

/// Lowest and highest terminal line height, as a multiple of the font's own.
pub const LINE_HEIGHT_RANGE: (f32, f32) = (1.0, 2.0);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LookSettings {
    /// Terminal line height chosen by the user. `None` keeps the theme's own
    /// (or the font's natural height when the theme sets none). Applies to open
    /// terminals at once.
    pub terminal_line_height: Option<f32>,
}

impl LookSettings {
    pub const LINE_HEIGHT_KEY: &'static str = "ceteris_terminal_line_height";
    pub(crate) const KEYS: &'static [&'static str] = &[Self::LINE_HEIGHT_KEY];

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        let (low, high) = LINE_HEIGHT_RANGE;
        Self {
            terminal_line_height: raw
                .f32(Self::LINE_HEIGHT_KEY)
                .filter(|value| value.is_finite())
                .map(|value| value.clamp(low, high)),
        }
    }

    pub(crate) fn kind(key: &str) -> Option<UiValueKind> {
        Self::KEYS.contains(&key).then_some(UiValueKind::Number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_height_is_absent_by_default_and_clamped_to_its_range() {
        let parse = |text: &str| LookSettings::from_raw(&RawSettings::from_text(text));
        assert_eq!(parse("").terminal_line_height, None);
        assert_eq!(parse("ceteris_terminal_line_height=1.3\n").terminal_line_height, Some(1.3));
        assert_eq!(parse("ceteris_terminal_line_height=0.4\n").terminal_line_height, Some(1.0));
        assert_eq!(parse("ceteris_terminal_line_height=9\n").terminal_line_height, Some(2.0));
        assert_eq!(parse("ceteris_terminal_line_height=tall\n").terminal_line_height, None);
        assert_eq!(LookSettings::kind(LookSettings::LINE_HEIGHT_KEY), Some(UiValueKind::Number));
    }
}
