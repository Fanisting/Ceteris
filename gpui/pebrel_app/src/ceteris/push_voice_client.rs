//! Sends one AI voice request (ADR-057) to OpenRouter and returns the cleaned
//! notification text. Blocking: callers run it on a background executor.
//!
//! The key is the OpenRouter provider key that Settings, AI already keeps in
//! the credential store (`ai_providers`); it is sent only to OpenRouter. The
//! model comes from the Ceteris setting (GLM 5.3 Flash by default). Every
//! failure is an error the caller logs before it falls back to the plain text.
//!
//! Do not decide whether to notify here; `done_notify` and the workspace do.

use std::sync::LazyLock;
use std::time::Duration;

use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::push_voice::{self, PushTurn};
use crate::ai_providers::ProviderKind;
use pebrel_settings::ceteris::agent_notices::NoticeVoice;

const ENDPOINT: &str = "https://openrouter.ai/api/v1/chat/completions";
/// A late cute text is worse than a plain one on time.
const TIMEOUT: Duration = Duration::from_secs(5);

static CLIENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::config::Config::builder()
        .timeout_global(Some(TIMEOUT))
        .timeout_connect(Some(Duration::from_millis(1500)))
        .max_redirects(0)
        .build()
        .new_agent()
});

/// One request: voice, language, model and the facts of the turn.
#[derive(Debug, Clone)]
pub(crate) struct VoiceRequest {
    pub voice: NoticeVoice,
    pub chinese: bool,
    pub model: String,
    pub turn: PushTurn,
}

/// The OpenRouter key from the provider store, or an error naming the fix.
fn openrouter_key() -> Result<Zeroizing<String>, String> {
    let id = crate::ai_providers::preset_id(ProviderKind::OpenRouter);
    let bytes = crate::ai_providers::load_api_key(&id)
        .map_err(|error| {
            format!("cannot read the OpenRouter key {id} from the credential store: {error}")
        })?
        .ok_or_else(|| {
            "no OpenRouter key: add one in Settings, AI providers, or turn the AI voice off"
                .to_owned()
        })?;
    let key = String::from_utf8(bytes)
        .map_err(|_| format!("the stored OpenRouter key {id} is not UTF-8; save it again"))?;
    Ok(Zeroizing::new(key.trim().to_owned()))
}

/// Asks the model for `(title, body)`. Blocking, at most [`TIMEOUT`].
pub(crate) fn request(request: &VoiceRequest) -> Result<(String, String), String> {
    let key = openrouter_key()?;
    let system = push_voice::system_prompt(
        request.voice,
        request.chinese,
        request.turn.sticker,
        !request.turn.answer.is_empty(),
    );
    let body = json!({
        "model": request.model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": push_voice::user_message(&request.turn)},
        ],
        "max_tokens": 300,
    });
    let bearer = Zeroizing::new(format!("Bearer {}", key.as_str()));
    let mut response =
        CLIENT.post(ENDPOINT).header("Authorization", bearer.as_str()).send_json(&body).map_err(
            |error| format!("OpenRouter request for model {} failed: {error}", request.model),
        )?;
    let value: Value = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_json()
        .map_err(|error| format!("OpenRouter reply is not JSON: {error}"))?;
    let text = value["choices"][0]["message"]["content"].as_str().ok_or_else(|| {
        format!("OpenRouter reply has no message content (model {})", request.model)
    })?;
    push_voice::parse_reply(text, request.chinese)
        .ok_or_else(|| format!("model {} gave no usable title and body", request.model))
}
