//! Running cost of next prompt calls: a resettable total and a per day, per
//! model split for the 14 day chart. Stored in
//! `<data dir>/ceteris_next_prompt_usage.json`, written atomically.
//!
//! Only OpenRouter reports a price (`usage.cost`); other providers count as a
//! call with tokens and no cost (`unpriced_calls`).
//!
//! Do not call the network or GPUI from here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{Datelike as _, Duration, NaiveDate};
use serde::{Deserialize, Serialize};

/// Days kept in [`Usage::daily`]; older days drop out on the next call.
pub(crate) const DAYS_KEPT: usize = 30;
/// Key of the stacked segment that folds models past the chart's colours.
pub(crate) const OTHER_MODELS: &str = "other";
const FILE_NAME: &str = "ceteris_next_prompt_usage.json";
const VERSION: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ModelDay {
    pub calls: u64,
    pub cost_usd: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Day {
    pub calls: u64,
    pub cost_usd: f64,
    pub models: BTreeMap<String, ModelDay>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Usage {
    pub version: u32,
    pub calls: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub unpriced_calls: u64,
    /// Keyed by local day `YYYY-MM-DD`, which sorts as text in date order.
    pub daily: BTreeMap<String, Day>,
}

fn count(value: Option<&serde_json::Value>) -> f64 {
    value.and_then(serde_json::Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0)
}

impl Usage {
    /// Adds one response's `usage` field (may be missing or malformed) for a
    /// call to `model` made on `day`.
    pub(crate) fn add(&mut self, usage: Option<&serde_json::Value>, day: NaiveDate, model: &str) {
        let cost_value = usage.and_then(|u| u.get("cost"));
        let priced = cost_value
            .and_then(serde_json::Value::as_f64)
            .is_some_and(|n| n.is_finite() && n >= 0.0);
        let cost = count(cost_value);
        let entry = self.daily.entry(day.format("%Y-%m-%d").to_string()).or_default();
        entry.calls += 1;
        entry.cost_usd += cost;
        let per_model = entry.models.entry(model.to_owned()).or_default();
        per_model.calls += 1;
        per_model.cost_usd += cost;
        while self.daily.len() > DAYS_KEPT {
            let oldest = self.daily.keys().next().cloned().expect("daily is not empty");
            self.daily.remove(&oldest);
        }
        self.version = VERSION;
        self.calls += 1;
        self.input_tokens += count(usage.and_then(|u| u.get("prompt_tokens"))) as u64;
        self.output_tokens += count(usage.and_then(|u| u.get("completion_tokens"))) as u64;
        self.cost_usd += cost;
        self.unpriced_calls += u64::from(!priced);
    }
}

/// One bar of the daily chart: the day and one part per series key.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChartDay {
    pub day: NaiveDate,
    pub cost_usd: f64,
    pub parts: Vec<f64>,
}

/// The last `days` days ending `today`, oldest first. Series are model ids in
/// order of first appearance (a model keeps its colour across days); models
/// past `max_models` fold into [`OTHER_MODELS`].
pub(crate) fn daily_chart(
    usage: &Usage,
    today: NaiveDate,
    days: u32,
    max_models: usize,
) -> (Vec<String>, Vec<ChartDay>) {
    let window: Vec<(NaiveDate, Option<&Day>)> = (0..days)
        .rev()
        .map(|back| {
            let day = today - Duration::days(i64::from(back));
            (day, usage.daily.get(&day.format("%Y-%m-%d").to_string()))
        })
        .collect();
    let mut order: Vec<String> = Vec::new();
    for (_, hit) in &window {
        let Some(hit) = hit else { continue };
        let mut models: Vec<(&String, &ModelDay)> = hit.models.iter().collect();
        models.sort_by(|a, b| b.1.cost_usd.total_cmp(&a.1.cost_usd));
        for (model, _) in models {
            if !order.contains(model) {
                order.push(model.clone());
            }
        }
    }
    let folded = order.len() > max_models;
    let mut series: Vec<String> = order.into_iter().take(max_models).collect();
    let named = series.len();
    if folded {
        series.push(OTHER_MODELS.to_owned());
    }
    let bars = window
        .into_iter()
        .map(|(day, hit)| {
            let mut parts = vec![0.0; series.len()];
            if let Some(hit) = hit {
                for (model, value) in &hit.models {
                    let slot = series[..named].iter().position(|s| s == model).unwrap_or(named);
                    parts[slot] += value.cost_usd;
                }
            }
            ChartDay { day, cost_usd: hit.map_or(0.0, |h| h.cost_usd), parts }
        })
        .collect();
    (series, bars)
}

/// Today's local date, so a day ends at the user's midnight.
pub(crate) fn local_today() -> NaiveDate {
    let now = chrono::Local::now();
    NaiveDate::from_ymd_opt(now.year(), now.month(), now.day()).expect("local date is valid")
}

pub(crate) fn store_path() -> PathBuf {
    crate::platform::dirs::data_dir().join(FILE_NAME)
}

/// Loads the totals. A missing file is an empty total.
///
/// # Errors
/// The file exists but cannot be read or is not a version 1 usage document;
/// the message names the path so the user can delete or restore it.
pub(crate) fn load(path: &Path) -> Result<Usage, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Usage::default()),
        Err(error) => return Err(format!("read next prompt usage {}: {error}", path.display())),
    };
    let usage: Usage = serde_json::from_str(&text).map_err(|error| {
        format!(
            "parse next prompt usage {}: {error}; the file is damaged or from a newer build, \
             reset the total in Settings or delete the file",
            path.display()
        )
    })?;
    if usage.version != VERSION {
        return Err(format!(
            "next prompt usage {} has version {}, expected {VERSION}; reset the total in Settings",
            path.display(),
            usage.version
        ));
    }
    Ok(usage)
}

/// Writes the totals atomically.
///
/// # Errors
/// The data dir is not writable; the message names the path.
pub(crate) fn save(path: &Path, usage: &Usage) -> Result<(), String> {
    let mut usage = usage.clone();
    usage.version = VERSION;
    let bytes = serde_json::to_vec_pretty(&usage).expect("usage serializes");
    crate::atomic_file::write(path, &bytes)
        .map_err(|error| format!("write next prompt usage {}: {error}", path.display()))
}

/// Records one call in the store at `path`.
///
/// # Errors
/// See [`load`] and [`save`].
pub(crate) fn record(
    path: &Path,
    usage: Option<&serde_json::Value>,
    model: &str,
) -> Result<(), String> {
    let mut total = load(path)?;
    total.add(usage, local_today(), model);
    save(path, &total)
}
