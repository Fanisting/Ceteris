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

/// At most this many icons in the ghost tab, so it never crowds real tabs.
pub const QUICK_LAUNCH_MAX: usize = 8;
pub const DEFAULT_QUICK_LAUNCH: [&str; 2] = ["claude-code", "codex"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FolderLayout {
    #[default]
    List,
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
}

impl Default for SidebarSettings {
    fn default() -> Self {
        Self {
            quick_launch: DEFAULT_QUICK_LAUNCH.iter().map(|id| (*id).to_owned()).collect(),
            quick_launch_tip_seen: false,
            folder_layout: FolderLayout::List,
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
                Some("blocks") => FolderLayout::Blocks,
                _ => FolderLayout::List,
            },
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

pub(crate) const RESET_KEYS: [&str; 3] =
    [QUICK_LAUNCH_KEY, QUICK_LAUNCH_TIP_SEEN_KEY, FOLDER_LAYOUT_KEY];

pub(crate) fn ui_value_kind(key: &str) -> Option<UiValueKind> {
    match key {
        QUICK_LAUNCH_KEY | FOLDER_LAYOUT_KEY => Some(UiValueKind::String),
        QUICK_LAUNCH_TIP_SEEN_KEY => Some(UiValueKind::Boolean),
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
        let none =
            SidebarSettings::from_raw(&RawSettings::from_text("ceteris_quick_launch=none\n"));
        assert!(none.quick_launch.is_empty());
        assert_eq!(SidebarSettings::quick_launch_value(&[]), "none");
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
