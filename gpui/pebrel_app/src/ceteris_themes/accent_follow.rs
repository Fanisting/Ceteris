//! Whether the selected theme follows the Windows accent colour (legado-live):
//! the "Windows Accent" live themes take their seed from the accent, so a
//! change in Windows must recolour the app. The watcher lives in
//! `gpui_shell/workspace/ceteris_accent_watch.rs`.

use super::{LiveSource, Reference, catalog};

/// True when `custom_theme` names a live theme seeded by the Windows accent.
pub(crate) fn follows_accent(custom_theme: Option<&str>) -> bool {
    let Some(value) = custom_theme.filter(|value| !value.trim().is_empty()) else { return false };
    match Reference::parse(value) {
        Ok(Reference::Live { id, .. }) => {
            catalog().theme(id).is_some_and(|theme| theme.live == Some(LiveSource::Accent))
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accent_seeded_live_themes_follow_the_accent() {
        let accent = catalog()
            .themes
            .iter()
            .find(|theme| theme.live == Some(LiveSource::Accent))
            .expect("the catalog has a Windows Accent theme");
        let seed = catalog()
            .themes
            .iter()
            .find(|theme| theme.live == Some(LiveSource::Seed))
            .expect("the catalog has a seed theme");
        assert!(follows_accent(Some(&format!("ceteris:{}", accent.id))));
        assert!(!follows_accent(Some(&format!("ceteris:{}", seed.id))));
        assert!(!follows_accent(Some("ceteris:pearl-lapis")));
        assert!(!follows_accent(Some("custom:mine")));
        assert!(!follows_accent(None));
    }
}
