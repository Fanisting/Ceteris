//! Agent usage snapshot (`agent-usage-snapshot`, Electron `M:agent-usage.ts`):
//! the model and effort a Claude Code or Codex tab last reported, context
//! use, and Codex's 5 hour and weekly limits, read from the agent's own
//! transcript of the tab's session id.
//!
//! - Claude Code: `<CLAUDE_CONFIG_DIR>/projects/<cwd with every non letter or
//!   digit as "->/<id>.jsonl`; assistant entries carry `message.model` and
//!   `message.usage` (context = input + cache tokens).
//! - Codex: `<CODEX_HOME>/sessions/Y/M/D/rollout-*-<id>.jsonl`;
//!   `turn_context` carries model and effort, `event_msg` `token_count`
//!   carries context and `rate_limits` (`primary`, `secondary`).
//!
//! Only the file of a known session id is read (never the newest file of a
//! folder: that can be another tab's). Only the tail is read. Read only,
//! blocking; call from the background executor.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use super::agent_model::ModelAgent;
use super::agent_skills::Dirs;

/// Enough tail for the last turns of a long conversation.
const TAIL_BYTES: u64 = 2 * 1024 * 1024;
/// Day folders of Codex sessions searched, newest first.
const CODEX_DAYS: usize = 14;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Window {
    pub used_percent: f64,
    /// Unix seconds, when known.
    pub resets_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Usage {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub context_tokens: Option<u64>,
    pub window_tokens: Option<u64>,
    pub five_hour: Option<Window>,
    pub weekly: Option<Window>,
}

pub(crate) fn claude_transcript(dirs: &Dirs, cwd: &Path, id: &str) -> PathBuf {
    let slug: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    dirs.claude.join("projects").join(slug).join(format!("{id}.jsonl"))
}

/// The Codex rollout file of session `id` in the newest day folders.
pub(crate) fn codex_transcript(dirs: &Dirs, id: &str) -> Option<PathBuf> {
    let root = dirs.codex.join("sessions");
    let sorted = |dir: &Path| -> Vec<PathBuf> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        entries.sort();
        entries.reverse();
        entries
    };
    let days = sorted(&root)
        .into_iter()
        .flat_map(|year| sorted(&year))
        .flat_map(|month| sorted(&month))
        .take(CODEX_DAYS);
    let suffix = format!("{id}.jsonl");
    days.flat_map(|day| sorted(&day))
        .find(|file| file.file_name().is_some_and(|name| name.to_string_lossy().ends_with(&suffix)))
}

fn tail_lines(path: &Path) -> std::io::Result<Vec<String>> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let start = len.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    if start > 0 && !lines.is_empty() {
        // The first line was cut by the seek.
        lines.remove(0);
    }
    Ok(lines)
}

fn feed_claude(usage: &mut Usage, entry: &serde_json::Value) {
    if entry.get("isSidechain").and_then(serde_json::Value::as_bool) == Some(true) {
        return;
    }
    // After a compaction the last answer's count is out of date; the boundary
    // entry carries the new size.
    if entry.get("subtype").and_then(serde_json::Value::as_str) == Some("compact_boundary") {
        usage.context_tokens = entry
            .get("compactMetadata")
            .and_then(|meta| meta.get("postTokens"))
            .and_then(serde_json::Value::as_u64);
        return;
    }
    if entry.get("type").and_then(serde_json::Value::as_str) != Some("assistant") {
        return;
    }
    let Some(message) = entry.get("message") else { return };
    if let Some(model) = message.get("model").and_then(serde_json::Value::as_str)
        && model != "<synthetic>"
    {
        usage.model = Some(model.to_owned());
    }
    if let Some(tokens) = message.get("usage") {
        let total: u64 = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"]
            .iter()
            .filter_map(|key| tokens.get(key).and_then(serde_json::Value::as_u64))
            .sum();
        if total > 0 {
            usage.context_tokens = Some(total);
        }
    }
}

fn feed_codex(usage: &mut Usage, entry: &serde_json::Value) {
    let Some(payload) = entry.get("payload") else { return };
    let text = |value: &serde_json::Value, key: &str| {
        value.get(key).and_then(serde_json::Value::as_str).map(str::to_owned)
    };
    match entry.get("type").and_then(serde_json::Value::as_str) {
        Some("turn_context") => {
            usage.model = text(payload, "model").or(usage.model.take());
            usage.effort = text(payload, "effort")
                .or_else(|| text(payload, "reasoning_effort"))
                .or(usage.effort.take());
        },
        Some("event_msg")
            if payload.get("type").and_then(serde_json::Value::as_str) == Some("token_count") =>
        {
            let info = payload.get("info");
            if let Some(total) = info
                .and_then(|info| info.get("last_token_usage"))
                .and_then(|last| last.get("total_tokens"))
                .and_then(serde_json::Value::as_u64)
            {
                usage.context_tokens = Some(total);
            }
            if let Some(window) = info
                .and_then(|info| info.get("model_context_window"))
                .and_then(serde_json::Value::as_u64)
            {
                usage.window_tokens = Some(window);
            }
            let Some(limits) = payload.get("rate_limits") else { return };
            for (key, default_minutes) in [("primary", 300), ("secondary", 10_080)] {
                let Some(window) = limits.get(key) else { continue };
                let Some(used) = window.get("used_percent").and_then(serde_json::Value::as_f64)
                else {
                    continue;
                };
                let resets_at = window.get("resets_at").and_then(serde_json::Value::as_i64);
                let minutes = window
                    .get("window_minutes")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(default_minutes);
                let value = Some(Window { used_percent: used, resets_at });
                if minutes <= 24 * 60 {
                    usage.five_hour = value;
                } else {
                    usage.weekly = value;
                }
            }
        },
        _ => {},
    }
}

