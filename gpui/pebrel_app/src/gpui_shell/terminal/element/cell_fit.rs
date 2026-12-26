//! 网格单格字形的列宽适配。

use gpui::{Font, Pixels, Point, SharedString, TextRun, point, px};

/// 单列的 East Asian Ambiguous 字符（①②★…）在主字体缺字时会落到 CJK 字体的
/// 全宽字形，右半截压进邻格。终端不能把格子改成 2 列（应用按 1 列排版），所以
/// 按字形自然宽度重新塑形成一列宽，与旧壳 `load_glyph` 的 1.4× 判据一致；
/// Private Use Area（Nerd Font 图标）刻意越格拼接，不缩。
pub(super) fn shape_cell(
    text_system: &gpui::WindowTextSystem,
    text: &str,
    font_size: Pixels,
    run: &TextRun,
    cell_width: Pixels,
) -> gpui::ShapedLine {
    use unicode_width::UnicodeWidthChar as _;

    // 两次塑形只读取相同样式，借用即可，避免逐格绘制时重复克隆 TextRun。
    let shaped = text_system.shape_line(
        SharedString::from(text.to_owned()),
        font_size,
        std::slice::from_ref(run),
        None,
    );
    let mut chars = text.chars();
    let single = chars.next().filter(|_| chars.next().is_none());
    let overflows = single.is_some_and(|ch| {
        ch.width() == Some(1)
            && !matches!(u32::from(ch), 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD)
    }) && shaped.width > cell_width * 1.4;
    if !overflows {
        return shaped;
    }
    let fitted = font_size * (cell_width / shaped.width);
    text_system.shape_line(
        SharedString::from(text.to_owned()),
        fitted,
        std::slice::from_ref(run),
        None,
    )
}

/// Nerd Font icons, without the Powerline separators: those must fill the cell.
fn is_icon(ch: char) -> bool {
    super::private_use(ch) && !matches!(u32::from(ch), 0xE0B0..=0xE0D7)
}

/// An icon may be this much taller than a capital letter: round shapes look
/// smaller than letters of the same height.
const ICON_HEIGHT: f32 = 1.1;

/// Font scale and shift that put an icon on the middle of the capital letters
/// and of its own cell. `ink` is (left, bottom, width, height) above the baseline.
fn icon_placement(
    ink: (f32, f32, f32, f32),
    cap_height: f32,
    cap_middle: f32,
    cell_width: f32,
    baseline: impl Fn(f32) -> f32,
) -> (f32, f32, f32) {
    let (left, bottom, width, height) = ink;
    let scale = (cap_height * ICON_HEIGHT / height).min(1.0);
    let dx = cell_width / 2.0 - (left + width / 2.0) * scale;
    let dy = cap_middle - (baseline(scale) - (bottom + height / 2.0) * scale);
    (scale, dx, dy)
}

/// [`shape_cell`], with icons level with the text around them. The icon font has
/// its own ascent and draws icons larger than letters, so a clock hung below the
/// time next to it and a logo sat right of the middle of its badge.
pub(super) fn shape_grid_cell(
    text_system: &gpui::WindowTextSystem,
    text: &str,
    font_size: Pixels,
    run: &TextRun,
    text_font: &Font,
    cell_width: Pixels,
    line_height: Pixels,
) -> (gpui::ShapedLine, Point<Pixels>) {
    let shaped = shape_cell(text_system, text, font_size, run, cell_width);
    let still = point(px(0.0), px(0.0));
    let mut chars = text.chars();
    let Some(ch) = chars.next().filter(|ch| chars.next().is_none() && is_icon(*ch)) else {
        return (shaped, still);
    };
    let text_id = text_system.resolve_font(text_font);
    let ink = shaped
        .runs
        .first()
        .and_then(|run| text_system.typographic_bounds(run.font_id, font_size, ch).ok());
    let cap = text_system.typographic_bounds(text_id, font_size, 'H').ok();
    let (Some(ink), Some(cap)) = (ink, cap) else { return (shaped, still) };
    if ink.size.height <= px(0.0) || cap.size.height <= px(0.0) {
        return (shaped, still);
    }
    // The same baseline as `ShapedLine::paint`.
    let baseline = |ascent: Pixels, descent: Pixels| {
        (line_height.as_f32() - ascent.as_f32() - descent.as_f32()) / 2.0 + ascent.as_f32()
    };
    let letter = text_system.shape_line(
        SharedString::new_static("H"),
        font_size,
        &[TextRun { len: 1, font: text_font.clone(), ..run.clone() }],
        None,
    );
    let cap_height = cap.size.height.as_f32();
    let (scale, dx, dy) = icon_placement(
        (
            ink.origin.x.as_f32(),
            ink.origin.y.as_f32(),
            ink.size.width.as_f32(),
            ink.size.height.as_f32(),
        ),
        cap_height,
        baseline(letter.ascent, letter.descent) - cap_height / 2.0,
        cell_width.as_f32(),
        |scale| baseline(shaped.ascent * scale, shaped.descent * scale),
    );
    let icon = if scale < 1.0 {
        shape_cell(text_system, text, font_size * scale, run, cell_width)
    } else {
        shaped
    };
    (icon, point(px(dx), px(dy)))
}

