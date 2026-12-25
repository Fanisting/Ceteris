//! The fonts of terminal cells, shared by the grid (`element.rs`) and the pinned
//! typing line (`type_line.rs`) so both draw a cell the same way.

use gpui::{App, Font};

use super::TerminalView;

/// Regular, bold, italic, bold italic.
type Styles = [Font; 4];

pub(super) struct GridFonts {
    pub(super) base: Styles,
    cjk: Option<Styles>,
    icon: Option<Styles>,
    cjk_bold_regular: bool,
}

impl GridFonts {
    pub(super) fn of(view: &TerminalView, cx: &App) -> Self {
        let base = [
            view.font.clone(),
            view.font_bold.clone(),
            view.font_italic.clone(),
            view.font_bold_italic.clone(),
        ];
        let settings = cx.try_global::<crate::gpui_shell::config::Settings>();
        // 全宽（CJK 等）bold run 的字形策略（设置 `cjk_bold_regular`，默认
        // 开）：bold 只提亮颜色（resolve 已做），字形保持 Regular——旧壳
        // `wide_bold_use_regular` 的同义移植。CJK 假粗体在小字号糊成一团，
        // 这是旧壳早已裁定过的取舍。
        let cjk_bold_regular = settings.map(|settings| settings.cjk_bold_regular).unwrap_or(true);
        let cjk = settings.and_then(|settings| settings.font_cjk.clone());
        // Ceteris: Nerd Font icons (Private Use Area) go to the bundled Maple
        // when the font group lists it behind another font (by default behind
        // Cascadia Mono, which has no icons). GPUI on Windows looks fallback
        // fonts up among the installed fonts only, so Maple, loaded by the
        // app, never serves as a fallback and the icons would show as boxes.
        let icon = settings.and_then(|settings| {
            let families = crate::font_install::font_family_chain(&settings.font_family);
            let maple = crate::font_install::REQUIRED_FONT_FAMILY;
            let behind = families.first().is_some_and(|first| !first.eq_ignore_ascii_case(maple))
                && families.iter().any(|family| family.eq_ignore_ascii_case(maple));
            behind.then(|| {
                base.clone().map(|font| Font { family: maple.into(), fallbacks: None, ..font })
            })
        });
        Self { base, cjk, icon, cjk_bold_regular }
    }

    pub(super) fn pick(&self, bold: bool, italic: bool, wide: bool, icon: bool) -> Font {
        let style = |bold: bool| usize::from(bold) + 2 * usize::from(italic);
        if let Some(fonts) = self.icon.as_ref().filter(|_| icon) {
            return fonts[style(bold)].clone();
        }
        let bold = bold && !(wide && self.cjk_bold_regular);
        let fonts = self.cjk.as_ref().filter(|_| wide).unwrap_or(&self.base);
        fonts[style(bold)].clone()
    }
}
