//! Ceteris colour themes on Pebrel's theme model.
//!
//! Purpose: one entry point for the 95 built-in Ceteris themes (generated from the Electron
//! build into `catalog.json`), the 4 Legado live themes (palette computed from a seed or the
//! Windows accent at runtime) and user theme files (`<data dir>/themes/*.css`). Each resolves
//! to a [`ThemeDefinition`]; the GPUI shell treats it like any custom theme.
//!
//! Selection is stored in the existing `custom_theme` setting as a reference string:
//! - `ceteris:<electron id>` for built-in themes, for example `ceteris:pearl-lapis`;
//! - `ceteris:<live id>;seed=<rrggbb>;style=<style>;contrast=<level>` for live themes;
//! - `custom:<slug>` for user files, the same id the Electron build stores.
//!
//! An absent `custom_theme` key means [`DEFAULT_REFERENCE`] (Legado MD3 Hidden Sea); an empty value
//! means a Pebrel built-in theme chosen in the picker.
//!
//! Do not put rendering or picker state here; `gpui_shell` owns those.

pub(crate) mod accent_follow;
mod catalog;
mod css_color;
pub(crate) mod custom_css;
pub(crate) mod legado_live;
mod look;
pub(crate) mod template;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use pebrel_settings::ThemeDefinition;

pub(crate) use catalog::{CatalogTheme, LiveSource, catalog};
pub(crate) use look::{Look, rgb_hex};

/// Reference prefix of built-in and live Ceteris themes.
pub(crate) const PREFIX: &str = "ceteris:";
/// The Electron default theme, used when a data dir has no theme choice yet.
pub(crate) const DEFAULT_REFERENCE: &str = pebrel_settings::CETERIS_DEFAULT_THEME;

/// Groups in Electron menu order; `custom` holds the user files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Group {
    Ceteris,
    Beamer,
    Legado,
    Pili,
    Custom,
}

impl Group {
    pub(crate) const ALL: [Self; 5] =
        [Self::Ceteris, Self::Beamer, Self::Legado, Self::Pili, Self::Custom];

    fn from_catalog(id: &str) -> Self {
        match id {
            "ceteris" => Self::Ceteris,
            "beamer" => Self::Beamer,
            "legado" => Self::Legado,
            "pili" => Self::Pili,
            other => panic!("catalog.json names unknown theme group `{other}`; regenerate it"),
        }
    }
}

/// Live theme parameters (Electron settings legadoSeedColor, legadoPaletteStyle,
/// legadoContrast).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LiveParams {
    pub(crate) seed: [u8; 3],
    pub(crate) style: &'static str,
    pub(crate) contrast: &'static str,
}

impl Default for LiveParams {
    fn default() -> Self {
        Self {
            seed: legado_live::parse_seed(&catalog().legado.default_seed)
                .expect("catalog default seed is #rrggbb"),
            style: legado_live::STYLES[0],
            contrast: legado_live::CONTRASTS[0].0,
        }
    }
}

