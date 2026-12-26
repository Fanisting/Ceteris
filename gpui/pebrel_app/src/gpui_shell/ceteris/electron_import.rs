//! "Import from Ceteris (Electron)" row: pick the Electron data folder, show
//! what will be imported, then write it. The logic is in
//! `crate::ceteris::electron_import`; this file only drives the dialogs.
//!
//! The folder picker opens without a preset folder; the import never looks at
//! a folder the user did not choose.

use gpui::{AnyElement, Context, PathPromptOptions, Window};

use crate::ceteris::electron_import::{self, ImportPlan, Skipped};
use crate::gpui_shell::settings_pane::SettingsPane;
use crate::gpui_shell::toast::{ToastKind, toast};
use crate::i18n::Message;

pub(super) fn rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    vec![pane.ceteris_button_row(
        "ceteris-import-electron",
        language.text(Message::CeterisImportLabel),
        language.text(Message::CeterisImportDescription),
        language.text(Message::CeterisImportButton),
        start,
        cx,
    )]
}

fn start(_pane: &mut SettingsPane, window: &mut Window, cx: &mut Context<SettingsPane>) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(language.text(Message::CeterisImportPick).into()),
    });
    cx.spawn_in(window, async move |pane, cx| {
        let Ok(Ok(Some(paths))) = picked.await else { return };
        let Some(source) = paths.into_iter().next() else { return };
        let planned =
            cx.background_executor().spawn(async move { electron_import::plan(&source) }).await;
        let _ = pane.update_in(cx, |pane, window, cx| match planned {
            Ok(plan) => confirm(plan, Message::CeterisImportConfirmTitle, None, pane, window, cx),
            Err(error) => {
                log::warn!("{error}");
                toast(window, cx, ToastKind::Warning, error.to_string());
            },
        });
    })
    .detach();
}

/// Work that runs off the UI thread once the user confirmed and the stores
/// were written (the data bundle copies agent chats here).
pub(super) type AfterImport = Box<dyn FnOnce() + Send + 'static>;

pub(super) fn confirm(
    plan: ImportPlan,
    title: Message,
    after: Option<AfterImport>,
    _pane: &mut SettingsPane,
    window: &mut Window,
    cx: &mut Context<SettingsPane>,
) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let summary = &plan.summary;
    let mut body = language.format(
        Message::CeterisImportSummary,
        &[
            ("folders", &summary.folders.to_string()),
            ("tags", &summary.tags.to_string()),
            ("templates", &summary.custom_templates.to_string()),
            ("prompts", &summary.prompts.to_string()),
            ("shelved", &summary.shelved_tabs.to_string()),
            ("tabs", &summary.restore_tabs.to_string()),
            ("settings", &summary.settings.to_string()),
        ],
    );
    if plan.openrouter_key.is_some() {
        body.push_str(
            "

",
        );
        body.push_str(language.text(Message::CeterisImportOpenrouterKey));
    }
    if !plan.skipped.is_empty() {
        body.push_str("\n\n");
        body.push_str(language.text(Message::CeterisImportSkipped));
        for item in &plan.skipped {
            body.push_str("\n- ");
            body.push_str(&match item {
                Skipped::OrphanSshFolders(count) => language.format(
                    Message::CeterisImportSkippedItemsSshFolders,
                    &[("count", &count.to_string())],
                ),
                Skipped::DefaultShell(shell) => {
                    language.format(Message::CeterisImportSkippedItemsShell, &[("shell", shell)])
                },
                Skipped::NextPromptAddress(address) => language.format(
                    Message::CeterisImportSkippedItemsNextPromptAddress,
                    &[("address", address)],
                ),
                Skipped::OpenRouterKey => {
                    language.text(Message::CeterisImportSkippedItemsOpenRouter).to_owned()
                },
                Skipped::SshProfiles => {
                    language.text(Message::CeterisImportSkippedItemsSsh).to_owned()
                },
            });
        }
    }
    let answer = window.prompt(
        gpui::PromptLevel::Info,
        language.text(title),
        Some(&body),
        &[language.text(Message::CeterisQuitCancel), language.text(Message::CeterisImportButton)],
        cx,
    );
    cx.spawn_in(window, async move |pane, cx| {
        if !matches!(answer.await, Ok(1)) {
            return;
        }
        let data_dir = crate::platform::dirs::data_dir().to_owned();
        let stores = plan.clone();
        let written = cx
            .background_executor()
            .spawn(async move {
                let written = electron_import::apply(&stores, &data_dir);
                if written.is_ok()
                    && let Some(after) = after
                {
                    after();
                }
                written
            })
            .await;
        let _ = pane.update_in(cx, |pane, window, cx| {
            let language = crate::gpui_shell::config::ui_language(cx);
            match written {
                Ok(()) => {
                    let updates: Vec<(&str, String)> = plan
                        .settings
                        .iter()
                        .map(|(key, value)| (key.as_str(), value.clone()))
                        .collect();
                    pane.ceteris_persist(&updates, cx);
                    if plan.auto_start {
                        // The Startup shortcut, through the same path as the switch.
                        pane.ceteris_toggle("launch_at_login", true, window, cx);
                    }
                    let stored = plan
                        .openrouter_key
                        .as_ref()
                        .map(|key| super::openrouter::adopt_key(&key.0, cx));
                    if let Some(Err(error)) = stored {
                        log::warn!("import: storing the OpenRouter key failed: {error}");
                        toast(window, cx, ToastKind::Warning, error);
                    }
                    toast(window, cx, ToastKind::Info, language.text(Message::CeterisImportDone));
                    // Deferred: the target window may be this one, mid update.
                    let source = plan.source.clone();
                    cx.defer(move |cx| super::data_bundle::reopen_bundled_tabs(&source, cx));
                },
                Err(error) => {
                    log::warn!("{error}");
                    toast(window, cx, ToastKind::Warning, error.to_string());
                },
            }
        });
    })
    .detach();
}
