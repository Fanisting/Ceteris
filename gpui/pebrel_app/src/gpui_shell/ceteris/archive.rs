//! "Export settings archive" and "Import settings archive" rows. The archive
//! format and its checks are in `crate::ceteris::archive`; import reuses the
//! Electron import's confirm dialog and write path.

use gpui::{AnyElement, Context, PathPromptOptions, Window};

use crate::ceteris::archive;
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
            "ceteris-archive-export",
            language.text(Message::CeterisArchiveExportLabel),
            language.text(Message::CeterisArchiveExportDescription),
            language.text(Message::CeterisArchiveExportButton),
            start_export,
            cx,
        ),
        pane.ceteris_button_row(
            "ceteris-archive-import",
            language.text(Message::CeterisArchiveImportLabel),
            language.text(Message::CeterisArchiveImportDescription),
            language.text(Message::CeterisImportButton),
            start_import,
            cx,
        ),
    ]
}

fn settings_text() -> std::io::Result<String> {
    match std::fs::read_to_string(pebrel_settings::settings_path()) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

fn start_export(_pane: &mut SettingsPane, window: &mut Window, cx: &mut Context<SettingsPane>) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let data_dir = crate::platform::dirs::data_dir().to_owned();
    let text = match settings_text() {
        Ok(text) => text,
        Err(error) => {
            toast(window, cx, ToastKind::Warning, format!("export settings archive: {error}"));
            return;
        },
    };
    let ask = archive::has_secrets(&data_dir, &text).then(|| {
        window.prompt(
            gpui::PromptLevel::Warning,
            language.text(Message::CeterisArchiveSecretsTitle),
            Some(language.text(Message::CeterisArchiveSecretsBody)),
            &[
                language.text(Message::CeterisQuitCancel),
                language.text(Message::CeterisArchiveSecretsPublic),
                language.text(Message::CeterisArchiveSecretsInclude),
            ],
            cx,
        )
    });
    let date = chrono::Local::now().format("%Y%m%d");
    let directory = crate::platform::dirs::home_dir().unwrap_or_else(|| data_dir.clone());
    let asked = ask.is_some();
    cx.spawn_in(window, async move |pane, cx| {
        let include_secrets = match ask {
            None => true,
            Some(answer) => match answer.await {
                Ok(1) => false,
                Ok(2) => true,
                _ => return,
            },
        };
        let suffix = match (asked, include_secrets) {
            (false, _) => "",
            (true, true) => "-with-secrets",
            (true, false) => "-public",
        };
        let suggested = format!("ceteris-config-{date}{suffix}.json");
        let Ok(picked) =
            pane.update(cx, |_, cx| cx.prompt_for_new_path(&directory, Some(&suggested)))
        else {
            return;
        };
        let Ok(Ok(Some(path))) = picked.await else { return };
        let written = cx
            .background_executor()
            .spawn(async move {
                let exported_at = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_millis() as u64);
                let value = archive::export(
                    &data_dir,
                    &text,
                    include_secrets,
                    env!("CARGO_PKG_VERSION"),
                    exported_at,
                )?;
                let mut bytes = serde_json::to_vec_pretty(&value).map_err(std::io::Error::other)?;
                bytes.push(b'\n');
                crate::atomic_file::write(&path, &bytes).map(|()| path)
            })
            .await;
        let _ = pane.update_in(cx, |_, window, cx| {
            let language = crate::gpui_shell::config::ui_language(cx);
            match written {
                Ok(path) => toast(
                    window,
                    cx,
                    ToastKind::Success,
                    language.format(
                        Message::CeterisArchiveExported,
                        &[("path", &path.display().to_string())],
                    ),
                ),
                Err(error) => {
                    log::warn!("export settings archive: {error}");
                    toast(window, cx, ToastKind::Warning, error.to_string());
                },
            }
        });
    })
    .detach();
}

fn start_import(_pane: &mut SettingsPane, window: &mut Window, cx: &mut Context<SettingsPane>) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(language.text(Message::CeterisArchiveImportPick).into()),
    });
    cx.spawn_in(window, async move |pane, cx| {
        let Ok(Ok(Some(paths))) = picked.await else { return };
        let Some(source) = paths.into_iter().next() else { return };
        let planned = cx
            .background_executor()
            .spawn(async move {
                let bytes = std::fs::read(&source).map_err(|error| {
                    format!("import settings archive: cannot read {}: {error}", source.display())
                })?;
                archive::plan(&bytes, &source).map_err(|error| error.to_string())
            })
            .await;
        let _ = pane.update_in(cx, |pane, window, cx| match planned {
            Ok(plan) => super::electron_import::confirm(
                plan,
                Message::CeterisArchiveImportConfirmTitle,
                None,
                pane,
                window,
                cx,
            ),
            Err(error) => {
                log::warn!("{error}");
                toast(window, cx, ToastKind::Warning, error);
            },
        });
    })
    .detach();
}
