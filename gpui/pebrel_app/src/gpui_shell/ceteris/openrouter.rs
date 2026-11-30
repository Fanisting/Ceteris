//! "Connect OpenRouter" button of next prompt suggestions (ADR-025): runs the
//! PKCE sign in (`crate::ceteris::openrouter_connect`) on the background
//! executor, then stores the key in Pebrel's OpenRouter provider (Credential
//! Manager, never a settings file) and makes it the suggestions provider.

use gpui::App;

use crate::ai_providers::{self, ProviderKind};
use crate::ceteris::openrouter_connect;
use crate::gpui_shell::toast::ToastKind;
use crate::i18n::Message;

#[derive(Default)]
struct Running(bool);
impl gpui::Global for Running {}

pub(crate) fn running(cx: &App) -> bool {
    cx.try_global::<Running>().is_some_and(|running| running.0)
}

fn notice(kind: ToastKind, text: String, cx: &mut App) {
    if let Some(handle) = cx.active_window().or_else(|| cx.windows().first().copied()) {
        let _ = handle
            .update(cx, |_, window, cx| crate::gpui_shell::toast::toast(window, cx, kind, text));
    }
}

/// Saves `key` on the OpenRouter provider and selects it for suggestions.
/// The Electron import uses it too, so an imported key lands where the
/// browser sign in puts one.
pub(crate) fn adopt_key(key: &str, cx: &mut App) -> Result<(), String> {
    let mut store = ai_providers::load();
    let index = match store.providers.iter().position(|p| p.kind == ProviderKind::OpenRouter) {
        Some(index) => index,
        None => {
            let id = ai_providers::preset_id(ProviderKind::OpenRouter);
            store.providers.push(ai_providers::AiProvider::preset(ProviderKind::OpenRouter, id));
            store.providers.len() - 1
        },
    };
    let provider = &mut store.providers[index];
    provider.enabled = true;
    ai_providers::store_provider_api_key(provider, key)
        .map_err(|e| format!("OpenRouter key could not be saved to Credential Manager ({e})"))?;
    let id = provider.id.clone();
    ai_providers::save(&store).map_err(|e| format!("provider list could not be saved ({e})"))?;
    super::profile::persist(&[(pebrel_settings::PromptSuggestions::PROVIDER_KEY, id)], cx)
        .map_err(|e| format!("settings could not be saved ({e})"))
}

/// Starts the browser sign in; one at a time.
pub(crate) fn connect(cx: &mut App) {
    if running(cx) {
        return;
    }
    cx.set_global(Running(true));
    let (urls, url_rx) = std::sync::mpsc::channel::<String>();
    let work = cx.background_executor().spawn(async move {
        openrouter_connect::connect(move |url| {
            let _ = urls.send(url);
        })
    });
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        // The URL arrives as soon as the listener is up; open it on the UI thread.
        let mut url = None;
        for _ in 0..50 {
            if let Ok(found) = url_rx.try_recv() {
                url = Some(found);
                break;
            }
            executor.timer(std::time::Duration::from_millis(100)).await;
        }
        if let Some(url) = url {
            cx.update(|cx| cx.open_url(&url));
        }
        let result = work.await;
        cx.update(|cx| {
            cx.set_global(Running(false));
            let language = crate::gpui_shell::config::ui_language(cx);
            match result.and_then(|key| adopt_key(&key, cx)) {
                Ok(()) => notice(
                    ToastKind::Success,
                    language.text(Message::CeterisNextPromptOpenrouterDone).to_owned(),
                    cx,
                ),
                Err(error) => {
                    log::warn!("openrouter: {error}");
                    notice(ToastKind::Warning, error, cx);
                },
            }
            cx.refresh_windows();
        });
    })
    .detach();
}
