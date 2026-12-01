//! Writing user theme files: the commented standard template (Electron ADR-026).
//!
//! Purpose: the text is a port of `buildThemeTemplate` in `src/shared/custom-themes.ts`, so a
//! file made here and one made by the Electron build are the same bytes
//! (`fixtures/custom_css.json` checks it). The folder keeps `_template.css` as a reference;
//! "New from current theme" writes the current colours into a new file.
//!
//! Do not parse files here; `custom_css.rs` reads them.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use super::css_color::Color;
use super::custom_css::{TERMINAL_PROPS, UI_TOKENS, slugify};
use super::look::Look;

/// File name of the reference copy; the leading `_` keeps it out of the theme list.
pub(crate) const TEMPLATE_FILE_NAME: &str = "_template.css";

/// Where each interface token shows up, in the template comments (Electron UI_TOKENS).
const UI_TOKEN_NOTES: [&str; 15] = [
    "Main background: terminal area, settings page",
    "Side bar, title bar, tab strip",
    "Menus, dialogs, cards",
    "Row under the mouse",
    "Selected row or tab",
    "Scroll bar thumb, strong fills",
    "Main text",
    "Secondary text, subtitles",
    "Hints, placeholders, counts",
    "Errors, close buttons",
    "Warnings",
    "Running and success states",
    "Links and information",
    "Second accent",
    "Main accent: buttons, focus rings, selection",
];

/// Values for one template: the `@name`, light or dark, the 15 interface colours (empty
/// when unknown, for the user to fill) and the 21 terminal colours in TERMINAL_PROPS order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TemplateValues {
    pub(crate) name: String,
    pub(crate) dark: bool,
    pub(crate) tokens: [Option<String>; 15],
    pub(crate) terminal: [String; 21],
}

fn css_hex(color: Color) -> String {
    let [r, g, b] = color.rgb8();
    if color.alpha8() == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{:02x}", color.alpha8())
    }
}

impl TemplateValues {
    /// The colours of a theme as the template writes them.
    pub(crate) fn from_look(name: &str, look: &Look) -> Self {
        let t = &look.terminal;
        let mut terminal = vec![t.background, t.foreground, t.cursor, t.cursor_text, t.selection];
        terminal.extend(t.ansi);
        Self {
            name: name.to_owned(),
            dark: look.dark,
            tokens: std::array::from_fn(|i| look.ui.get(UI_TOKENS[i]).copied().map(css_hex)),
            terminal: std::array::from_fn(|i| css_hex(terminal[i])),
        }
    }
}

impl TemplateValues {
    /// Values for a theme known only as a Pebrel definition (a Pebrel built-in or library
    /// theme). Tokens Pebrel has no colour for stay empty for the user to fill, as Electron
    /// leaves unknown ones.
    pub(crate) fn from_definition(
        name: &str,
        definition: &pebrel_settings::ThemeDefinition,
    ) -> Self {
        let ui = definition.resolved_ui();
        let hex = |rgb: [u8; 3]| css_hex(Color::opaque(rgb));
        let known = |token: &str| match token {
            "--color-bg-primary" => Some(ui.background),
            "--color-bg-secondary" => Some(ui.shell),
            "--color-bg-active" => Some(ui.selection_rgb()),
            "--color-text-primary" => Some(ui.foreground),
            "--color-text-secondary" => Some(ui.muted),
            "--color-danger" => Some(ui.error),
            "--color-warning" => Some(ui.warning),
            "--color-success" => Some(ui.success),
            "--color-info" => Some(ui.info),
            "--color-accent-special" => Some(ui.accent),
            _ => None,
        };
        let t = &definition.terminal;
        let mut terminal = vec![
            t.background,
            t.foreground,
            t.cursor.unwrap_or(t.foreground),
            t.cursor_text.unwrap_or(t.background),
            t.selection_background.unwrap_or(ui.selection_rgb()),
        ];
        terminal.extend(t.palette.ansi_colors());
        Self {
            name: name.to_owned(),
            dark: !definition.appearance.is_light(),
            tokens: std::array::from_fn(|i| known(UI_TOKENS[i]).map(hex)),
            terminal: std::array::from_fn(|i| hex(terminal[i])),
        }
    }
}

