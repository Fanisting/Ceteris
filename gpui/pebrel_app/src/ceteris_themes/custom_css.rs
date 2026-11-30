//! User theme files (Electron ADR-026): `<data dir>/themes/*.css`, id `custom:<slug>`.
//!
//! Purpose: read the same files the Electron build reads. Colours come from the first
//! top level `:root { ... }` block, with the variable names of the built-in themes (the 15
//! `--color-*` tokens, optional `--md-*` roles, `color-scheme`, the 21 `--terminal-*`
//! colours). The terminal part is a port of `parseCustomTheme` in
//! `src/shared/custom-themes.ts`; the interface part resolves the file over the Electron
//! `:root` declarations, as Chromium would.
//!
//! Loss against Electron: any CSS rule outside `:root` (for example `.tab { border-radius:
//! 0 }`) styled the Electron DOM while the theme was selected. GPUI has no DOM, so those rules
//! are ignored; only the variables above take effect.
//!
//! Do not watch the folder or write files here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::catalog::catalog;
use super::css_color::{self, Color};
use super::look::{Look, REQUIRED_UI, TerminalLook};

pub(crate) const PREFIX: &str = "custom:";
/// Files starting with this are skipped; Electron ships `_template.css` this way.
const IGNORED_FILE_PREFIX: char = '_';

/// The 15 interface tokens every built-in theme defines (Electron UI_TOKENS).
pub(crate) const UI_TOKENS: [&str; 15] = [
    "--color-bg-primary",
    "--color-bg-secondary",
    "--color-bg-elevated",
    "--color-bg-hover",
    "--color-bg-active",
    "--color-bg-strong",
    "--color-text-primary",
    "--color-text-secondary",
    "--color-text-muted",
    "--color-danger",
    "--color-warning",
    "--color-success",
    "--color-info",
    "--color-accent-secondary",
    "--color-accent-special",
];

/// Terminal property for each slot, in [`TERMINAL_SLOTS`] order (xterm ITheme keys).
pub(crate) const TERMINAL_PROPS: [&str; 21] = [
    "--terminal-background",
    "--terminal-foreground",
    "--terminal-cursor",
    "--terminal-cursor-text",
    "--terminal-selection",
    "--terminal-black",
    "--terminal-red",
    "--terminal-green",
    "--terminal-yellow",
    "--terminal-blue",
    "--terminal-magenta",
    "--terminal-cyan",
    "--terminal-white",
    "--terminal-bright-black",
    "--terminal-bright-red",
    "--terminal-bright-green",
    "--terminal-bright-yellow",
    "--terminal-bright-blue",
    "--terminal-bright-magenta",
    "--terminal-bright-cyan",
    "--terminal-bright-white",
];

/// Windows Terminal Campbell, for dark files that leave ANSI colours out.
const DARK_ANSI: [&str; 16] = [
    "#0c0c0c", "#e74856", "#16c60c", "#f9f1a5", "#3b78ff", "#b4009e", "#61d6d6", "#cccccc",
    "#767676", "#ff6b77", "#5be35b", "#fff8c4", "#78a6ff", "#e05ad0", "#9ff1f1", "#f2f2f2",
];
/// Readable on white, for light files that leave ANSI colours out.
const LIGHT_ANSI: [&str; 16] = [
    "#1f2328", "#c2232f", "#1a7f37", "#8a6100", "#0b5cc4", "#8e3fb5", "#0f7480", "#6e7781",
    "#57606a", "#a0111f", "#116329", "#6c4a00", "#0a4699", "#6e2b91", "#0a5a63", "#24292f",
];

#[derive(Clone, Debug)]
pub(crate) struct CustomTheme {
    /// `custom:<slug>`.
    pub(crate) id: String,
    /// From the `@name` line, else the file name.
    pub(crate) name: String,
    pub(crate) file: String,
    pub(crate) dark: bool,
    pub(crate) look: Look,
    /// Problems found while reading, each a sentence the picker can show.
    pub(crate) warnings: Vec<String>,
}

/// Lower case ASCII letters and digits joined by single hyphens; "" when nothing is left.
pub(crate) fn slugify(text: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in text.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    out
}

/// Theme id for a file name, or `None` when the file is not a theme file.
pub(crate) fn theme_id_for_file(file: &str) -> Option<String> {
    let stem = file.len().checked_sub(4).filter(|&n| file[n..].eq_ignore_ascii_case(".css"))?;
    if file.starts_with(IGNORED_FILE_PREFIX) {
        return None;
    }
    let slug = slugify(&file[..stem]);
    (!slug.is_empty()).then(|| format!("{PREFIX}{slug}"))
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => {
                // An unclosed comment is not a match for the TypeScript regex; keep the text.
                out.push_str(&rest[start..]);
                return out;
            },
        }
    }
    out.push_str(rest);
    out
}

