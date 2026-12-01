//! One Ceteris theme's colours and their projection onto Pebrel's theme model.
//!
//! Purpose: every source (generated catalog, live Legado palette, user CSS file) ends as a
//! [`Look`]: the Electron interface tokens it needs plus the xterm palette. `definition`
//! maps that onto [`ThemeDefinition`], the single runtime theme value the GPUI shell reads.
//!
//! Mapping (Electron role to Pebrel anchor), chosen so the same surfaces line up:
//! - shell (sidebar, title bar, tab strip) = `--color-bg-secondary`
//! - background (panels, settings page) = `--color-bg-primary`
//! - foreground / muted = `--color-text-primary` / `--color-text-secondary`
//! - accent = `--md-primary`; selection = `--md-secondary-container` (MD3 chosen pill)
//! - line = `--md-outline-variant`; frame = `--md-outline`
//! - error / success / warning / info = `--color-danger` / `-success` / `-warning` / `-info`
//!
//! Do not read files or settings here.

use std::collections::HashMap;

use pebrel_settings::{IndexedPalette, Rgb8, ThemeAppearance, ThemeDefinition, ThemeName};

use super::css_color::Color;

/// Interface tokens a [`Look`] must carry; the mapping above reads exactly these.
pub(crate) const REQUIRED_UI: [&str; 12] = [
    "--color-bg-primary",
    "--color-bg-secondary",
    "--color-text-primary",
    "--color-text-secondary",
    "--md-primary",
    "--md-secondary-container",
    "--md-outline-variant",
    "--md-outline",
    "--color-danger",
    "--color-success",
    "--color-warning",
    "--color-info",
];

#[derive(Clone, Debug)]
pub(crate) struct TerminalLook {
    pub(crate) background: Color,
    pub(crate) foreground: Color,
    pub(crate) cursor: Color,
    pub(crate) cursor_text: Color,
    /// xterm paints the selection as a translucent overlay; alpha is kept.
    pub(crate) selection: Color,
    pub(crate) ansi: [Color; 16],
    /// Electron's LIGHT_EXTENDED_ANSI: grey ramp 232..255 compressed to stay readable.
    pub(crate) light_ramp: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Look {
    pub(crate) dark: bool,
    pub(crate) ui: HashMap<String, Color>,
    pub(crate) terminal: TerminalLook,
}

impl Look {
    /// Build the runtime theme value.
    ///
    /// Errors name the missing token; only an incomplete [`Look`] from a new source can fail,
    /// the generated catalog is checked by tests.
    pub(crate) fn definition(&self, name: &str) -> Result<ThemeDefinition, String> {
        // `base` only feeds features still keyed by Pebrel's enum (syntax colours, the legacy
        // chrome skin); pick the built-in of the same lightness.
        let base = if self.dark { ThemeName::Nord } else { ThemeName::SilverLight };
        let mut definition = ThemeDefinition::from_builtin(base);
        definition.name = name.to_owned();
        definition.appearance =
            if self.dark { ThemeAppearance::Dark } else { ThemeAppearance::Light };

        let paper = if self.dark { [0; 3] } else { [255; 3] };
        let token = |key: &str| {
            self.ui.get(key).copied().ok_or_else(|| {
                format!("theme {name}: interface colour {key} is missing; regenerate the catalog")
            })
        };
        let background = token("--color-bg-primary")?.over(paper);
        let solid = |key: &str| token(key).map(|color| color.over(background));
        let rgba = |key: &str| {
            token(key).map(|color| {
                let [r, g, b] = color.rgb8();
                [r, g, b, color.alpha8()]
            })
        };

        let ui = &mut definition.ui;
        ui.derive = false;
        ui.shell = solid("--color-bg-secondary")?;
        ui.background = background;
        ui.foreground = solid("--color-text-primary")?;
        ui.muted = solid("--color-text-secondary")?;
        ui.accent = solid("--md-primary")?;
        ui.selection = rgba("--md-secondary-container")?;
        ui.line = rgba("--md-outline-variant")?;
        ui.frame = solid("--md-outline")?;
        ui.error = solid("--color-danger")?;
        ui.success = solid("--color-success")?;
        ui.warning = solid("--color-warning")?;
        ui.info = solid("--color-info")?;

        let t = &self.terminal;
        let term_background = t.background.over(paper);
        let on_term = |color: Color| color.over(term_background);
        let mut palette = IndexedPalette::from_ansi(t.ansi.map(on_term));
        if t.light_ramp {
            for index in 232..256 {
                let level = (8 + (index - 232) * 4) as u8;
                palette.set(index, [level; 3]);
            }
        }
        let cursor = on_term(t.cursor);
        let terminal = &mut definition.terminal;
        terminal.background = term_background;
        terminal.foreground = on_term(t.foreground);
        terminal.cursor = Some(cursor);
        terminal.cursor_stroke = Some(cursor);
        terminal.cursor_text = Some(on_term(t.cursor_text));
        terminal.selection_background = Some(on_term(t.selection));
        // xterm keeps each cell's own colour under the selection.
        terminal.selection_foreground = None;
        terminal.palette = palette;
        Ok(definition)
    }
}

/// The [`Look`] of a fixed catalog theme. Live themes have no colours in the catalog.
pub(crate) fn catalog_look(theme: &super::CatalogTheme) -> Result<Look, String> {
    let (Some(ui), Some(t)) = (&theme.ui, &theme.terminal) else {
        return Err(format!(
            "Ceteris theme {} is live; build it with legado_live from a seed",
            theme.id
        ));
    };
    if t.ansi.len() != 16 {
        return Err(format!(
            "Ceteris theme {} has {} ANSI colours, expected 16",
            theme.id,
            t.ansi.len()
        ));
    }
    let what = |key: &str| format!("{}.{key}", theme.id);
    Ok(Look {
        dark: theme.dark,
        ui: ui.iter().map(|(key, value)| (key.clone(), hex(value, &what(key)))).collect(),
        terminal: TerminalLook {
            background: hex(&t.background, &what("background")),
            foreground: hex(&t.foreground, &what("foreground")),
            cursor: hex(&t.cursor, &what("cursor")),
            cursor_text: hex(&t.cursor_text, &what("cursor_text")),
            selection: hex(&t.selection, &what("selection")),
            ansi: std::array::from_fn(|i| hex(&t.ansi[i], &what("ansi"))),
            light_ramp: t.light_ramp,
        },
    })
}

/// Parse a catalog colour, which the generator always writes as hex.
pub(crate) fn hex(value: &str, what: &str) -> Color {
    super::css_color::parse_hex(value).unwrap_or_else(|| {
        panic!("ceteris_themes/catalog.json: {what} is `{value}`, not hex; regenerate the catalog")
    })
}

pub(crate) fn rgb_hex(color: Rgb8) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}
