use super::frequent::{prompt_from_history_line, top_frequent_prompts};
use super::usage::{OTHER_MODELS, Usage, daily_chart, load, save};
use super::*;
use crate::ai_providers::{AiProvider, ProviderKind};
use chrono::NaiveDate;
use serde_json::json;

#[test]
fn clean_suggestion_keeps_first_line_and_drops_marks_and_quotes() {
    assert_eq!(clean_suggestion("> \"run the tests\"\nwhy"), Some("run the tests".into()));
    assert_eq!(clean_suggestion("❯ commit it"), Some("commit it".into()));
    assert_eq!(clean_suggestion("  “提交吧”  "), Some("提交吧".into()));
}

#[test]
fn clean_suggestion_refuses_none_empty_and_long_replies() {
    assert_eq!(clean_suggestion("NONE"), None);
    assert_eq!(clean_suggestion("none."), None);
    assert_eq!(clean_suggestion("   "), None);
    assert_eq!(clean_suggestion(&"x".repeat(161)), None);
    assert_eq!(clean_suggestion(&"x".repeat(160)).map(|s| s.len()), Some(160));
}

#[test]
fn detect_agent_prefers_program_then_codex_then_claude_screen() {
    assert_eq!(detect_agent(Some("claude"), ""), Some(SuggestAgent::Claude));
    assert_eq!(detect_agent(Some("codex"), ""), Some(SuggestAgent::Codex));
    assert_eq!(detect_agent(None, "? for shortcuts\n100% context left"), Some(SuggestAgent::Codex));
    assert_eq!(detect_agent(None, "  ? for shortcuts"), Some(SuggestAgent::Claude));
    assert_eq!(detect_agent(Some("pi"), "PS C:\\> "), None);
    assert_eq!(detect_agent(None, "transcript of my talk"), None);
}

#[test]
fn system_prompt_lists_habits_only_when_there_are_some() {
    assert_eq!(system_prompt(&[]), SYSTEM);
    let text = system_prompt(&[FrequentPrompt { text: "commit".into(), count: 4 }]);
    assert!(text.contains("- commit (4 times)"));
    assert!(text.contains("word for word"));
}

#[test]
fn screen_tail_keeps_the_last_characters() {
    let screen = format!("{}{}", "a".repeat(10), "é".repeat(MAX_SCREEN_CHARS));
    assert_eq!(screen_tail(&screen).chars().count(), MAX_SCREEN_CHARS);
    assert!(screen_tail(&screen).starts_with('é'));
    assert_eq!(screen_tail("short"), "short");
}

#[test]
fn focus_reports_are_not_typing() {
    assert!(is_focus_report(b"\x1b[O"));
    assert!(is_focus_report(b"\x1b[I\x1b[O"));
    assert!(!is_focus_report(b"a"));
    assert!(!is_focus_report(b""));
    assert!(!is_focus_report(b"\x1b[Oa"));
}

