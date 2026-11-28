//! Click counts of the new tab page buttons, and which buttons count as
//! frequent. Port of the Electron `src/shared/template-usage.ts` and
//! `src/main/template-usage.ts` (ADR-034); same `template-usage.json` file.
//!
//! Key design:
//! - Key is the template id, or `shell:<shellId>` for a detected shell.
//! - Frequent: 3+ clicks within the last 30 days, top 3 by count; the first
//!   is the favourite (star). The page never reorders buttons by this, it
//!   only animates them, so muscle memory holds.
//! - At most 64 entries; the oldest written entries fall off first.
//!
//! Do not decide visibility here; the caller passes the keys on screen.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub(crate) const FILE_NAME: &str = "template-usage.json";
pub(crate) const MAX_ENTRIES: usize = 64;
pub(crate) const FREQUENT_MIN_COUNT: u32 = 3;
pub(crate) const FREQUENT_WINDOW_MS: u64 = 30 * 24 * 60 * 60 * 1000;
pub(crate) const FREQUENT_MAX: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrequentTier {
    Favorite,
    Frequent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageEntry {
    pub key: String,
    pub count: u32,
    pub last_used_at: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TemplateUsage {
    pub entries: Vec<UsageEntry>,
}

impl TemplateUsage {
    /// Keeps the valid entries of an untrusted file; anything else is empty.
    pub(crate) fn parse(text: &str) -> Self {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return Self::default();
        };
        let mut seen = std::collections::HashSet::new();
        let mut entries: Vec<UsageEntry> = value
            .get("entries")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|raw| serde_json::from_value::<UsageEntry>(raw.clone()).ok())
            .filter(|e| !e.key.is_empty() && e.count >= 1 && seen.insert(e.key.clone()))
            .collect();
        if entries.len() > MAX_ENTRIES {
            entries.drain(..entries.len() - MAX_ENTRIES);
        }
        Self { entries }
    }

    pub(crate) fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FILE_NAME)).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    /// # Errors
    /// The write error with the file path.
    pub(crate) fn save(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join(FILE_NAME);
        let text = serde_json::to_string_pretty(&serde_json::json!({
            "version": 1,
            "entries": self.entries,
        }))
        .expect("usage serializes");
        crate::atomic_file::write(&path, text.as_bytes())
            .map_err(|error| format!("cannot save {}: {error}", path.display()))
    }

    /// Counts one click on `key` at `now_ms`.
    pub(crate) fn record(&mut self, key: &str, now_ms: u64) {
        let count = self.entries.iter().find(|e| e.key == key).map_or(0, |e| e.count);
        self.entries.retain(|e| e.key != key);
        self.entries.push(UsageEntry {
            key: key.to_owned(),
            count: count + 1,
            last_used_at: now_ms,
        });
        if self.entries.len() > MAX_ENTRIES {
            self.entries.drain(..self.entries.len() - MAX_ENTRIES);
        }
    }

    /// Frequent buttons among `visible` keys.
    pub(crate) fn frequent(
        &self,
        visible: &[String],
        now_ms: u64,
    ) -> HashMap<String, FrequentTier> {
        let mut ranked: Vec<&UsageEntry> = self
            .entries
            .iter()
            .filter(|e| {
                visible.contains(&e.key)
                    && e.count >= FREQUENT_MIN_COUNT
                    && now_ms.saturating_sub(e.last_used_at) <= FREQUENT_WINDOW_MS
            })
            .collect();
        ranked.sort_by(|a, b| b.count.cmp(&a.count).then(b.last_used_at.cmp(&a.last_used_at)));
        ranked
            .into_iter()
            .take(FREQUENT_MAX)
            .enumerate()
            .map(|(i, e)| {
                (
                    e.key.clone(),
                    if i == 0 { FrequentTier::Favorite } else { FrequentTier::Frequent },
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 60 * 60 * 1000;

    #[test]
    fn three_recent_clicks_make_a_button_frequent_and_the_top_one_favourite() {
        let mut usage = TemplateUsage::default();
        let now = 100 * DAY;
        for _ in 0..4 {
            usage.record("codex", now);
        }
        for _ in 0..3 {
            usage.record("claude-code", now);
        }
        usage.record("shell", now);
        let visible: Vec<String> = ["codex", "claude-code", "shell"].map(String::from).to_vec();
        let tiers = usage.frequent(&visible, now);
        assert_eq!(tiers.get("codex"), Some(&FrequentTier::Favorite));
        assert_eq!(tiers.get("claude-code"), Some(&FrequentTier::Frequent));
        assert_eq!(tiers.get("shell"), None, "one click is not frequent");
        assert!(usage.frequent(&visible, now + 31 * DAY).is_empty(), "old clicks expire");
        assert!(usage.frequent(&["shell".into()], now).is_empty(), "hidden keys never rank");
    }

    #[test]
    fn the_store_is_capped_and_sanitized() {
        let mut usage = TemplateUsage::default();
        for i in 0..70 {
            usage.record(&format!("t{i}"), i);
        }
        assert_eq!(usage.entries.len(), MAX_ENTRIES);
        assert_eq!(usage.entries[0].key, "t6");
        let parsed = TemplateUsage::parse(
            r#"{"version":1,"entries":[{"key":"a","count":2,"lastUsedAt":1},
              {"key":"a","count":5,"lastUsedAt":1},{"key":"","count":1,"lastUsedAt":1},
              {"key":"b","count":0,"lastUsedAt":1},{"key":"c"}]}"#,
        );
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(TemplateUsage::parse("junk"), TemplateUsage::default());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut usage = TemplateUsage::default();
        usage.record("codex", 5);
        usage.save(dir.path()).unwrap();
        assert_eq!(TemplateUsage::load(dir.path()), usage);
    }
}
