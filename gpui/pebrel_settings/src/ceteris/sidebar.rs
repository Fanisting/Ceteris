//! Settings of the Ceteris folder sidebar: quick launch agents (the ghost tab),
//! its first run tip, and list or blocks layout of the folder list.
//!
//! Keys are new (`ceteris_*`), so nothing migrates. The Electron build kept
//! the layout in renderer localStorage and quick launch in
//! `settings.behavior.quickLaunch`; an importer maps those to these keys.
//!
//! Do not put folder data here: the folder list lives in `bookmarks.json`.

use crate::{RawSettings, UiValueKind};

pub const QUICK_LAUNCH_KEY: &str = "ceteris_quick_launch";
pub const QUICK_LAUNCH_TIP_SEEN_KEY: &str = "ceteris_quick_launch_tip_seen";
pub const FOLDER_LAYOUT_KEY: &str = "ceteris_folder_layout";
/// Height in logical px of the card above the sidebar's bottom buttons, as
/// last dragged (Electron `ceteris.sidebar.fileTreeHeight`). Unset means the
/// default height.
pub const CARD_HEIGHT_KEY: &str = "ceteris_sidebar_card_height";
/// The card never gets shorter than this (Electron `MIN_HEIGHT`).
pub const CARD_MIN_HEIGHT: f32 = 120.0;

/// At most this many icons in the ghost tab, so it never crowds real tabs.
pub const QUICK_LAUNCH_MAX: usize = 8;
pub const DEFAULT_QUICK_LAUNCH: [&str; 2] = ["claude-code", "codex"];

/// Pebbles are the default (user decision 2026-12-06): folders as pebbles,
/// a click opens one folder's model line and tabs. Rows stay one click away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FolderLayout {
    List,
    #[default]
    Blocks,
}

impl FolderLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Blocks => "blocks",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SidebarSettings {
    /// Template ids, in ghost tab order. An empty value keeps the ghost tab
    /// empty; an unset key means the defaults.
    pub quick_launch: Vec<String>,
    pub quick_launch_tip_seen: bool,
    pub folder_layout: FolderLayout,
    /// The last dragged card height; `None` means the default.
    pub card_height: Option<f32>,
}

impl Default for SidebarSettings {
    fn default() -> Self {
        Self {
            quick_launch: DEFAULT_QUICK_LAUNCH.iter().map(|id| (*id).to_owned()).collect(),
            quick_launch_tip_seen: false,
            folder_layout: FolderLayout::default(),
            card_height: None,
        }
    }
}

impl SidebarSettings {
    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        let defaults = Self::default();
        // `value()` hides empty strings; `none` is the explicit "no icons".
        let quick_launch = match raw.value(QUICK_LAUNCH_KEY) {
            None => defaults.quick_launch,
            Some(text) if text.trim().eq_ignore_ascii_case("none") => Vec::new(),
            Some(text) => parse_list(text),
        };
        Self {
            quick_launch,
            quick_launch_tip_seen: raw.bool_on(QUICK_LAUNCH_TIP_SEEN_KEY).unwrap_or(false),
            folder_layout: match raw
                .value(FOLDER_LAYOUT_KEY)
                .map(str::to_ascii_lowercase)
                .as_deref()
            {
                Some("list") => FolderLayout::List,
                _ => FolderLayout::Blocks,
            },
            card_height: raw
                .f32(CARD_HEIGHT_KEY)
                .filter(|height| height.is_finite() && *height >= CARD_MIN_HEIGHT),
        }
    }

    /// The stored value for a quick launch list.
    pub fn quick_launch_value(items: &[String]) -> String {
        if items.is_empty() { "none".into() } else { items.join(",") }
    }
}

fn parse_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in text.split(',').map(str::trim).filter(|id| !id.is_empty()) {
        if !out.iter().any(|known| known == id) && out.len() < QUICK_LAUNCH_MAX {
            out.push(id.to_owned());
        }
    }
    out
}

pub(crate) const RESET_KEYS: [&str; 4] =
    [QUICK_LAUNCH_KEY, QUICK_LAUNCH_TIP_SEEN_KEY, FOLDER_LAYOUT_KEY, CARD_HEIGHT_KEY];

pub(crate) fn ui_value_kind(key: &str) -> Option<UiValueKind> {
    match key {
        QUICK_LAUNCH_KEY | FOLDER_LAYOUT_KEY => Some(UiValueKind::String),
        QUICK_LAUNCH_TIP_SEEN_KEY => Some(UiValueKind::Boolean),
        CARD_HEIGHT_KEY => Some(UiValueKind::Number),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_parsing() {
        let parsed = SidebarSettings::from_raw(&RawSettings::from_text(""));
        assert_eq!(parsed, SidebarSettings::default());
        let parsed = SidebarSettings::from_raw(&RawSettings::from_text(
            "ceteris_quick_launch= codex, ,codex,shell\nceteris_folder_layout=Blocks\n\
             ceteris_quick_launch_tip_seen=true\n",
        ));
        assert_eq!(parsed.quick_launch, ["codex", "shell"]);
        assert_eq!(parsed.folder_layout, FolderLayout::Blocks);
        assert!(parsed.quick_launch_tip_seen);
        assert_eq!(SidebarSettings::default().folder_layout, FolderLayout::Blocks);
        let list = SidebarSettings::from_raw(&RawSettings::from_text("ceteris_folder_layout=list
"));
        assert_eq!(list.folder_layout, FolderLayout::List);
        let none =
            SidebarSettings::from_raw(&RawSettings::from_text("ceteris_quick_launch=none\n"));
        assert!(none.quick_launch.is_empty());
        assert_eq!(SidebarSettings::quick_launch_value(&[]), "none");
    }

    #[test]
    fn card_height_ignores_values_below_the_minimum() {
        let read = |text: &str| SidebarSettings::from_raw(&RawSettings::from_text(text));
        assert_eq!(read("ceteris_sidebar_card_height=320
").card_height, Some(320.0));
        assert_eq!(read("ceteris_sidebar_card_height=40
").card_height, None);
        assert_eq!(read("ceteris_sidebar_card_height=tall
").card_height, None);
    }

    #[test]
    fn quick_launch_is_capped() {
        let many = (0..20).map(|i| format!("t{i}")).collect::<Vec<_>>().join(",");
        let parsed = SidebarSettings::from_raw(&RawSettings::from_text(&format!(
            "ceteris_quick_launch={many}\n"
        )));
        assert_eq!(parsed.quick_launch.len(), QUICK_LAUNCH_MAX);
    }
}
