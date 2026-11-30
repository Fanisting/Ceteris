//! The embedded Ceteris theme catalog (`catalog.json`).
//!
//! Purpose: deserialize the data written by `gpui/tools/ceteris-themes/generate.mjs` once per
//! process and hand out `'static` references. The file is generated from the Electron build;
//! a parse failure is a build defect, so it panics with the command that regenerates it.
//!
//! Do not compute colours here; `look.rs` maps catalog values onto Pebrel's theme model.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use serde::Deserialize;

const CATALOG_JSON: &str = include_str!("catalog.json");

#[derive(Debug, Deserialize)]
pub(crate) struct Catalog {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) default_theme: String,
    pub(crate) legado: LegadoInfo,
    /// Every `:root` declaration of the Electron stylesheets, the fallback of user files.
    pub(crate) custom_base: HashMap<String, String>,
    pub(crate) groups: Vec<GroupInfo>,
    pub(crate) themes: Vec<CatalogTheme>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LegadoInfo {
    pub(crate) default_seed: String,
    pub(crate) styles: Vec<String>,
    pub(crate) contrast_levels: BTreeMap<String, f64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GroupInfo {
    pub(crate) id: String,
    pub(crate) name: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LiveSource {
    /// Seed colour chosen in the theme picker.
    Seed,
    /// The Windows accent colour.
    Accent,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CatalogTheme {
    pub(crate) id: String,
    pub(crate) group: String,
    /// Variant label inside its group, as the Electron menu chip shows it.
    pub(crate) label: String,
    /// Full English name, group label included.
    pub(crate) name: String,
    pub(crate) name_zh: Option<String>,
    pub(crate) note: Option<String>,
    pub(crate) dark: bool,
    pub(crate) live: Option<LiveSource>,
    pub(crate) seed: Option<String>,
    pub(crate) ui: Option<BTreeMap<String, String>>,
    pub(crate) terminal: Option<TerminalSpec>,
    /// Material 3 colour roles of Legado and Pili themes, kept for parity tests.
    pub(crate) md3: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct TerminalSpec {
    pub(crate) background: String,
    pub(crate) foreground: String,
    pub(crate) cursor: String,
    pub(crate) cursor_text: String,
    pub(crate) selection: String,
    pub(crate) ansi: Vec<String>,
    pub(crate) light_ramp: bool,
}

pub(crate) fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let catalog: Catalog = serde_json::from_str(CATALOG_JSON).unwrap_or_else(|error| {
            panic!(
                "ceteris_themes/catalog.json does not parse ({error}); regenerate it with \
                 `node gpui/tools/ceteris-themes/generate.mjs`"
            )
        });
        assert!(
            catalog.format == "ceteris-themes" && catalog.version == 1,
            "ceteris_themes/catalog.json is {} v{}, expected ceteris-themes v1; regenerate it",
            catalog.format,
            catalog.version
        );
        catalog
    })
}

impl Catalog {
    pub(crate) fn theme(&self, id: &str) -> Option<&CatalogTheme> {
        self.themes.iter().find(|theme| theme.id == id)
    }
}
