//! OnePage reading look for rendered Markdown (Electron
//! `markdown-onepage.css`, ADR-028; OnePage 2.3.0 by ivaneye, MIT): a warm
//! white page on light themes, a warm brown page on dark ones, one colour per
//! heading level, inline code pills, a floating quote bar and grid tables.
//!
//! Bold and italic colours are not ported: they need styling hooks the
//! pinned gpui-component `TextView` does not have.
//!
//! Do not use these colours outside the Markdown reader.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, HighlightStyle, Hsla, IntoElement as _, ParentElement as _, Rgba, Styled as _, div,
    px, rgb,
};

/// `a` mixed with `b`, `share` of `a` (CSS `color-mix(in srgb, a share, b)`).
fn mix(a: u32, b: u32, share: f32) -> Hsla {
    let (a, b) = (Rgba::from(rgb(a)), Rgba::from(rgb(b)));
    let channel = |x: f32, y: f32| x * share + y * (1.0 - share);
    Rgba { r: channel(a.r, b.r), g: channel(a.g, b.g), b: channel(a.b, b.b), a: 1.0 }.into()
}

const ACCENT: [u32; 2] = [0x0e6e63, 0x6db3a3];
const MUTED: [u32; 2] = [0x857d70, 0x948d83];

fn pick(colours: [u32; 2], dark: bool) -> u32 {
    colours[usize::from(dark)]
}

/// Inline code: a pill on the border tone with the code colour.
pub(crate) fn inline_code(dark: bool) -> HighlightStyle {
    HighlightStyle {
        background_color: Some(rgb(if dark { 0x4d4d51 } else { 0xd0d0d2 }).into()),
        color: Some(rgb(if dark { 0xc9d1d9 } else { 0x1f2328 }).into()),
        ..Default::default()
    }
}

/// Outer border and body cell lines of a table: the muted tone at 15 %.
pub(crate) fn table_grid(dark: bool) -> Hsla {
    Hsla::from(rgb(pick(MUTED, dark))).opacity(0.15)
}

/// The 2 px rule under a table's header row.
pub(crate) fn table_rule(dark: bool) -> Hsla {
    mix(pick(ACCENT, dark), pick(MUTED, dark), 0.45)
}

/// Header cell text of a table.
pub(crate) fn table_head(dark: bool) -> Hsla {
    mix(pick(ACCENT, dark), pick(MUTED, dark), 0.55)
}

/// A blockquote: the page tone a little lighter, rounded on the right, with
/// a 2 px bar floating 16 px in from the edge. A quote inside a quote only
/// indents and draws its own bar.
pub(crate) fn quote(nested: bool, dark: bool, children: Vec<AnyElement>) -> AnyElement {
    let inset = if nested { 0.0 } else { 16.0 };
    let bar = div()
        .absolute()
        .left(px(inset))
        .top(px(inset))
        .bottom(px(inset))
        .w(px(2.0))
        // A 2 px bar (rule 4 of shape-spacing.md): its own 2 px corner.
        .rounded(px(2.0))
        .bg(rgb(if dark { 0x6b665e } else { 0xc0b8ab }));
    let alt = if dark { page(true).blend(gpui::white().opacity(0.03)) } else { page(false) };
    gpui_component::v_flex()
        .relative()
        .w_full()
        .min_w_0()
        .gap_2()
        .when(nested, |frame| frame.pl(px(18.0)))
        .when(!nested, |frame| {
            frame
                .p(px(16.0))
                .pl(px(34.0))
                .rounded_r(crate::gpui_shell::ceteris::look::block_radius())
                .bg(alt)
        })
        .child(bar)
        .children(children)
        .into_any_element()
}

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

    #[test]
    fn mix_matches_css_color_mix() {
        let half = super::mix(0xff0000, 0x0000ff, 0.5);
        let rgba = gpui::Rgba::from(half);
        assert!((rgba.r - 0.5).abs() < 0.01 && (rgba.b - 0.5).abs() < 0.01 && rgba.g < 0.01);
        assert_eq!(super::mix(0x123456, 0xabcdef, 1.0), gpui::rgb(0x123456).into());
    }
}