/// The cursor's margin above and below a capital letter, as a share of its height.
const CURSOR_MARGIN: f32 = 0.15;

/// Top and height of the cursor for capitals `cap_height` tall on `baseline`.
fn cursor_band(baseline: f32, cap_height: f32, line_height: f32) -> (f32, f32) {
    let margin = cap_height * CURSOR_MARGIN;
    let top = (baseline - cap_height - margin).max(0.0);
    (top, (baseline + margin).min(line_height) - top)
}

/// Where a block or bar cursor sits in its line (top, height): as tall as the
/// letters, not as the line, whose spacing made it stand out over the text.
pub(super) fn cursor_extent(
    text_system: &gpui::WindowTextSystem,
    font: &Font,
    font_size: Pixels,
    line_height: Pixels,
) -> (Pixels, Pixels) {
    let run = TextRun {
        len: 1,
        font: font.clone(),
        color: gpui::Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let letter = text_system.shape_line(SharedString::new_static("H"), font_size, &[run], None);
    let cap = text_system.typographic_bounds(text_system.resolve_font(font), font_size, 'H');
    let Some(cap) = cap.ok().filter(|cap| cap.size.height > px(0.0)) else {
        return (px(0.0), line_height);
    };
    let line = line_height.as_f32();
    let (ascent, descent) = (letter.ascent.as_f32(), letter.descent.as_f32());
    let baseline = (line - ascent - descent) / 2.0 + ascent;
    let (top, height) = cursor_band(baseline, cap.size.height.as_f32(), line);
    (px(top), px(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_centred_on_capitals_and_on_their_cell() {
        // A 22 px clock beside 16 px capitals whose middle is 16 px down a line.
        let baseline = |scale: f32| 20.0 + scale;
        let (scale, dx, dy) = icon_placement((1.0, -3.0, 22.0, 22.0), 16.0, 16.0, 13.0, baseline);
        assert!((22.0 * scale - 17.6).abs() < 1e-3);
        assert!((dx + (1.0 + 11.0) * scale - 6.5).abs() < 1e-3);
        assert!((dy + baseline(scale) - (-3.0 + 11.0) * scale - 16.0).abs() < 1e-3);
        // A small icon is moved, never enlarged.
        assert_eq!(icon_placement((0.0, 0.0, 8.0, 8.0), 16.0, 16.0, 13.0, baseline).0, 1.0);
    }

    #[test]
    fn the_cursor_is_centred_on_capitals_and_stays_in_its_line() {
        let (top, height) = cursor_band(16.0, 10.0, 22.0);
        assert!((top - 4.5).abs() < 1e-3 && (height - 13.0).abs() < 1e-3);
        assert!((top + height / 2.0 - 11.0).abs() < 1e-3, "the middle of the capitals");
        assert_eq!(cursor_band(10.0, 10.0, 11.0), (0.0, 11.0));
    }

    #[test]
    fn powerline_shapes_and_letters_keep_their_place() {
        assert!(is_icon('\u{f017}') && is_icon('\u{e70f}') && is_icon('\u{e0a0}'));
        assert!(!is_icon('\u{e0b0}') && !is_icon('\u{e0b6}') && !is_icon('a'));
    }
}
