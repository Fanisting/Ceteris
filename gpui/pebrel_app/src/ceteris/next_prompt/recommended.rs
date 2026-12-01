//! Recommended OpenRouter models for next prompt suggestions (ADR-025,
//! Electron `RECOMMENDED_NEXT_PROMPT_MODELS`), with their prices.
//!
//! A suggestion goes out after every finished turn, so cheap and fast matter
//! more than clever. The list and its prices ship as data: the settings page
//! shows them without a network call, and tests never fetch. Prices are US
//! dollars per million tokens (input, output) as OpenRouter listed them on
//! [`PRICES_CHECKED`]; update both together.
//!
//! Do not fetch here and do not read settings; the row in
//! `gpui_shell/ceteris/next_prompt.rs` saves the pick.

use crate::ai_providers::{AiProvider, ProviderKind};
use crate::i18n::Message;

/// The day the ids and prices below were checked against OpenRouter's model list.
pub(crate) const PRICES_CHECKED: &str = "2026-12-01";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RecommendedModel {
    /// The OpenRouter model id saved as `prompt_suggestions_model`.
    pub id: &'static str,
    /// Name and the reason to pick it.
    pub reason: Message,
    pub input_per_million: f64,
    pub output_per_million: f64,
}

pub(crate) const RECOMMENDED: [RecommendedModel; 5] = [
    RecommendedModel {
        id: "meta-llama/llama-3.1-8b-instruct",
        reason: Message::CeterisNextPromptModelLlama,
        input_per_million: 0.05,
        output_per_million: 0.08,
    },
    RecommendedModel {
        id: "mistralai/ministral-8b-2512",
        reason: Message::CeterisNextPromptModelMinistral,
        input_per_million: 0.15,
        output_per_million: 0.15,
    },
    RecommendedModel {
        id: "qwen/qwen3.7-flash",
        reason: Message::CeterisNextPromptModelQwen,
        input_per_million: 0.03,
        output_per_million: 0.13,
    },
    RecommendedModel {
        id: "google/gemini-2.5-flash-lite",
        reason: Message::CeterisNextPromptModelGemini,
        input_per_million: 0.10,
        output_per_million: 0.40,
    },
    RecommendedModel {
        id: "anthropic/claude-haiku-5.5",
        reason: Message::CeterisNextPromptModelHaiku,
        input_per_million: 0.10,
        output_per_million: 0.50,
    },
];

/// Input and output price per million tokens, `$0.050 / $0.080`: three
/// decimals below ten cents so cheap models stay apart, else two.
pub(crate) fn format_price(input: f64, output: f64) -> String {
    let one = |usd: f64| if usd < 0.1 { format!("${usd:.3}") } else { format!("${usd:.2}") };
    format!("{} / {}", one(input), one(output))
}

/// The provider a recommended pick runs on: the first OpenRouter provider
/// that holds a key. `None` means OpenRouter is not connected yet.
pub(crate) fn openrouter_provider(providers: &[AiProvider]) -> Option<&AiProvider> {
    providers
        .iter()
        .find(|provider| provider.kind == ProviderKind::OpenRouter && provider.api_key_set)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_keep_cheap_models_apart() {
        assert_eq!(format_price(0.05, 0.08), "$0.050 / $0.080");
        assert_eq!(format_price(0.15, 0.4), "$0.15 / $0.40");
        let shown: Vec<String> = RECOMMENDED
            .iter()
            .map(|model| format_price(model.input_per_million, model.output_per_million))
            .collect();
        assert_eq!(shown[0], "$0.050 / $0.080");
        assert_eq!(shown[4], "$0.10 / $0.50");
    }

    #[test]
    fn every_recommended_id_is_an_openrouter_id_and_unique() {
        for (index, model) in RECOMMENDED.iter().enumerate() {
            assert!(model.id.contains('/'), "{} needs a vendor prefix", model.id);
            assert!(model.input_per_million > 0.0 && model.output_per_million > 0.0);
            assert!(RECOMMENDED[..index].iter().all(|earlier| earlier.id != model.id));
        }
    }

    #[test]
    fn a_pick_needs_an_openrouter_provider_with_a_key() {
        let mut keyless = AiProvider::preset(ProviderKind::OpenRouter, "or-1");
        let other =
            AiProvider { api_key_set: true, ..AiProvider::preset(ProviderKind::Zhipu, "zhipu") };
        assert_eq!(openrouter_provider(&[other.clone(), keyless.clone()]), None);
        keyless.api_key_set = true;
        let providers = [other, keyless];
        assert_eq!(openrouter_provider(&providers).map(|p| p.id.as_str()), Some("or-1"));
    }
}