/// The standard theme file text, byte for byte what Electron's `buildThemeTemplate` writes.
pub(crate) fn build(v: &TemplateValues) -> String {
    let pad = |s: String, n: usize| {
        let width = s.chars().count();
        format!("{s}{}", " ".repeat(n.saturating_sub(width).max(1)))
    };
    let ui: Vec<String> = UI_TOKENS
        .iter()
        .zip(UI_TOKEN_NOTES)
        .zip(&v.tokens)
        .map(|((token, note), value)| {
            let declaration = format!("{token}: {};", value.as_deref().unwrap_or(""));
            format!("  {}/* {note} */", pad(declaration, 44))
        })
        .collect();
    let term: Vec<String> = TERMINAL_PROPS
        .iter()
        .zip(&v.terminal)
        .map(|(prop, value)| format!("  {prop}: {value};"))
        .collect();
    format!(
        "/*
 * @name {name}
 *
 * A Ceteris theme. Edit the colours below and save: open windows update right away.
 *
 * How it works
 *   Each .css file in this folder is one theme, listed under \"Custom\" in
 *   Settings > Appearance > Theme. The file name becomes the theme id, so renaming
 *   the file means picking the theme again. The @name line above is the menu label.
 *   Files whose names start with an underscore are skipped (like _template.css).
 *
 *   Colours can be any CSS colour: #hex, rgb(), hsl(), or var(--another-property).
 *   The terminal reads only #hex values and var() links, so keep those as hex.
 */

:root {{
  /* Light or dark. Sets native scroll bars and menus, and which stock terminal
     colours fill any terminal property you delete. */
  color-scheme: {scheme};

  /* Interface colours. Every built-in theme defines these 15. */
{ui}

  /* Terminal colours. Delete any line to fall back: background, text, cursor and
     selection follow the interface colours above, the 16 ANSI colours use a stock set. */
{term}

  /* Optional: the interface font. */
  /* --ui-font-family: 'Segoe UI', system-ui, sans-serif; */
}}

/*
 * Optional: any other CSS rules. They apply only while this theme is selected.
 * Example, square tabs:
 *
 * .tab {{ border-radius: 0; }}
 */
",
        name = v.name,
        scheme = if v.dark { "dark" } else { "light" },
        ui = ui.join("\n"),
        term = term.join("\n"),
    )
}

/// Create the folder and `_template.css` when missing (Electron `ensureFolder`). An existing
/// template is never overwritten, so a user's edits to it survive.
pub(crate) fn ensure_folder(dir: &Path, reference: &TemplateValues) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| {
        format!(
            "create the themes folder {}: {error}. The data folder may be read only or the disk \
             full",
            dir.display()
        )
    })?;
    match create_new(&dir.join(TEMPLATE_FILE_NAME), &build(reference)) {
        Ok(()) | Err(CreateError::Exists) => Ok(()),
        Err(CreateError::Io(error)) => Err(error),
    }
}

/// Write a new theme file named after `values.name`; `-2`, `-3`... are added when the name
/// is taken, and the `@name` gets the same number. Returns the file path.
pub(crate) fn create(dir: &Path, values: &TemplateValues) -> Result<PathBuf, String> {
    let base = Some(slugify(&values.name)).filter(|s| !s.is_empty()).unwrap_or("my-theme".into());
    for n in 1..1000 {
        let file = if n == 1 { format!("{base}.css") } else { format!("{base}-{n}.css") };
        let name = if n == 1 { values.name.clone() } else { format!("{} {n}", values.name) };
        let path = dir.join(&file);
        match create_new(&path, &build(&TemplateValues { name, ..values.clone() })) {
            Ok(()) => return Ok(path),
            Err(CreateError::Exists) => continue,
            Err(CreateError::Io(error)) => return Err(error),
        }
    }
    Err(format!("no free file name for `{base}` in {}; remove some theme files", dir.display()))
}

enum CreateError {
    Exists,
    Io(String),
}

/// Create a file that must not exist yet, so two clicks never overwrite each other.
fn create_new(path: &Path, text: &str) -> Result<(), CreateError> {
    let mut file = match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(CreateError::Exists);
        },
        Err(error) => {
            return Err(CreateError::Io(format!(
                "write {}: {error}. The themes folder may be read only or the disk full",
                path.display()
            )));
        },
    };
    file.write_all(text.as_bytes())
        .map_err(|error| CreateError::Io(format!("write {}: {error}", path.display())))
}
