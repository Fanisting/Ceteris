//! "Export data bundle" and "Import data bundle" rows: move a setup to
//! another PC. The format and copy rules are in `crate::ceteris::data_bundle`.
//!
//! Export asks which agents' chats to include, showing their sizes first.
//! Import reuses the settings archive confirm dialog, then copies the bundled
//! chats (add or update only). Once the import is confirmed and written, the
//! bundled tabs whose folders exist here reopen in the active window with
//! their template ([`reopen_bundled_tabs`]); agents start fresh, their chats
//! are on disk to resume from.

use std::path::PathBuf;

use gpui::{AnyElement, App, Context, PathPromptOptions, Window};

use crate::ceteris::data_bundle::{self, Agent, BundleTab};
use crate::gpui_shell::settings_pane::SettingsPane;
use crate::gpui_shell::toast::{ToastKind, toast};
use crate::i18n::Message;

pub(super) fn rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    vec![
        pane.ceteris_button_row(
            "ceteris-bundle-export",
            language.text(Message::CeterisBundleExportLabel),
            language.text(Message::CeterisBundleExportDescription),
            language.text(Message::CeterisArchiveExportButton),
            start_export,
            cx,
        ),
        pane.ceteris_button_row(
            "ceteris-bundle-import",
            language.text(Message::CeterisBundleImportLabel),
            language.text(Message::CeterisBundleImportDescription),
            language.text(Message::CeterisImportButton),
            start_import,
            cx,
        ),
    ]
}

/// Agent config folders, following the same overrides the hook installer uses.
fn agent_roots() -> Vec<(Agent, PathBuf)> {
    let home = crate::platform::dirs::home_dir();
    let dir = |variable: &str, fallback: &str| {
        std::env::var_os(variable)
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(fallback)))
    };
    [
        (Agent::Claude, dir("CLAUDE_CONFIG_DIR", ".claude")),
        (Agent::Codex, dir("CODEX_HOME", ".codex")),
    ]
    .into_iter()
    .filter_map(|(agent, root)| root.map(|root| (agent, root)))
    .collect()
}

fn home_text() -> String {
    crate::platform::dirs::home_dir().map(|home| home.display().to_string()).unwrap_or_default()
}

/// Open terminal tabs, as the Electron bundle lists them.
fn open_tabs(cx: &mut App) -> Vec<BundleTab> {
    let snapshot = crate::gpui_shell::workspace::windowing::publish_runtime_snapshot(cx);
    snapshot
        .windows
        .iter()
        .flat_map(|window| &window.tabs)
        .filter_map(|tab| {
            let pane = tab.panes.iter().find(|pane| pane.active).or(tab.panes.first())?;
            if pane.cwd.is_empty() || pane.ssh_destination.is_some() {
                return None;
            }
            let agent = pane
                .agent
                .as_ref()
                .map(|agent| agent.kind.to_ascii_lowercase())
                .filter(|kind| kind == "claude" || kind == "codex");
            Some(BundleTab {
                path_id: pane.cwd.clone(),
                template_id: if agent.as_deref() == Some("codex") { "codex" } else { "shell" }
                    .to_owned(),
                display_name: tab.label.clone(),
                current_cwd: Some(pane.cwd.clone()),
                agent,
            })
        })
        .collect()
}

fn start_export(_pane: &mut SettingsPane, window: &mut Window, cx: &mut Context<SettingsPane>) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let roots = agent_roots();
    let sizes: Vec<String> = roots
        .iter()
        .map(|(agent, root)| {
            let stats = data_bundle::measure(*agent, root);
            format!("{}: {} files, {:.1} MB", agent.id(), stats.files, stats.bytes as f64 / 1e6)
        })
        .collect();
    let answer = window.prompt(
        gpui::PromptLevel::Info,
        language.text(Message::CeterisBundleChatsTitle),
        Some(&format!(
            "{}\n\n{}",
            language.text(Message::CeterisBundleChatsBody),
            sizes.join("\n")
        )),
        &[
            language.text(Message::CeterisQuitCancel),
            language.text(Message::CeterisBundleChatsNone),
            language.text(Message::CeterisBundleChatsAll),
        ],
        cx,
    );
    let tabs = open_tabs(cx);
    let picked_prompt = language.text(Message::CeterisBundlePick);
    cx.spawn_in(window, async move |pane, cx| {
        let agents = match answer.await {
            Ok(1) => Vec::new(),
            Ok(2) => roots,
            _ => return,
        };
        let Ok(picked) = pane.update(cx, |_, cx| {
            cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(picked_prompt.into()),
            })
        }) else {
            return;
        };
        let Ok(Ok(Some(paths))) = picked.await else { return };
        let Some(parent) = paths.into_iter().next() else { return };
        let folder =
            parent.join(format!("ceteris-export-{}", chrono::Local::now().format("%Y%m%d-%H%M")));
        let written = cx
            .background_executor()
            .spawn(async move {
                let data_dir = crate::platform::dirs::data_dir().to_owned();
                let text = match std::fs::read_to_string(pebrel_settings::settings_path()) {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
                    result => result?,
                };
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_millis() as u64);
                let archive = crate::ceteris::archive::export(
                    &data_dir,
                    &text,
                    false,
                    env!("CARGO_PKG_VERSION"),
                    now,
                )?;
                let hostname = std::env::var("COMPUTERNAME").unwrap_or_default();
                data_bundle::write(&folder, &archive, &tabs, &agents, &home_text(), &hostname, now)
                    .map(|_| folder)
            })
            .await;
        let _ = pane.update_in(cx, |_, window, cx| {
            let language = crate::gpui_shell::config::ui_language(cx);
            match written {
                Ok(folder) => toast(
                    window,
                    cx,
                    ToastKind::Success,
                    language.format(
                        Message::CeterisBundleExported,
                        &[("path", &folder.display().to_string())],
                    ),
                ),
                Err(error) => {
                    log::warn!("export data bundle: {error}");
                    toast(window, cx, ToastKind::Warning, format!("export data bundle: {error}"));
                },
            }
        });
    })
    .detach();
}