/// Body of the first top level `:root { ... }` block.
fn find_root_block(css: &str) -> Option<&str> {
    let bytes = css.as_bytes();
    let mut search = 0;
    let open = loop {
        let at = search + css[search..].find(":root")?;
        let before_ok = at == 0
            || matches!(bytes[at - 1], b' ' | b'\t' | b'\n' | b'\r' | b';' | b'}')
            || bytes[at - 1].is_ascii_whitespace();
        let after = css[at + 5..].trim_start();
        if before_ok && after.starts_with('{') {
            break css.len() - after.len() + 1;
        }
        search = at + 5;
    };
    let mut depth = 1;
    for (offset, c) in css[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&css[open..open + offset]);
                }
            },
            _ => {},
        }
    }
    None
}

/// `name: value;` pairs at the top level of a block; nested rules are skipped.
fn read_declarations(block: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut depth = 0usize;
    let mut current = String::new();
    let mut flush = |current: &mut String| {
        if let Some(colon) = current.find(':').filter(|&c| c > 0) {
            out.insert(current[..colon].trim().to_owned(), current[colon + 1..].trim().to_owned());
        }
        current.clear();
    };
    for c in block.chars() {
        if c == '{' {
            depth += 1;
        }
        if depth == 0 && c != ';' && c != '}' {
            current.push(c);
        }
        if c == '}' {
            depth = depth.saturating_sub(1);
        }
        if (c == ';' || c == '}') && depth == 0 {
            flush(&mut current);
        }
    }
    flush(&mut current);
    out
}

/// Follow `var(--x[, fallback])` through the file's declarations, as written otherwise.
fn resolve_value(value: &str, decls: &HashMap<String, String>, depth: usize) -> String {
    let v = value.trim();
    let Some(inner) = v.strip_prefix("var(").and_then(|rest| rest.strip_suffix(')')) else {
        return v.to_owned();
    };
    if depth > 8 {
        return v.to_owned();
    }
    let (name, fallback) = match inner.split_once(',') {
        Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
        None => (inner.trim(), None),
    };
    if !name.starts_with("--") {
        return v.to_owned();
    }
    match (decls.get(name), fallback) {
        (Some(target), _) => resolve_value(target, decls, depth + 1),
        (None, Some(fallback)) if !fallback.is_empty() => resolve_value(fallback, decls, depth + 1),
        _ => v.to_owned(),
    }
}

/// The capture of `/@name\s+([^\n*]+)/` including its backtracking: greedy whitespace, then
/// the longest run without a newline or `*`.
fn name_line(text: &str) -> Option<&str> {
    let label = |c: char| c != '\n' && c != '*';
    for (at, _) in text.match_indices("@name") {
        let rest = &text[at + 5..];
        // Byte offset after each whitespace character of the leading run.
        let ends: Vec<usize> = rest
            .char_indices()
            .take_while(|(_, c)| c.is_whitespace())
            .map(|(i, c)| i + c.len_utf8())
            .collect();
        // Give back whitespace from the end until the next character can start the capture.
        for &start in ends.iter().rev() {
            let tail = &rest[start..];
            if tail.chars().next().is_some_and(label) {
                let end = tail.find(|c: char| !label(c)).unwrap_or(tail.len());
                return Some(&tail[..end]);
            }
        }
    }
    None
}