/// Usage from transcript lines (oldest first); bad lines are skipped.
pub(crate) fn from_lines(agent: ModelAgent, lines: &[String]) -> Usage {
    let mut usage = Usage::default();
    for line in lines {
        let Ok(entry) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        match agent {
            ModelAgent::Claude => feed_claude(&mut usage, &entry),
            ModelAgent::Codex => feed_codex(&mut usage, &entry),
        }
    }
    usage
}

/// The snapshot of session `id`; `Ok(None)` when its transcript is not
/// written yet.
///
/// # Errors
/// The transcript exists but cannot be read.
pub(crate) fn read(
    agent: ModelAgent,
    cwd: &Path,
    id: &str,
    dirs: &Dirs,
) -> std::io::Result<Option<Usage>> {
    let path = match agent {
        ModelAgent::Claude => Some(claude_transcript(dirs, cwd, id)),
        ModelAgent::Codex => codex_transcript(dirs, id),
    };
    let Some(path) = path.filter(|path| path.is_file()) else { return Ok(None) };
    Ok(Some(from_lines(agent, &tail_lines(&path)?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn claude_reads_the_last_model_and_context() {
        let usage = from_lines(
            ModelAgent::Claude,
            &lines(concat!(
                r#"{"type":"assistant","message":{"model":"claude-opus-5-5","usage":{"input_tokens":10,"cache_read_input_tokens":90}}}"#,
                "\n",
                r#"{"type":"assistant","isSidechain":true,"message":{"model":"claude-haiku-5-5"}}"#,
                "\n",
                "not json\n",
                r#"{"type":"assistant","message":{"model":"<synthetic>"}}"#,
                "\n",
            )),
        );
        assert_eq!(usage.model.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(usage.context_tokens, Some(100));
    }

    #[test]
    fn a_compaction_replaces_the_context_of_the_last_answer() {
        let usage = from_lines(
            ModelAgent::Claude,
            &lines(concat!(
                r#"{"type":"assistant","message":{"model":"m","usage":{"input_tokens":700000}}}"#,
                "\n",
                r#"{"type":"system","subtype":"compact_boundary","compactMetadata":{"trigger":"manual","preTokens":700000,"postTokens":20337}}"#,
                "\n",
            )),
        );
        assert_eq!(usage.context_tokens, Some(20_337));
    }

    #[test]
    fn codex_reads_turn_context_tokens_and_limits() {
        let usage = from_lines(
            ModelAgent::Codex,
            &lines(concat!(
                r#"{"type":"turn_context","payload":{"model":"gpt-6.1-sol","effort":"high"}}"#,
                "\n",
                r#"{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"total_tokens":5000},"model_context_window":272000},"rate_limits":{"primary":{"used_percent":12.5,"window_minutes":300,"resets_at":1700000000},"secondary":{"used_percent":40.0,"window_minutes":10080}}}}"#,
                "\n",
            )),
        );
        assert_eq!(usage.model.as_deref(), Some("gpt-6.1-sol"));
        assert_eq!(usage.effort.as_deref(), Some("high"));
        assert_eq!((usage.context_tokens, usage.window_tokens), (Some(5000), Some(272_000)));
        assert_eq!(
            usage.five_hour,
            Some(Window { used_percent: 12.5, resets_at: Some(1_700_000_000) })
        );
        assert_eq!(usage.weekly.map(|w| w.used_percent), Some(40.0));
    }

    #[test]
    fn transcripts_are_found_by_session_id_only() {
        let root = std::env::temp_dir().join(format!("ceteris-usage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs =
            Dirs { home: root.clone(), claude: root.join("claude"), codex: root.join("codex") };
        let id = "0b7c1d2e-1111-2222-3333-444455556666";
        let day = root.join("codex/sessions/2026/11/27");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(
            day.join(format!("rollout-2026-11-27T10-00-00-{id}.jsonl")),
            r#"{"type":"turn_context","payload":{"model":"m"}}"#,
        )
        .unwrap();
        std::fs::write(
            day.join("rollout-2026-11-27T11-00-00-ffffffff-0000-0000-0000-000000000000.jsonl"),
            "",
        )
        .unwrap();
        let usage = read(ModelAgent::Codex, Path::new("C:\\a"), id, &dirs).unwrap().unwrap();
        assert_eq!(usage.model.as_deref(), Some("m"));
        assert!(read(ModelAgent::Claude, Path::new("C:\\a"), id, &dirs).unwrap().is_none());
        let transcript = claude_transcript(&dirs, Path::new("C:\\work\\a b"), id);
        assert!(transcript.ends_with(Path::new("C--work-a-b").join(format!("{id}.jsonl"))));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