#[test]
fn history_lines_read_claude_and_codex_and_skip_broken_lines() {
    assert_eq!(prompt_from_history_line(r#"{"display":"hi"}"#), Some("hi".into()));
    assert_eq!(prompt_from_history_line(r#"{"text":"yo","ts":1}"#), Some("yo".into()));
    assert_eq!(prompt_from_history_line(r#"play":"cut"}"#), None);
    assert_eq!(prompt_from_history_line(r#"{"display":3}"#), None);
}

#[test]
fn frequent_prompts_need_three_uses_and_skip_commands_pastes_and_long_text() {
    let mut prompts: Vec<String> = Vec::new();
    for _ in 0..3 {
        prompts.push("Commit  it".into());
        prompts.push("/exit".into());
        prompts.push("[Pasted text #1 +20 lines]".into());
        prompts.push("x".repeat(101));
        prompts.push("two\nlines".into());
    }
    prompts.push("commit it".into());
    prompts.extend(["run tests".to_owned(), "run tests".to_owned()]);
    let top = top_frequent_prompts(&prompts, 10);
    assert_eq!(top, vec![FrequentPrompt { text: "commit it".into(), count: 4 }]);
}

#[test]
fn frequent_prompts_rank_by_count_then_recency_and_respect_limit() {
    let prompts: Vec<String> =
        ["a", "b", "a", "b", "a", "b", "c", "c", "c"].iter().map(|s| (*s).to_owned()).collect();
    let top = top_frequent_prompts(&prompts, 2);
    assert_eq!(top.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["c", "b"]);
}

#[test]
fn frequent_read_uses_file_tails_and_survives_missing_files() {
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("history.jsonl");
    let lines = "{\"display\":\"go on\"}\n".repeat(3);
    std::fs::write(&claude, lines).unwrap();
    let files = vec![claude, dir.path().join("missing.jsonl")];
    let top = frequent::read(&files);
    assert_eq!(top, vec![FrequentPrompt { text: "go on".into(), count: 3 }]);
}

#[test]
fn usage_adds_priced_and_unpriced_calls_per_day_and_model() {
    let day = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let mut usage = Usage::default();
    usage.add(Some(&json!({"cost": 0.5, "prompt_tokens": 10, "completion_tokens": 2})), day, "m1");
    usage.add(Some(&json!({"prompt_tokens": 4})), day, "m2");
    usage.add(None, day, "m1");
    assert_eq!(usage.calls, 3);
    assert_eq!(usage.unpriced_calls, 2);
    assert_eq!(usage.input_tokens, 14);
    assert_eq!(usage.output_tokens, 2);
    let today = &usage.daily["2026-11-27"];
    assert_eq!(today.calls, 3);
    assert_eq!(today.models["m1"].calls, 2);
    assert!((today.cost_usd - 0.5).abs() < 1e-9);
}

#[test]
fn usage_keeps_only_the_last_thirty_days() {
    let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let mut usage = Usage::default();
    for offset in 0..35 {
        usage.add(None, start + chrono::Duration::days(offset), "m");
    }
    assert_eq!(usage.daily.len(), usage::DAYS_KEPT);
    assert!(!usage.daily.contains_key("2026-01-01"));
    assert_eq!(usage.calls, 35);
}

#[test]
fn daily_chart_folds_extra_models_and_fills_empty_days() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let mut usage = Usage::default();
    for (index, model) in ["a", "b", "c"].iter().enumerate() {
        usage.add(Some(&json!({"cost": 1.0 + index as f64})), today, model);
    }
    let (series, days) = daily_chart(&usage, today, 14, 2);
    assert_eq!(series, vec!["c".to_owned(), "b".to_owned(), OTHER_MODELS.to_owned()]);
    assert_eq!(days.len(), 14);
    assert_eq!(days[0].cost_usd, 0.0);
    assert_eq!(days[13].parts, vec![3.0, 2.0, 1.0]);
}

#[test]
fn usage_store_round_trips_and_reports_damage() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("usage.json");
    assert_eq!(load(&path).unwrap(), Usage::default());
    let mut usage = Usage::default();
    usage.add(None, NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(), "m");
    save(&path, &usage).unwrap();
    assert_eq!(load(&path).unwrap(), usage);
    std::fs::write(&path, "{broken").unwrap();
    assert!(load(&path).unwrap_err().contains("usage.json"));
}

fn provider(base: &str) -> AiProvider {
    let mut provider = AiProvider::preset(ProviderKind::OpenRouter, "or");
    provider.base_url = base.into();
    provider.model = "m".into();
    provider
}

#[test]
fn endpoint_accepts_base_or_full_path_and_refuses_other_schemes() {
    assert_eq!(
        client::endpoint(&provider("https://openrouter.ai/api/v1/")).unwrap(),
        "https://openrouter.ai/api/v1/chat/completions"
    );
    assert_eq!(
        client::endpoint(&provider("http://localhost:11434/v1/chat/completions")).unwrap(),
        "http://localhost:11434/v1/chat/completions"
    );
    assert!(client::endpoint(&provider("ftp://x")).is_err());
}

#[test]
fn body_asks_openrouter_for_price_and_can_drop_reasoning() {
    let ask = client::Ask {
        system: "s",
        user: "u",
        max_tokens: 60,
        temperature: 0.3,
        timeout: std::time::Duration::from_secs(1),
    };
    let body = client::body(&provider("https://openrouter.ai/api/v1"), &ask, true);
    assert_eq!(body["usage"]["include"], true);
    assert_eq!(body["reasoning"]["enabled"], false);
    assert_eq!(body["messages"][1]["content"], "u");
    let local = client::body(&provider("http://localhost:1234/v1"), &ask, false);
    assert!(local.get("usage").is_none() && local.get("reasoning").is_none());
}

#[test]
fn parse_reply_reads_text_and_usage_and_names_empty_replies() {
    let reply = client::parse_reply(
        r#"{"choices":[{"message":{"content":" go "}}],"usage":{"cost":1}}"#,
        "m",
    )
    .unwrap();
    assert_eq!(reply.text, "go");
    assert_eq!(reply.usage, Some(json!({"cost": 1})));
    assert!(client::parse_reply(r#"{"choices":[]}"#, "m").unwrap_err().contains("empty"));
    assert!(client::parse_reply("<html>", "m").is_err());
}