fn luminance(value: &str) -> Option<f64> {
    let color = css_color::parse_hex(value)?;
    let lin = |v: f64| {
        let c = v / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    Some(0.2126 * lin(color.rgb[0]) + 0.7152 * lin(color.rgb[1]) + 0.0722 * lin(color.rgb[2]))
}

/// Parse one file. Never fails: problems become warnings and missing values fall back, so a
/// half written file still shows in the picker while the user edits it. `None` when the
/// file name is not a theme file.
pub(crate) fn parse(file: &str, text: &str) -> Option<CustomTheme> {
    let id = theme_id_for_file(file)?;
    let mut warnings = Vec::new();
    let name = name_line(text)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map_or_else(|| file[..file.len() - 4].to_owned(), str::to_owned);

    let body = strip_comments(text);
    let root = find_root_block(&body);
    if root.is_none() {
        warnings.push("No :root { ... } block found, so no colours were read.".to_owned());
    }
    let decls = read_declarations(root.unwrap_or(""));
    let missing: Vec<&str> =
        UI_TOKENS.iter().copied().filter(|token| !decls.contains_key(*token)).collect();
    if root.is_some() && !missing.is_empty() {
        warnings.push(format!(
            "Missing {}. The built-in default colours fill these in.",
            missing.join(", ")
        ));
    }
    let get = |prop: &str| decls.get(prop).map(|v| resolve_value(v, &decls, 0));

    let scheme = get("color-scheme").unwrap_or_default().to_lowercase();
    let bg = get("--color-bg-primary").unwrap_or_default();
    let dark = if scheme.contains("light") && !scheme.contains("dark") {
        false
    } else if scheme.contains("dark") {
        true
    } else {
        luminance(&bg).is_none_or(|l| l < 0.4)
    };

    let ansi = if dark { DARK_ANSI } else { LIGHT_ANSI };
    let background = get("--terminal-background").unwrap_or_else(|| {
        if bg.is_empty() {
            (if dark { "#1e1e1e" } else { "#ffffff" }).to_owned()
        } else {
            bg.clone()
        }
    });
    let defaults: [String; 21] = std::array::from_fn(|slot| match slot {
        0 => background.clone(),
        1 => get("--color-text-primary")
            .unwrap_or_else(|| (if dark { "#e6e6e6" } else { "#1f2328" }).to_owned()),
        2 => get("--color-accent-special")
            .unwrap_or_else(|| (if dark { "#e6e6e6" } else { "#1f2328" }).to_owned()),
        3 => background.clone(),
        4 => get("--color-bg-active")
            .unwrap_or_else(|| (if dark { "#264f78" } else { "#add6ff" }).to_owned()),
        n => ansi[n - 5].to_owned(),
    });
    // Last resort when even the default is not a colour (a broken --color-* value).
    let stock = |slot: usize| match slot {
        0 | 3 => {
            if dark {
                "#1e1e1e"
            } else {
                "#ffffff"
            }
        },
        1 | 2 => {
            if dark {
                "#e6e6e6"
            } else {
                "#1f2328"
            }
        },
        4 => {
            if dark {
                "#264f78"
            } else {
                "#add6ff"
            }
        },
        n => ansi[n - 5],
    };
    let terminal: [Color; 21] = std::array::from_fn(|slot| {
        let value = get(TERMINAL_PROPS[slot]).unwrap_or_else(|| defaults[slot].clone());
        css_color::evaluate(&value, &decls).unwrap_or_else(|error| {
            warnings.push(format!("{}: {error}. Using the default colour.", TERMINAL_PROPS[slot]));
            css_color::evaluate(&defaults[slot], &decls).unwrap_or_else(|_| {
                css_color::parse_hex(stock(slot)).expect("stock terminal colours are hex")
            })
        })
    });

    let look = Look {
        dark,
        ui: interface(&decls, &mut warnings),
        terminal: TerminalLook {
            background: terminal[0],
            foreground: terminal[1],
            cursor: terminal[2],
            cursor_text: terminal[3],
            selection: terminal[4],
            ansi: std::array::from_fn(|i| terminal[5 + i]),
            light_ramp: !dark,
        },
    };
    Some(CustomTheme { id, name, file: file.to_owned(), dark, look, warnings })
}

/// Interface roles: the file's `:root` over the Electron `:root` declarations, resolved
/// together, so `--md-*` roles the file leaves out are derived from its own colours.
fn interface(file: &HashMap<String, String>, warnings: &mut Vec<String>) -> HashMap<String, Color> {
    let base = &catalog().custom_base;
    let mut merged = base.clone();
    merged.extend(file.iter().map(|(k, v)| (k.clone(), v.clone())));
    // The 15 tokens feed "New theme from current"; the Material roles feed the mapping.
    UI_TOKENS
        .iter()
        .chain(REQUIRED_UI.iter().filter(|key| !UI_TOKENS.contains(key)))
        .map(|key| {
            let value = merged.get(*key).map(String::as_str).unwrap_or("");
            let color = css_color::evaluate(value, &merged).unwrap_or_else(|error| {
                warnings.push(format!("{key}: {error}. Using the default colour."));
                css_color::evaluate(&base[*key], base)
                    .expect("Electron :root colours resolve; the catalog test checks this")
            });
            ((*key).to_owned(), color)
        })
        .collect()
}

/// The folder Electron and this build both use: `<data dir>/themes`.
pub(crate) fn themes_dir() -> PathBuf {
    crate::platform::dirs::data_dir().join("themes")
}

/// Read every theme file in `dir`, sorted by name. A missing folder is an empty list; an
/// unreadable folder or file is an error string naming the path.
pub(crate) fn list(dir: &Path) -> (Vec<CustomTheme>, Vec<String>) {
    let mut themes = Vec::new();
    let mut errors = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (themes, errors),
        Err(error) => {
            errors.push(format!("Could not list theme files in {}: {error}", dir.display()));
            return (themes, errors);
        },
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                errors.push(format!("Could not read an entry in {}: {error}", dir.display()));
                continue;
            },
        };
        let Some(file) = entry.file_name().to_str().map(str::to_owned) else { continue };
        if theme_id_for_file(&file).is_none() {
            continue;
        }
        match std::fs::read_to_string(entry.path()) {
            Ok(text) => themes.extend(parse(&file, &text)),
            Err(error) => errors
                .push(format!("Could not read theme file {}: {error}", entry.path().display())),
        }
    }
    themes.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    (themes, errors)
}

/// Load the file behind `custom:<slug>`. Two files can share a slug (`My Theme.css`,
/// `my-theme.css`); the first by name wins, as in the picker.
pub(crate) fn load(dir: &Path, id: &str) -> Result<CustomTheme, String> {
    let (themes, errors) = list(dir);
    themes.into_iter().find(|theme| theme.id == id).ok_or_else(|| {
        let mut message = format!(
            "theme file for {id} was not found in {}; it may have been renamed or deleted. \
             Pick the theme again in Settings, Appearance",
            dir.display()
        );
        if !errors.is_empty() {
            message.push_str(&format!(" ({})", errors.join("; ")));
        }
        message
    })
}
