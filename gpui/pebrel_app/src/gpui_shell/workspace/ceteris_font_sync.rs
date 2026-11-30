//! Keeps terminal fonts in step across windows (`fonts-zoom`): Ctrl+wheel
//! zoom, a font change on the settings page or a new line height in one window
//! reaches the open terminals of every window at once.
//!
//! Why: Pebrel applies these to the window that made the change only
//! (`apply_runtime_settings` of that workspace); the global `Settings` already
//! holds the new values, so the other windows just need their panes refreshed.
//! The observer compares the font fields with the last ones it saw, so its own
//! refresh and unrelated settings changes cost nothing.
//!
//! Hook: `workspace::init` calls [`install`] once.
//!
//! Do not persist settings here and do not reload them from disk.

use gpui::{App, Global};

use super::NebulaWorkspace;
use crate::gpui_shell::config::Settings;

/// The settings fields a terminal font depends on.
#[derive(Clone, PartialEq)]
struct FontKey {
    family: String,
    size_bits: u32,
    line_height_bits: Option<u32>,
}

impl FontKey {
    fn of(settings: &Settings) -> Self {
        Self {
            family: settings.font_family.clone(),
            size_bits: settings.font_size_px.to_bits(),
            line_height_bits: settings.theme_line_height.map(f32::to_bits),
        }
    }
}

struct LastFont(Option<FontKey>);
impl Global for LastFont {}

/// Starts watching the global settings. Later calls in the same app (tests
/// initialise the workspace more than once) keep the first observer.
pub(crate) fn install(cx: &mut App) {
    if cx.has_global::<LastFont>() {
        return;
    }
    let first = cx.try_global::<Settings>().map(FontKey::of);
    cx.set_global(LastFont(first));
    cx.observe_global::<Settings>(|cx| {
        let key = FontKey::of(cx.global::<Settings>());
        let previous = cx.global::<LastFont>().0.clone();
        if previous.as_ref() == Some(&key) {
            return;
        }
        cx.set_global(LastFont(Some(key)));
        if previous.is_none() {
            return;
        }
        for (_, workspace) in NebulaWorkspace::ceteris_all(cx) {
            workspace.update(cx, |workspace, cx| {
                for (_, view) in workspace.ceteris_terminal_views() {
                    view.update(cx, |view, cx| view.apply_settings(cx));
                }
                cx.notify();
            });
        }
    })
    .detach();
}
