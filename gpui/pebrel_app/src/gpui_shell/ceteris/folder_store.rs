//! App wide GPUI global holding the folder list, the launch templates and
//! their click counts, shared by every window's sidebar.
//!
//! Key design:
//! - Loaded lazily on first use from the data dir (`CETERIS_CONFIG_DIR`
//!   override), so no startup hook is needed.
//! - Every change goes through [`mutate`]: apply, save, refresh all windows.
//!   A failed save shows an error toast with the file path and keeps the
//!   in-memory change, so the user does not lose work while the disk is full.
//! - The installed-agents scan and the unreachable-folder scan touch the file
//!   system, so they run on the background executor and land here later.
//!
//! Do not render here; `folder_sidebar.rs` and `new_tab_page.rs` draw.

use std::collections::HashSet;
use std::path::PathBuf;

use gpui::{App, Global, Window};

use crate::gpui_shell::toast::{ToastKind, toast};

use crate::ceteris::folders::{FolderError, FolderId, Folders, LoadSource};
use crate::ceteris::template_usage::TemplateUsage;
use crate::ceteris::templates::Templates;

pub(crate) struct FolderStore {
    pub folders: Folders,
    pub templates: Templates,
    pub usage: TemplateUsage,
    /// Template ids whose command was found; `None` until the scan finishes.
    pub installed: Option<HashSet<String>>,
    /// Local folders that did not exist at the last scan (greyed, never removed).
    pub unreachable: HashSet<FolderId>,
    /// Cached sidebar settings, so render never reads the settings file.
    pub settings: pebrel_settings::ceteris::sidebar::SidebarSettings,
    dir: PathBuf,
    scanning: bool,
}

impl Global for FolderStore {}

fn data_dir() -> PathBuf {
    crate::platform::dirs::data_dir().to_path_buf()
}

/// The store, loading it on first use.
pub(crate) fn get(cx: &mut App) -> &FolderStore {
    ensure(cx);
    cx.global::<FolderStore>()
}

pub(crate) fn ensure(cx: &mut App) {
    if cx.has_global::<FolderStore>() {
        return;
    }
    let dir = data_dir();
    let (folders, source) = Folders::load(&dir);
    match &source {
        LoadSource::Main | LoadSource::Empty => {
            log::info!(
                "ceteris folders loaded count={} source={source:?}",
                folders.bookmarks().len()
            );
        },
        LoadSource::Backup { main_error } => {
            log::warn!("ceteris folders: {main_error}; loaded bookmarks.json.bak instead");
        },
        LoadSource::Reset { error, kept_as } => {
            log::error!(
                "ceteris folders: {error}; backup unreadable too; started with an empty list, \
                 unreadable file kept at {kept_as:?}"
            );
        },
    }
    let templates = Templates::load(&dir).unwrap_or_else(|error| {
        log::error!("ceteris templates: {error}; using the built-in templates");
        Templates::default()
    });
    let usage = TemplateUsage::load(&dir);
    cx.set_global(FolderStore {
        folders,
        templates,
        usage,
        installed: None,
        unreachable: HashSet::new(),
        settings: pebrel_settings::RuntimeSettings::load().ceteris.sidebar,
        dir,
        scanning: false,
    });
    rescan(cx);
}

