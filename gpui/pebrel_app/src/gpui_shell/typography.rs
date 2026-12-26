//! UI 的西文和中文回退独立于终端字体组；中文只复用本机字库。

use std::borrow::Cow;

use gpui::{App, Font, FontFallbacks, Global, font};
use gpui_component::ActiveTheme as _;

/// The bundled interface font.
const BUNDLED_UI_FONT_FAMILY: &str = "Geist";
/// The default interface font. Ceteris uses Segoe UI on Windows, as the
/// Electron build does; elsewhere the bundled Geist. Settings → Appearance
/// picks another (a comma group: the first font, then its fallbacks).
#[cfg(windows)]
pub(crate) const UI_FONT_FAMILY: &str = "Segoe UI";
#[cfg(not(windows))]
pub(crate) const UI_FONT_FAMILY: &str = BUNDLED_UI_FONT_FAMILY;
const UI_FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/GeistVF.ttf");

struct UiCjkFallbacks(Option<FontFallbacks>);
impl Global for UiCjkFallbacks {}

pub(super) fn init(cx: &mut App) {
    if let Err(error) = cx.text_system().add_fonts(vec![Cow::Borrowed(UI_FONT_BYTES)]) {
        super::try_write_stderr(format_args!(
            "[pebrel:gpui] cannot register {BUNDLED_UI_FONT_FAMILY}: {error}"
        ));
    }
    // 启动时只读取一次字体族名，不在 render 或鼠标事件里遍历系统字体。
    let installed = cx.text_system().all_font_names();
    let preferred = [
        "HarmonyOS Sans SC",
        "HarmonyOS Sans",
        "MiSans",
        "Source Han Sans SC",
        "思源黑体",
        "Noto Sans CJK SC",
        "Noto Sans SC",
        "PingFang SC",
        "Microsoft YaHei UI",
        "WenQuanYi Micro Hei",
    ];
    let families: Vec<String> = preferred
        .iter()
        .filter_map(|candidate| {
            installed.iter().find(|name| name.eq_ignore_ascii_case(candidate)).cloned()
        })
        .collect();
    cx.set_global(UiCjkFallbacks(
        (!families.is_empty()).then(|| FontFallbacks::from_fonts(families)),
    ));
}

/// The first family of the interface font group, or the default.
pub(super) fn ui_primary_family(chain: Option<&str>) -> String {
    chain
        .map(crate::font_install::font_family_chain)
        .and_then(|families| families.into_iter().next())
        .unwrap_or_else(|| UI_FONT_FAMILY.to_owned())
}

/// The terminal's own regular font with its fallbacks, for tab titles.
pub(super) fn terminal_font(cx: &App) -> Font {
    match cx.try_global::<super::config::Settings>() {
        Some(settings) => super::terminal::view::terminal_font(settings),
        None => font(cx.theme().mono_font_family.clone()),
    }
}

pub(super) fn ui_font(cx: &App) -> Font {
    let mut result = font(cx.theme().font_family.clone());
    // The rest of the chosen group comes before the CJK fallbacks.
    let mut families: Vec<String> = cx
        .try_global::<super::config::Settings>()
        .and_then(|settings| settings.ui_font_family.as_deref())
        .map(crate::font_install::font_family_chain)
        .map(|families| families.into_iter().skip(1).collect())
        .unwrap_or_default();
    if let Some(cjk) = cx.try_global::<UiCjkFallbacks>().and_then(|fonts| fonts.0.as_ref()) {
        families.extend(cjk.fallback_list().iter().cloned());
    }
    result.fallbacks = (!families.is_empty()).then(|| FontFallbacks::from_fonts(families));
    result
}
