//! OnePage reading colours for rendered Markdown (Electron
//! `markdown-onepage.css`, ADR-028; OnePage 2.3.0 by ivaneye, MIT): a warm
//! white page on light themes, a warm brown page on dark ones, and one colour
//! per heading level.
//!
//! Only colours are ported. Bold and italic colours need styling hooks the
//! pinned gpui-component `TextView` does not have.
//!
//! Do not use these colours outside the Markdown reader.

use gpui::{Hsla, rgb};

/// Page background of the reader.
pub(crate) fn page(dark: bool) -> Hsla {
    rgb(if dark { 0x262322 } else { 0xfaf7f1 }).into()
}

/// Body text of the reader.
pub(crate) fn text(dark: bool) -> Hsla {
    rgb(if dark { 0xcfc7bd } else { 0x3d3730 }).into()
}

/// Colour of a heading of `level` (1 to 6; deeper levels use 6).
pub(crate) fn heading(level: u8, dark: bool) -> Hsla {
    const LIGHT: [u32; 6] = [0x1d345c, 0x52377a, 0x0e6e63, 0xce5567, 0x9c6b1e, 0x8a8378];
    const DARK: [u32; 6] = [0x4f74af, 0x8567bd, 0x4e9a8a, 0xc0765e, 0xc99b5e, 0x8a8478];
    let index = usize::from(level.clamp(1, 6) - 1);
    rgb(if dark { DARK[index] } else { LIGHT[index] }).into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn levels_outside_one_to_six_clamp() {
        assert_eq!(super::heading(0, false), super::heading(1, false));
        assert_eq!(super::heading(9, true), super::heading(6, true));
        assert_ne!(super::page(true), super::page(false));
    }
}