/// Re-runs the installed agents and unreachable folders scans in the
/// background (the new tab page's refresh button calls this too).
pub(crate) fn rescan(cx: &mut App) {
    let store = cx.global_mut::<FolderStore>();
    if store.scanning {
        return;
    }
    store.scanning = true;
    let templates = store.templates.templates.clone();
    let locals: Vec<FolderId> = store
        .folders
        .bookmarks()
        .iter()
        .filter(|b| !b.is_remote())
        .map(|b| b.folder_id())
        .collect();
    let task = cx.background_executor().spawn(async move {
        let installed: HashSet<String> =
            crate::ceteris::templates::installed_ids(&templates).into_iter().collect();
        let unreachable: HashSet<FolderId> =
            locals.into_iter().filter(|id| !std::path::Path::new(id).is_dir()).collect();
        (installed, unreachable)
    });
    cx.spawn(async move |cx| {
        let (installed, unreachable) = task.await;
        cx.update(|cx| {
            let store = cx.global_mut::<FolderStore>();
            store.installed = Some(installed);
            store.unreachable = unreachable;
            store.scanning = false;
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Applies `change` to the folder list, saves it and redraws every window.
/// An invalid change shows its error as a toast and changes nothing.
pub(crate) fn mutate(
    window: &mut Window,
    cx: &mut App,
    change: impl FnOnce(&mut Folders) -> Result<(), FolderError>,
) -> bool {
    ensure(cx);
    let store = cx.global_mut::<FolderStore>();
    let mut next = store.folders.clone();
    if let Err(error) = change(&mut next) {
        log::warn!("ceteris folders: change refused: {error}");
        toast(window, cx, ToastKind::Warning, error.to_string());
        return false;
    }
    if next == store.folders {
        return true;
    }
    store.folders = next;
    let saved = store.folders.save(&store.dir);
    if let Err(error) = saved {
        log::error!("ceteris folders: {error}");
        toast(window, cx, ToastKind::Warning, error);
    }
    cx.refresh_windows();
    true
}

/// Applies `change` to the launch templates, saves `templates.json` and
/// redraws every window. A refused change returns its error and changes
/// nothing; a failed save shows a toast and keeps the change in memory.
///
/// # Errors
/// The error `change` returned.
pub(crate) fn mutate_templates<T>(
    window: &mut Window,
    cx: &mut App,
    change: impl FnOnce(&mut Templates) -> Result<T, crate::ceteris::template_edits::EditError>,
) -> Result<T, crate::ceteris::template_edits::EditError> {
    ensure(cx);
    let store = cx.global_mut::<FolderStore>();
    let mut next = store.templates.clone();
    let value = change(&mut next)?;
    store.templates = next;
    if let Err(error) = store.templates.save(&store.dir) {
        log::error!("ceteris templates: {error}");
        toast(window, cx, ToastKind::Warning, error);
    }
    // A changed command may be installed or not: scan again.
    rescan(cx);
    cx.refresh_windows();
    Ok(value)
}

/// Counts one click on a new tab page button.
pub(crate) fn record_usage(cx: &mut App, key: &str) {
    ensure(cx);
    let store = cx.global_mut::<FolderStore>();
    store.usage.record(key, crate::ceteris::folders::now_ms());
    if let Err(error) = store.usage.save(&store.dir) {
        log::warn!("ceteris template usage: {error}");
    }
}

/// Saves one sidebar setting and updates the cache every window reads.
/// Puts `main` at the front of quick launch (ADR-042: the tour and the
/// remote guide start from the first agent there) and saves the list.
///
/// # Errors
/// The settings file cannot be written; the list in memory is unchanged.
pub(crate) fn main_agent_first(cx: &mut App, main: &str) -> Result<(), String> {
    use pebrel_settings::ceteris::sidebar::{QUICK_LAUNCH_KEY, QUICK_LAUNCH_MAX, SidebarSettings};
    ensure(cx);
    let current = cx.global::<FolderStore>().settings.quick_launch.clone();
    let next = crate::ceteris::main_agent::quick_launch_with_main(&current, main, QUICK_LAUNCH_MAX);
    if next == current {
        return Ok(());
    }
    pebrel_settings::persist_keys(&[(
        QUICK_LAUNCH_KEY,
        SidebarSettings::quick_launch_value(&next),
    )])
    .map_err(|error| {
        format!("cannot save quick launch with {main} first: {error}; check the data folder")
    })?;
    cx.global_mut::<FolderStore>().settings.quick_launch = next;
    cx.refresh_windows();
    Ok(())
}

/// How often the new tab page button of `key` was clicked.
pub(crate) fn usage_count(cx: &mut App, key: &str) -> u32 {
    get(cx).usage.entries.iter().find(|entry| entry.key == key).map_or(0, |entry| entry.count)
}

pub(crate) fn set_setting(
    window: &mut Window,
    cx: &mut App,
    key: &'static str,
    value: String,
    apply: impl FnOnce(&mut pebrel_settings::ceteris::sidebar::SidebarSettings),
) {
    ensure(cx);
    if let Err(error) = pebrel_settings::persist_keys(&[(key, value)]) {
        let message = format!(
            "cannot save the sidebar setting {key}: {error}; check that the data folder is writable"
        );
        log::error!("ceteris sidebar: {message}");
        toast(window, cx, ToastKind::Warning, message);
        return;
    }
    apply(&mut cx.global_mut::<FolderStore>().settings);
    cx.refresh_windows();
}
