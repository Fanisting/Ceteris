//! One bounded chat completion against the provider chosen for prompt
//! predictions (Pebrel's `prompt_suggestions_provider_id` and `_model`). Used
//! by next prompt chips and by AI tab titles, which share one provider, one
//! key and one cost total, as in the Electron build.
//!
//! Keys stay in Credential Manager (`CeterisNext/AI/<provider id>`) and are
//! read here, on a background thread, for each call. Blocking: never call
//! from the UI thread.
//!
//! Do not send anything but the system text and the screen excerpt; never the
//! user's name or file contents.

use std::time::Duration;

use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::ai_providers::{AiProvider, ProviderKind};

const OPENROUTER_BASE: &str = "https://openrouter.ai/api/v1";

/// What one call sends.
pub(crate) struct Ask<'a> {
    pub system: &'a str,
    pub user: &'a str,
    pub max_tokens: u32,
    pub temperature: f32,
    pub timeout: Duration,
}

/// A successful reply: the text and the provider's `usage` field.
#[derive(Debug)]
pub(crate) struct Reply {
    pub text: String,
    pub usage: Option<Value>,
    pub model: String,
}

/// The provider and model configured for predictions, or an error naming
/// what to set up.
///
/// # Errors
/// Predictions are off, the provider was removed, or it does not speak the
/// OpenAI chat protocol.
pub(crate) fn configured_provider() -> Result<AiProvider, String> {
    let settings = pebrel_settings::RuntimeSettings::load().prompt_suggestions;
    if !settings.enabled {
        return Err("prompt predictions are off; turn them on in Settings, Providers".into());
    }
    let mut provider = crate::ai_providers::load()
        .providers
        .into_iter()
        .find(|provider| provider.id == settings.provider_id)
        .ok_or_else(|| {
            format!(
                "prediction provider {:?} no longer exists; pick another in Settings, Providers",
                settings.provider_id
            )
        })?;
    if !provider.kind.uses_openai_protocol() || provider.kind == ProviderKind::AzureOpenAi {
        return Err(format!(
            "provider {:?} ({}) does not speak the OpenAI chat protocol; pick OpenRouter, \
             OpenAI, Ollama or a custom OpenAI compatible address",
            provider.name,
            provider.kind.label()
        ));
    }
    provider.model = settings.model;
    Ok(provider)
}

/// Chat completions URL for a provider base address, with or without the
/// final path.
///
/// # Errors
/// The address is not http or https.
pub(crate) fn endpoint(provider: &AiProvider) -> Result<String, String> {
    let base = provider.base_url.trim().trim_end_matches('/');
    if !(base.starts_with("https://") || base.starts_with("http://")) {
        return Err(format!(
            "provider {:?} address {base:?} must start with http:// or https://",
            provider.name
        ));
    }
    if provider.full_url || base.ends_with("/chat/completions") {
        return Ok(base.to_owned());
    }
    Ok(format!("{base}/chat/completions"))
}

/// Request body. OpenRouter is asked for the price; reasoning is switched off
/// when `no_reasoning`, since it only slows a short guess down.
pub(crate) fn body(provider: &AiProvider, ask: &Ask<'_>, no_reasoning: bool) -> Value {
    let mut body = json!({
        "model": provider.model,
        "max_tokens": ask.max_tokens,
        "temperature": ask.temperature,
        "messages": [
            {"role": "system", "content": ask.system},
            {"role": "user", "content": ask.user},
        ],
    });
    if provider.base_url.trim().starts_with(OPENROUTER_BASE) {
        body["usage"] = json!({"include": true});
    }
    if no_reasoning {
        body["reasoning"] = json!({"enabled": false});
    }
    body
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::config::Config::builder()
        .timeout_global(Some(timeout))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .new_agent()
}

/// Sends `ask` to `provider`. Blocking.
///
/// # Errors
/// No key saved for a provider that needs one, the network failed, the API
/// refused (status and the first 200 bytes of its answer), or the reply had
/// no text. Each message says what to check next.
pub(crate) fn complete(provider: &AiProvider, ask: &Ask<'_>) -> Result<Reply, String> {
    let url = endpoint(provider)?;
    let key = Zeroizing::new(
        crate::ai_providers::load_api_key(&provider.id)
            .map_err(|error| {
                format!(
                    "read key of provider {:?} from Credential Manager: {error}; save the key \
                     again in Settings, Providers",
                    provider.name
                )
            })?
            .unwrap_or_default(),
    );
    let key = std::str::from_utf8(&key)
        .map_err(|_| format!("key of provider {:?} is not text; save it again", provider.name))?;
    if key.is_empty() && provider.kind.requires_api_key() {
        return Err(format!(
            "provider {:?} has no key; add it in Settings, Providers",
            provider.name
        ));
    }
    let client = agent(ask.timeout);
    let send = |no_reasoning: bool| -> Result<(u16, String), String> {
        let mut request = client.post(&url).header("Content-Type", "application/json");
        let bearer = Zeroizing::new(format!("Bearer {key}"));
        if !key.is_empty() {
            request = request.header("Authorization", bearer.as_str());
        }
        let mut response =
            request.send_json(body(provider, ask, no_reasoning)).map_err(|error| {
                format!("request to {url} failed: {error}; check the network or the proxy")
            })?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .with_config()
            .limit(256 * 1024)
            .read_to_string()
            .map_err(|error| format!("read reply from {url}: {error}"))?;
        Ok((status, text))
    };
    let (mut status, mut text) = send(true)?;
    // Some models refuse to switch reasoning off; ask again without that field.
    if status == 400 {
        (status, text) = send(false)?;
    }
    if !(200..300).contains(&status) {
        let detail: String = text.chars().take(200).collect();
        return Err(format!(
            "{url} returned {status}: {detail}. Possible causes: the key was revoked, the model \
             name {:?} is wrong, or the account has no credit",
            provider.model
        ));
    }
    parse_reply(&text, &provider.model)
}

/// Reads a chat completions reply.
///
/// # Errors
/// The body is not JSON or holds no message text (a reasoning model can spend
/// every token thinking).
pub(crate) fn parse_reply(text: &str, model: &str) -> Result<Reply, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|error| format!("reply is not JSON ({error}); is the address an OpenAI API?"))?;
    let content = value["choices"][0]["message"]["content"].as_str().unwrap_or("").trim();
    if content.is_empty() {
        return Err(format!(
            "model {model:?} sent an empty reply; a reasoning model may have used all its \
             tokens thinking, try another model"
        ));
    }
    Ok(Reply {
        text: content.to_owned(),
        usage: value.get("usage").cloned(),
        model: model.to_owned(),
    })
}