/// A parsed `custom_theme` reference.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Reference {
    Builtin(&'static str),
    Live { id: &'static str, params: LiveParams },
    File(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReferenceError(pub(crate) String);

impl std::fmt::Display for ReferenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Built-in themes this build no longer lists (user decision 2026-12-06; the
/// list is `GPUI_DROPPED` in `gpui/tools/ceteris-themes/generate.mjs`), and
/// the theme a saved choice of one of them shows now: Ceteris Light for the
/// light ones, Ceteris Dark for the dark ones. Ceteris Light has Pili Lime's
/// colours, so a saved Pili Lime looks the same.
const RETIRED: &[(&str, &str)] = &[
    ("light-pink", "ceteris-light"),
    ("fairyfloss", "ceteris-dark"),
    ("ubuntu", "ceteris-dark"),
    ("windows-terminal", "ceteris-dark"),
    ("tokyo-night", "ceteris-dark"),
    ("tokyo-night-day", "ceteris-light"),
    ("pili-lime", "ceteris-light"),
];

/// The id to look up for a saved id: itself, or the replacement of a retired
/// theme. Every Pearl theme was light and is retired.
fn current_id(id: &str) -> &str {
    if id.starts_with("pearl-") {
        return "ceteris-light";
    }
    RETIRED.iter().find(|(old, _)| *old == id).map_or(id, |(_, new)| new)
}

pub(crate) fn is_reference(value: &str) -> bool {
    let value = value.trim();
    value.starts_with(PREFIX) || value.starts_with(custom_css::PREFIX)
}

impl Reference {
    pub(crate) fn parse(value: &str) -> Result<Self, ReferenceError> {
        let value = value.trim();
        if value.starts_with(custom_css::PREFIX) {
            let slug = &value[custom_css::PREFIX.len()..];
            if slug.is_empty() || custom_css::slugify(slug) != slug {
                return Err(ReferenceError(format!(
                    "`{value}` is not a theme file id; ids look like custom:my-theme"
                )));
            }
            return Ok(Self::File(value.to_owned()));
        }
        let rest = value.strip_prefix(PREFIX).ok_or_else(|| {
            ReferenceError(format!("`{value}` does not start with {PREFIX} or custom:"))
        })?;
        let mut parts = rest.split(';');
        let id = current_id(parts.next().unwrap_or_default());
        let theme = catalog().theme(id).ok_or_else(|| {
            ReferenceError(format!(
                "Ceteris theme `{id}` is not in this build; pick a theme again in Settings, \
                 Appearance"
            ))
        })?;
        if theme.live.is_none() {
            if let Some(extra) = parts.next() {
                return Err(ReferenceError(format!(
                    "`{value}`: {id} takes no parameters (found `{extra}`)"
                )));
            }
            return Ok(Self::Builtin(theme.id.as_str()));
        }
        let mut params = LiveParams::default();
        for part in parts {
            let (key, raw) = part
                .split_once('=')
                .ok_or_else(|| ReferenceError(format!("`{value}`: `{part}` is not key=value")))?;
            match key {
                "seed" => {
                    params.seed = legado_live::parse_seed(raw).ok_or_else(|| {
                        ReferenceError(format!("`{value}`: seed `{raw}` is not rrggbb hex"))
                    })?
                },
                "style" => {
                    params.style =
                        legado_live::STYLES.iter().copied().find(|s| *s == raw).ok_or_else(
                            || ReferenceError(format!("`{value}`: unknown style `{raw}`")),
                        )?
                },
                "contrast" => {
                    params.contrast = legado_live::CONTRASTS
                        .iter()
                        .map(|(name, _)| *name)
                        .find(|name| *name == raw)
                        .ok_or_else(|| {
                            ReferenceError(format!("`{value}`: unknown contrast `{raw}`"))
                        })?
                },
                other => {
                    return Err(ReferenceError(format!("`{value}`: unknown parameter `{other}`")));
                },
            }
        }
        Ok(Self::Live { id: theme.id.as_str(), params })
    }

    pub(crate) fn format(&self) -> String {
        match self {
            Self::Builtin(id) => format!("{PREFIX}{id}"),
            Self::Live { id, params } => format!(
                "{PREFIX}{id};seed={};style={};contrast={}",
                &rgb_hex(params.seed)[1..],
                params.style,
                params.contrast
            ),
            Self::File(id) => id.clone(),
        }
    }
}

/// Resolve a reference to the theme it names. Reads the theme file for `custom:` and the
/// Windows accent for the accent live themes; call it off the render path.
pub(crate) fn resolve(value: &str) -> Result<ThemeDefinition, String> {
    match Reference::parse(value).map_err(|error| error.0)? {
        Reference::Builtin(id) => builtin_definition(catalog().theme(id).expect("parsed id")),
        Reference::Live { id, params } => live_definition(id, &params),
        Reference::File(id) => {
            let theme = custom_css::load(&custom_css::themes_dir(), &id)?;
            theme.look.definition(&theme.name)
        },
    }
}

pub(crate) fn builtin_definition(theme: &CatalogTheme) -> Result<ThemeDefinition, String> {
    look::catalog_look(theme)?.definition(&theme.name)
}

/// The seed a live theme uses right now: the parameter, or the Windows accent colour. When
/// the accent cannot be read the Legado default seed is used, as in the Electron build.
pub(crate) fn live_seed(id: &str, params: &LiveParams) -> [u8; 3] {
    match catalog().theme(id).and_then(|theme| theme.live) {
        Some(LiveSource::Accent) => match crate::platform::accent_color::system_accent() {
            Ok(Some(accent)) => accent,
            Ok(None) => LiveParams::default().seed,
            Err(error) => {
                log::warn!(
                    "ceteris_themes: Windows accent colour unreadable ({error}); \
                     {id} uses the default seed"
                );
                LiveParams::default().seed
            },
        },
        _ => params.seed,
    }
}

pub(crate) fn live_definition(id: &str, params: &LiveParams) -> Result<ThemeDefinition, String> {
    let theme = catalog().theme(id).ok_or_else(|| format!("unknown live theme {id}"))?;
    live_look(id, params)?.definition(&theme.name)
}

pub(crate) fn live_look(id: &str, params: &LiveParams) -> Result<Look, String> {
    let theme = catalog().theme(id).ok_or_else(|| format!("unknown live theme {id}"))?;
    legado_live::look(live_seed(id, params), params.style, params.contrast, theme.dark)
}

/// Values of the reference template: Ceteris Dark, named like Electron's template.
fn reference_template() -> template::TemplateValues {
    let theme = catalog().theme(&catalog().default_theme).expect("catalog has its default");
    let look = look::catalog_look(theme).expect("default theme maps");
    template::TemplateValues::from_look("My Theme", &look)
}

/// Create the themes folder and its `_template.css` when missing.
pub(crate) fn ensure_theme_folder(dir: &Path) -> Result<(), String> {
    template::ensure_folder(dir, &reference_template())
}

/// Write a new theme file from `values` into the themes folder; returns its path.
pub(crate) fn create_theme_file(values: &template::TemplateValues) -> Result<PathBuf, String> {
    let dir = custom_css::themes_dir();
    ensure_theme_folder(&dir)?;
    template::create(&dir, values)
}

/// One selectable Ceteris theme in picker order.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) reference: Reference,
    pub(crate) group: Group,
    /// Variant label inside the group.
    pub(crate) label: String,
    /// Full name (group included), for the preview and the settings row.
    pub(crate) name: String,
    pub(crate) name_zh: Option<String>,
    pub(crate) definition: ThemeDefinition,
    /// The Electron colours behind `definition`, for "New theme from current".
    pub(crate) look: Look,
    /// The theme file of a user theme.
    pub(crate) file: Option<PathBuf>,
    /// Parse warnings of a user file.
    pub(crate) warnings: Vec<String>,
}

impl Entry {
    /// Caption with the Chinese name after the English one, as the Electron menu notes it.
    pub(crate) fn caption(&self) -> String {
        match &self.name_zh {
            Some(zh) => format!("{} {zh}", self.label),
            None => self.label.clone(),
        }
    }

    pub(crate) fn full_caption(&self) -> String {
        match &self.name_zh {
            Some(zh) => format!("{} {zh}", self.name),
            None => self.name.clone(),
        }
    }

    pub(crate) fn live(&self) -> Option<LiveSource> {
        match &self.reference {
            Reference::Live { id, .. } => catalog().theme(id).and_then(|theme| theme.live),
            _ => None,
        }
    }
}

/// All built-in and live entries, live ones built with `params`. Pure; no I/O except the
/// Windows accent read for the accent themes.
pub(crate) fn builtin_entries(params: &LiveParams) -> Vec<Entry> {
    catalog()
        .themes
        .iter()
        .map(|theme| {
            let (reference, look) = match theme.live {
                Some(_) => (
                    Reference::Live { id: theme.id.as_str(), params: params.clone() },
                    live_look(&theme.id, params),
                ),
                None => (Reference::Builtin(theme.id.as_str()), look::catalog_look(theme)),
            };
            let look = look.unwrap_or_else(|error| {
                panic!("generated Ceteris theme {} does not map: {error}", theme.id)
            });
            Entry {
                reference,
                group: Group::from_catalog(&theme.group),
                label: theme.label.clone(),
                name: theme.name.clone(),
                name_zh: theme.name_zh.clone(),
                definition: look.definition(&theme.name).unwrap_or_else(|error| {
                    panic!("generated Ceteris theme {} does not map: {error}", theme.id)
                }),
                look,
                file: None,
                warnings: Vec::new(),
            }
        })
        .collect()
}

/// User theme files as entries, plus folder errors. Reads the disk.
pub(crate) fn file_entries() -> (Vec<Entry>, Vec<String>) {
    let dir = custom_css::themes_dir();
    let (themes, mut errors) = custom_css::list(&dir);
    let entries = themes
        .into_iter()
        .filter_map(|theme| match theme.look.definition(&theme.name) {
            Ok(definition) => Some(Entry {
                reference: Reference::File(theme.id),
                group: Group::Custom,
                label: theme.name.clone(),
                name: theme.name,
                name_zh: None,
                definition,
                file: Some(dir.join(&theme.file)),
                look: theme.look,
                warnings: theme
                    .warnings
                    .into_iter()
                    .map(|w| format!("{}: {w}", theme.file))
                    .collect(),
            }),
            Err(error) => {
                errors.push(format!("{}: {error}", theme.file));
                None
            },
        })
        .collect();
    (entries, errors)
}

/// Settings reference for an Electron `appearance.theme` value, for importers. Live themes
/// take the Electron legadoSeedColor / legadoPaletteStyle / legadoContrast values.
pub(crate) fn reference_for_electron_theme(
    theme: &str,
    seed: Option<&str>,
    style: Option<&str>,
    contrast: Option<&str>,
) -> Result<String, ReferenceError> {
    if theme.starts_with(custom_css::PREFIX) {
        return Reference::parse(theme).map(|reference| reference.format());
    }
    let mut value = format!("{PREFIX}{theme}");
    if catalog().theme(theme).is_some_and(|t| t.live.is_some()) {
        let defaults = LiveParams::default();
        let seed = seed.map(str::to_owned).unwrap_or_else(|| rgb_hex(defaults.seed));
        value.push_str(&format!(
            ";seed={};style={};contrast={}",
            seed.trim_start_matches('#'),
            style.unwrap_or(defaults.style),
            contrast.unwrap_or(defaults.contrast)
        ));
    }
    Reference::parse(&value).map(|reference| reference.format())
}
