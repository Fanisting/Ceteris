//! The recommended terminal fonts (fonts-zoom, Electron `font-detection.ts`):
//! shown first in the terminal font picker, each marked when it is not
//! installed so the user knows why it does not apply.
//!
//! Pure: installed family names in, the group out. The picker rows live in
//! `gpui_shell/settings_pane/ceteris_fonts.rs`.

use crate::font_install::SystemFontFamily;

/// In Electron's order: good coding fonts that cover Windows, and a CJK
/// monospace one for Chinese text.
pub(crate) const RECOMMENDED: [&str; 4] =
    ["Cascadia Mono", "JetBrains Mono", "Consolas", "LXGW WenKai Mono"];

/// Each recommended family with whether this machine has it (names compare
/// without case, as font families do on Windows).
pub(crate) fn recommended(installed: &[SystemFontFamily]) -> Vec<(&'static str, bool)> {
    RECOMMENDED
        .iter()
        .map(|name| (*name, installed.iter().any(|family| family.name.eq_ignore_ascii_case(name))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn family(name: &str) -> SystemFontFamily {
        SystemFontFamily { name: name.to_owned(), monospaced: true }
    }

    #[test]
    fn keeps_electron_order_and_marks_what_is_missing() {
        let installed = [family("consolas"), family("Cascadia Mono"), family("Arial")];
        assert_eq!(
            recommended(&installed),
            vec![
                ("Cascadia Mono", true),
                ("JetBrains Mono", false),
                ("Consolas", true),
                ("LXGW WenKai Mono", false),
            ]
        );
    }
}