fn start_import(_pane: &mut SettingsPane, window: &mut Window, cx: &mut Context<SettingsPane>) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(language.text(Message::CeterisBundleImportPick).into()),
    });
    cx.spawn_in(window, async move |pane, cx| {
        let Ok(Ok(Some(paths))) = picked.await else { return };
        let Some(dir) = paths.into_iter().next() else { return };
        let planned = cx
            .background_executor()
            .spawn(async move {
                let manifest =
                    data_bundle::read_manifest(&dir).map_err(|error| error.to_string())?;
                let bytes = data_bundle::archive_bytes(&dir)
                    .map_err(|error| format!("import data bundle: ceteris.json: {error}"))?;
                let plan = crate::ceteris::archive::plan(&bytes, &dir)
                    .map_err(|error| error.to_string())?;
                let source_home = manifest["home"].as_str().unwrap_or_default().to_owned();
                let (tabs, missing) = data_bundle::read_tabs(&dir, &source_home, &home_text())
                    .map_err(|error| error.to_string())?;
                Ok::<_, String>((plan, dir, source_home, tabs, missing))
            })
            .await;
        let _ = pane.update_in(cx, |pane, window, cx| match planned {
            Ok((plan, dir, source_home, tabs, missing)) => {
                log::info!(
                    "data bundle: {} tabs to reopen, {missing} folders missing here",
                    tabs.len()
                );
                cx.set_global(PendingBundleTabs { source: plan.source.clone(), tabs });
                let roots = agent_roots();
                let home = home_text();
                // Chats are only added or updated, never deleted, and only after
                // the user confirmed the import.
                let copy_chats: super::electron_import::AfterImport = Box::new(move || {
                    for (agent, stats) in
                        data_bundle::import_agents(&dir, &source_home, &home, &roots)
                    {
                        log::info!(
                            "data bundle: {} chats: {} files, {} failed",
                            agent.id(),
                            stats.files,
                            stats.failed
                        );
                    }
                });
                super::electron_import::confirm(
                    plan,
                    Message::CeterisBundleImportConfirmTitle,
                    Some(copy_chats),
                    pane,
                    window,
                    cx,
                );
            },
            Err(error) => {
                log::warn!("{error}");
                toast(window, cx, ToastKind::Warning, error);
            },
        });
    })
    .detach();
}

/// Tabs of the bundle being imported, reopened only after that import is
/// confirmed and written (keyed by the bundle folder, so a cancelled bundle
/// never reopens tabs on a later settings archive import).
struct PendingBundleTabs {
    source: PathBuf,
    tabs: Vec<BundleTab>,
}

impl gpui::Global for PendingBundleTabs {}

/// Called after an import from `source` was written: reopen its bundled tabs
/// in the active window, each in its folder with its template.
pub(super) fn reopen_bundled_tabs(source: &std::path::Path, cx: &mut App) {
    let Some(pending) = cx.try_global::<PendingBundleTabs>() else { return };
    if pending.source != source {
        return;
    }
    let tabs = cx.remove_global::<PendingBundleTabs>().tabs;
    let Some((handle, workspace)) = super::agent_updates::active_workspace(cx) else {
        log::warn!("data bundle: no window to reopen {} bundled tabs in", tabs.len());
        return;
    };
    let count = tabs.len();
    let reopened = handle.update(cx, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            for tab in &tabs {
                super::folder_sidebar::launch_template(
                    workspace,
                    &tab.path_id,
                    &tab.template_id,
                    window,
                    cx,
                );
            }
        })
    });
    match reopened {
        Ok(()) => log::info!("data bundle: reopened {count} bundled tabs"),
        Err(error) => log::warn!("data bundle: reopening {count} tabs failed: {error}"),
    }
}
