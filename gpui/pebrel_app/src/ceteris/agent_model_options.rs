//! What the model and effort menus offer (`model-effort`, ADR-038): the
//! agent's own model and effort (shown grey when Ceteris sets nothing) and
//! the models it can run.
//!
//! Claude Code: `settings.json` keys `model` and `effortLevel` (or the
//! `modelSettings` entry whose id contains the model alias); its models are
//! the family aliases in [`CLAUDE_MODELS`]. Codex: the top-level `model` and
//! `model_reasoning_effort` lines of `config.toml`, models from
//! `models_cache.json` (hidden ones left out).
//!
//! Read only: never write the agents' files. Blocking file I/O; call from a
//! background thread. Dirs come from `CLAUDE_CONFIG_DIR` / `CODEX_HOME` via
//! [`Dirs`], so tests and sandbox runs read temp copies.

use std::io;
use std::path::Path;

use super::agent_model::{CLAUDE_EFFORTS, CLAUDE_MODELS, CODEX_FALLBACK_EFFORTS, ModelAgent};
use super::agent_skills::Dirs;

/// A model and effort; an empty string means "not set".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ModelEffort {
    pub model: String,
    pub effort: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModelChoice {
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
}

/// Menu contents for one agent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Options {
    /// What the agent runs with when Ceteris passes no flags.
    pub own: ModelEffort,
    pub models: Vec<ModelChoice>,
}

impl Options {
    /// Efforts offered for `model` (the agent's own model when empty).
    pub(crate) fn efforts_for(&self, model: &str) -> Vec<String> {
        let model = if model.is_empty() { self.own.model.as_str() } else { model };
        let hit = self.models.iter().find(|choice| choice.id.eq_ignore_ascii_case(model));
        match hit.or_else(|| self.models.first()) {
            Some(choice) => choice.efforts.clone(),
            None => CODEX_FALLBACK_EFFORTS.iter().map(|e| (*e).to_owned()).collect(),
        }
    }
}

/// Label of a model id: the capitalised alias for Claude (also for a full
/// id the agent reports, such as `claude-opus-5-5`), the id otherwise.
pub(crate) fn model_label(agent: ModelAgent, model: &str) -> String {
    let lower = model.to_lowercase();
    if agent == ModelAgent::Claude
        && let Some(alias) = CLAUDE_MODELS
            .iter()
            .find(|alias| lower == **alias)
            .or_else(|| CLAUDE_MODELS.iter().find(|alias| lower.contains(*alias)))
    {
        let mut chars = alias.chars();
        return chars.next().map(|c| c.to_ascii_uppercase()).into_iter().chain(chars).collect();
    }
    model.to_owned()
}

fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn invalid(path: &Path, what: &str, error: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{} is not {what} ({error}); the menu shows no own value", path.display()),
    )
}

/// Claude Code's own model and effort. A missing file gives empty values.
///
/// # Errors
/// The file exists but cannot be read or is not JSON.
pub(crate) fn claude_own(claude_dir: &Path) -> io::Result<ModelEffort> {
    let path = claude_dir.join("settings.json");
    let Some(text) = read_optional(&path)? else { return Ok(ModelEffort::default()) };
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| invalid(&path, "JSON", e))?;
    let string = |value: Option<&serde_json::Value>| {
        value.and_then(serde_json::Value::as_str).unwrap_or_default().to_owned()
    };
    let model = string(json.get("model"));
    let mut effort = string(json.get("effortLevel"));
    if effort.is_empty()
        && !model.is_empty()
        && let Some(per_model) = json.get("modelSettings").and_then(serde_json::Value::as_object)
        && let Some((_, entry)) =
            per_model.iter().find(|(id, _)| id.to_lowercase().contains(&model.to_lowercase()))
    {
        effort = string(entry.get("effortLevel"));
    }
    Ok(ModelEffort { model, effort })
}

/// Codex's own model and effort: plain string keys before the first table.
///
/// # Errors
/// The file exists but cannot be read.
pub(crate) fn codex_own(codex_dir: &Path) -> io::Result<ModelEffort> {
    let path = codex_dir.join("config.toml");
    let Some(text) = read_optional(&path)? else { return Ok(ModelEffort::default()) };
    let mut out = ModelEffort::default();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            continue;
        };
        let Some((inner, _)) = value[1..].split_once(quote) else { continue };
        match key.trim() {
            "model" => inner.clone_into(&mut out.model),
            "model_reasoning_effort" => inner.clone_into(&mut out.effort),
            _ => {},
        }
    }
    Ok(out)
}

/// Codex models from `models_cache.json`. A missing file gives none.
///
/// # Errors
/// The file exists but cannot be read or is not JSON.
pub(crate) fn codex_models(codex_dir: &Path) -> io::Result<Vec<ModelChoice>> {
    let path = codex_dir.join("models_cache.json");
    let Some(text) = read_optional(&path)? else { return Ok(Vec::new()) };
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| invalid(&path, "JSON", e))?;
    let models = json.get("models").and_then(serde_json::Value::as_array);
    Ok(models
        .into_iter()
        .flatten()
        .filter(|model| model.get("visibility").and_then(serde_json::Value::as_str) != Some("hide"))
        .filter_map(|model| {
            let slug = model.get("slug")?.as_str()?.to_owned();
            let levels: Vec<String> = model
                .get("supported_reasoning_levels")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|level| {
                    level.get("effort").and_then(serde_json::Value::as_str).or(level.as_str())
                })
                .map(str::to_owned)
                .collect();
            let label = model
                .get("display_name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&slug)
                .to_owned();
            let efforts = if levels.is_empty() {
                CODEX_FALLBACK_EFFORTS.iter().map(|e| (*e).to_owned()).collect()
            } else {
                levels
            };
            Some(ModelChoice { id: slug, label, efforts })
        })
        .collect())
}

/// Everything the menus of `agent` show, plus the read errors. A file that
/// cannot be read leaves its part empty (no grey own value, or no Codex
/// models); the caller logs the errors.
pub(crate) fn options(agent: ModelAgent, dirs: &Dirs) -> (Options, Vec<io::Error>) {
    let mut errors = Vec::new();
    fn keep<T: Default>(errors: &mut Vec<io::Error>, result: io::Result<T>) -> T {
        result.map_err(|error| errors.push(error)).unwrap_or_default()
    }
    let options = match agent {
        ModelAgent::Claude => Options {
            own: keep(&mut errors, claude_own(&dirs.claude)),
            models: CLAUDE_MODELS
                .iter()
                .map(|alias| ModelChoice {
                    id: (*alias).to_owned(),
                    label: model_label(agent, alias),
                    efforts: CLAUDE_EFFORTS.iter().map(|e| (*e).to_owned()).collect(),
                })
                .collect(),
        },
        ModelAgent::Codex => Options {
            own: keep(&mut errors, codex_own(&dirs.codex)),
            models: keep(&mut errors, codex_models(&dirs.codex)),
        },
    };
    (options, errors)
}

#[cfg(test)]
#[path = "agent_model_options_tests.rs"]
mod tests;
