//! Live reload of user theme files (`<data dir>/themes/*.css`, Electron ADR-026).
//!
//! Purpose: create the folder and `_template.css` once, watch the folder, and when a file
//! changes re-apply settings in every window while a `custom:` theme is selected, so saving
//! the file in an editor recolours all windows, as in the Electron build. Views that list the
//! files (the theme picker) observe [`ThemeFilesChanged`].
//!
//! Why a dirty flag and a short poll: notify calls back on its own thread, and the app crate
//! has no async channel; the flag also coalesces the burst of events one save produces.
//!
//! Do not parse theme files here; `crate::ceteris_themes` owns that.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::{App, Global, Task};
use notify::{RecursiveMode, Watcher as _};

use super::NebulaWorkspace;

/// Bumped after the theme files changed on disk.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ThemeFilesChanged(pub(crate) u64);
impl Global for ThemeFilesChanged {}

struct ThemeFolderWatch {
    _watcher: notify::RecommendedWatcher,
    _poll: Task<()>,
}
impl Global for ThemeFolderWatch {}

/// Pause between checks of the dirty flag; also the debounce of one save's events.
const POLL: Duration = Duration::from_millis(300);

pub(super) fn init(cx: &mut App) {
    cx.set_global(ThemeFilesChanged::default());
    let dir = crate::ceteris_themes::custom_css::themes_dir();
    if let Err(error) = crate::ceteris_themes::ensure_theme_folder(&dir) {
        log::warn!("ceteris themes: {error}; theme files can still be added by hand");
    }
    // Unit tests build many apps; a watcher and a polling task per test add nothing there.
    if cfg!(test) {
        return;
    }
    let dirty = Arc::new(AtomicBool::new(false));
    let flag = dirty.clone();
    let mut watcher =
        match notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let css = event.as_ref().map_or(true, |event| {
                event
                    .paths
                    .iter()
                    .any(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("css")))
            });
            if css {
                flag.store(true, Ordering::Release);
            }
        }) {
            Ok(watcher) => watcher,
            Err(error) => {
                log::warn!(
                    "ceteris themes: cannot watch {} ({error}); theme file edits apply after the \
                 next settings change or restart",
                    dir.display()
                );
                return;
            },
        };
    if let Err(error) = watcher.watch(&dir, RecursiveMode::NonRecursive) {
        log::warn!(
            "ceteris themes: cannot watch {} ({error}); theme file edits apply after the next \
             settings change or restart",
            dir.display()
        );
        return;
    }
    // Runs until the app drops the ThemeFolderWatch global, which owns this task.
    let poll = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            if !dirty.swap(false, Ordering::AcqRel) {
                continue;
            }
            cx.update(|cx| {
                let generation = cx.global::<ThemeFilesChanged>().0.wrapping_add(1);
                cx.set_global(ThemeFilesChanged(generation));
                let selected = pebrel_settings::RuntimeSettings::load().custom_theme;
                if selected.is_some_and(|value| {
                    value.starts_with(crate::ceteris_themes::custom_css::PREFIX)
                }) {
                    for (_, workspace) in NebulaWorkspace::ceteris_all(cx) {
                        workspace.update(cx, |workspace, cx| workspace.apply_runtime_settings(cx));
                    }
                }
            });
        }
    });
    cx.set_global(ThemeFolderWatch { _watcher: watcher, _poll: poll });
}
