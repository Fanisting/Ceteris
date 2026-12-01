//! Tests of the last answer reader and its transcript lookup (ADR-064).
//! Fixtures are written by hand in the agents' line shapes; no real
//! transcript and no real agent folder is used.

use serde_json::{Value, json};

use super::*;
use crate::ceteris::agent_skills::Dirs;
use crate::ceteris::last_answer_lookup::{self, How};

fn ts(second: u32) -> String {
    format!("2026-11-26T10:00:{second:02}.000Z")
}

fn c_prompt(text: &str) -> Value {
    json!({"type": "user", "message": {"role": "user", "content": text}, "timestamp": ts(0)})
}

fn c_tool_result() -> Value {
    json!({"type": "user", "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}})
}

fn c_assistant(blocks: Value, second: u32) -> Value {
    json!({"type": "assistant", "timestamp": ts(second),
        "message": {"model": "claude-opus-5-5", "role": "assistant", "content": blocks}})
}

fn c_text(text: &str, second: u32) -> Value {
    c_assistant(json!([{"type": "text", "text": text}]), second)
}

fn c_tool() -> Value {
    c_assistant(json!([{"type": "tool_use", "id": "t1", "name": "Bash", "input": {}}]), 1)
}

fn x(kind: &str, payload: Value) -> Value {
    json!({"timestamp": ts(2), "type": kind, "payload": payload})
}

fn x_start() -> Value {
    x("event_msg", json!({"type": "task_started", "turn_id": "t"}))
}

fn x_user() -> Value {
    x("event_msg", json!({"type": "user_message", "message": "question"}))
}

fn x_say(text: &str, phase: Option<&str>) -> Value {
    let mut payload = json!({"type": "message", "role": "assistant",
        "content": [{"type": "output_text", "text": text}]});
    if let Some(phase) = phase {
        payload["phase"] = json!(phase);
    }
    x("response_item", payload)
}

fn x_call() -> Value {
    x("response_item", json!({"type": "function_call", "name": "exec", "call_id": "c"}))
}

fn claude(lines: &[Value]) -> Option<LastAnswer> {
    pick(&claude_events(lines), true)
}

fn codex(lines: &[Value]) -> Option<LastAnswer> {
    pick(&codex_events(lines), true)
}

fn jsonl(lines: &[Value]) -> String {
    lines.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")
}

#[test]
fn claude_joins_the_text_blocks_of_the_final_message() {
    let answer = claude(&[
        c_prompt("explain"),
        c_text("Part one.", 1),
        c_assistant(
            json!([
                {"type": "thinking", "thinking": "hidden"},
                {"type": "text", "text": "Part two."},
                {"type": "text", "text": "| a | b |\n|---|---|\n| 1 | 2 |"}
            ]),
            1,
        ),
    ])
    .expect("an answer");
    assert_eq!(answer.text, "Part one.\n\nPart two.\n\n| a | b |\n|---|---|\n| 1 | 2 |");
    assert!(!answer.earlier_turn && !answer.in_progress && answer.complete);
}

#[test]
fn claude_takes_the_text_after_the_last_tool_call() {
    let answer = claude(&[
        c_prompt("fix it"),
        c_text("Let me look.", 1),
        c_tool(),
        c_tool_result(),
        c_text("Fixed.", 9),
    ])
    .expect("an answer");
    assert_eq!(answer.text, "Fixed.");
    let nine = chrono::DateTime::parse_from_rfc3339(&ts(9)).unwrap().timestamp_millis();
    assert_eq!(answer.at, Some(nine));
}

#[test]
fn while_working_the_newest_text_is_shown_and_marked() {
    let answer = claude(&[c_prompt("fix it"), c_text("Let me look.", 1), c_tool()]).unwrap();
    assert_eq!(answer.text, "Let me look.");
    assert!(answer.in_progress && !answer.earlier_turn);
}

#[test]
fn a_new_prompt_without_text_shows_the_answer_before_it() {
    let answer =
        claude(&[c_prompt("one"), c_text("Answer one.", 1), c_prompt("two"), c_tool()]).unwrap();
    assert_eq!(answer.text, "Answer one.");
    assert!(answer.earlier_turn && !answer.in_progress);
}

#[test]
fn a_half_written_last_line_is_skipped() {
    let text = format!(
        "{}\n{{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"Ha",
        jsonl(&[c_prompt("q"), c_text("Done.", 1)])
    );
    let answer = pick(&claude_events(&parse_lines(&text, false)), true).unwrap();
    assert_eq!(answer.text, "Done.");
}

#[test]
fn no_assistant_text_gives_no_answer() {
    assert_eq!(claude(&[]), None);
    assert_eq!(claude(&[c_prompt("q"), c_tool(), c_tool_result()]), None);
}

#[test]
fn claude_skips_sidechains_synthetic_notes_echoes_and_interrupts() {
    let mut sidechain = c_text("From a subagent", 2);
    sidechain["isSidechain"] = json!(true);
    let mut synthetic = c_text("No response requested.", 3);
    synthetic["message"]["model"] = json!("<synthetic>");
    let mut meta = c_prompt("note");
    meta["isMeta"] = json!(true);
    let answer = claude(&[
        c_prompt("q"),
        c_text("Real answer.", 1),
        sidechain,
        synthetic,
        meta,
        c_prompt("<command-name>/model</command-name>"),
        c_prompt("[Request interrupted by user]"),
    ])
    .unwrap();
    assert_eq!(answer.text, "Real answer.");
    assert!(!answer.earlier_turn);
}

#[test]
fn codex_prefers_final_answer_and_does_not_repeat_event_copies() {
    let answer = codex(&[
        x_start(),
        x_user(),
        x_say("Checking the file.", Some("commentary")),
        x_call(),
        x("response_item", json!({"type": "function_call_output", "call_id": "c"})),
        x_say("The fix is in place.", Some("final_answer")),
        x("event_msg", json!({"type": "item_completed", "item": {"type": "AgentMessage",
            "content": [{"type": "Text", "text": "The fix is in place."}], "phase": "final_answer"}})),
        x("event_msg", json!({"type": "task_complete", "last_agent_message": "The fix is in place."})),
    ])
    .unwrap();
    assert_eq!(answer.text, "The fix is in place.");
    assert!(!answer.earlier_turn && answer.complete);
}

#[test]
fn codex_uses_text_after_the_last_tool_step_without_phases() {
    let answer = codex(&[
        x_start(),
        x_say("Looking.", None),
        x_call(),
        x_say("Part A.", None),
        x_say("Part B.", None),
    ])
    .unwrap();
    assert_eq!(answer.text, "Part A.\n\nPart B.");
}

#[test]
fn codex_reads_older_rollouts_with_agent_message_events_only() {
    let answer = codex(&[
        x_user(),
        x("event_msg", json!({"type": "agent_message", "message": "Working on it."})),
        x_call(),
        x("event_msg", json!({"type": "agent_message", "message": "All done."})),
        x("event_msg", json!({"type": "task_complete", "last_agent_message": "All done."})),
    ])
    .unwrap();
    assert_eq!(answer.text, "All done.");
}

#[test]
fn codex_counts_task_started_and_user_message_of_one_prompt_once() {
    let answer = codex(&[x_start(), x_say("First.", None), x_start(), x_user()]).unwrap();
    assert_eq!(answer.text, "First.");
    assert!(answer.earlier_turn);
    let working = codex(&[x_start(), x_say("Running tests.", None), x_call()]).unwrap();
    assert!(working.in_progress);
}

#[test]
fn the_tail_window_grows_until_it_holds_the_answers_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("t.jsonl");
    let long = "x".repeat(300);
    let mut lines = vec![c_prompt("q")];
    lines.extend((0..40).map(|i| c_text(&format!("{long} {i}"), 1)));
    std::fs::write(&file, jsonl(&lines)).unwrap();
    // A 1 KiB first window sees only the last few texts and no prompt; it grows to the start.
    let answer = read_with(&file, ModelAgent::Claude, 1024, 64 * 1024 * 1024).unwrap().unwrap();
    assert!(answer.complete);
    assert_eq!(answer.text.matches(&long).count(), 40);
    // A window capped below the prompt returns what it read, marked incomplete.
    let cut = read_with(&file, ModelAgent::Claude, 1024, 2048).unwrap().unwrap();
    assert!(!cut.complete && cut.text.matches(&long).count() < 40);
}

#[test]
fn a_missing_file_is_an_error_not_an_empty_answer() {
    let dir = tempfile::tempdir().unwrap();
    assert!(read(&dir.path().join("gone.jsonl"), ModelAgent::Codex).is_err());
}

#[test]
fn cap_cuts_on_a_character_boundary_and_closes_an_open_fence() {
    assert_eq!(cap_text("short", 10), ("short".to_owned(), false));
    let (text, cut) = cap_text("ab中文", 4);
    assert_eq!((text.as_str(), cut), ("ab", true));
    let (fenced, cut) = cap_text("intro\n```rust\nfn main() {}\nmore", 20);
    assert!(cut && fenced.ends_with("\n```"));
}

#[test]
fn the_page_carries_the_notes_and_the_source_in_both_languages() {
    let working = LastAnswer {
        text: "Newest text.".into(),
        at: None,
        earlier_turn: false,
        in_progress: true,
        complete: true,
    };
    let source = PageSource::Transcript {
        file: std::path::PathBuf::from("C:/x/projects/p/abc.jsonl"),
        by_folder: true,
    };
    let en = page(ModelAgent::Claude, Some(&working), &source, UiLanguage::EnUs);
    assert!(en.starts_with("> Claude Code · Last answer\n>\n"));
    assert!(en.contains("still working") && en.contains("newest conversation in its folder"));
    assert!(en.contains("> Source: `abc.jsonl`") && en.ends_with("---\n\nNewest text.\n"));
    let zh = page(ModelAgent::Codex, None, &PageSource::StopHook, UiLanguage::ZhCn);
    assert!(zh.starts_with("> Codex · 上一条回答") && zh.contains("Stop hook"));
    assert!(zh.ends_with("这段对话里还没有回答。\n"));
}

#[test]
fn a_cut_answer_ends_with_a_note() {
    let huge = LastAnswer {
        text: "a".repeat(ANSWER_MAX_BYTES + 10),
        at: None,
        earlier_turn: true,
        in_progress: false,
        complete: true,
    };
    let text = page(ModelAgent::Codex, Some(&huge), &PageSource::StopHook, UiLanguage::EnUs);
    assert!(text.contains("prompt before it") && text.contains("longer than 128 KiB"));
}

#[test]
fn the_page_is_written_whole_into_its_own_folder() {
    let temp = tempfile::tempdir().unwrap();
    let dir = page_dir(temp.path(), 42);
    assert!(dir.ends_with(format!("{}-42", std::process::id())));
    let path = write_page(&dir, "one").unwrap();
    assert_eq!(path.file_name().unwrap(), PAGE_FILE_NAME);
    write_page(&dir, "two").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no side file is left behind");
}

fn dirs(root: &std::path::Path) -> Dirs {
    Dirs { home: root.to_path_buf(), claude: root.join("claude"), codex: root.join("codex") }
}

fn touch(path: &std::path::Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn claude_lookup_by_id_never_falls_back_to_another_file() {
    let root = tempfile::tempdir().unwrap();
    let dirs = dirs(root.path());
    let cwd = std::path::PathBuf::from("C:\\work\\app");
    let slug = last_answer_lookup::claude_slug(&cwd);
    assert_eq!(slug, "C--work-app");
    touch(&dirs.claude.join("projects").join(&slug).join("other.jsonl"), "{}");
    let cwds = vec![cwd.clone()];
    assert_eq!(last_answer_lookup::find(ModelAgent::Claude, &dirs, &cwds, Some("mine")), None);
    // The id in another project folder (the user changed folder first) still counts.
    let moved = dirs.claude.join("projects").join("C--elsewhere").join("mine.jsonl");
    touch(&moved, "{}");
    assert_eq!(
        last_answer_lookup::find(ModelAgent::Claude, &dirs, &cwds, Some("mine")),
        Some((moved, How::Id))
    );
    let newest = last_answer_lookup::find(ModelAgent::Claude, &dirs, &cwds, None).unwrap();
    assert_eq!(newest, (dirs.claude.join("projects").join(&slug).join("other.jsonl"), How::Folder));
}

#[test]
fn codex_lookup_by_id_and_by_the_rollouts_folder() {
    let root = tempfile::tempdir().unwrap();
    let dirs = dirs(root.path());
    let day = dirs.codex.join("sessions").join("2026").join("11").join("26");
    let mine = day.join("rollout-2026-11-26T10-00-00-0199ABCD.jsonl");
    touch(&mine, &x("session_meta", json!({"id": "0199abcd", "cwd": "C:\\work\\app"})).to_string());
    let other = day.join("rollout-2026-11-26T11-00-00-0199ffff.jsonl");
    touch(
        &other,
        &x("session_meta", json!({"id": "0199ffff", "cwd": "C:\\work\\lib"})).to_string(),
    );
    let cwds = vec![std::path::PathBuf::from("c:/work/app/")];
    assert_eq!(
        last_answer_lookup::find(ModelAgent::Codex, &dirs, &cwds, Some("0199abcd")),
        Some((mine.clone(), How::Id))
    );
    assert_eq!(
        last_answer_lookup::find(ModelAgent::Codex, &dirs, &cwds, None),
        Some((mine, How::Folder))
    );
    assert_eq!(last_answer_lookup::find(ModelAgent::Codex, &dirs, &cwds, Some("nope")), None);
}

#[test]
fn forgetting_a_pane_removes_its_page_folder_only() {
    let temp = tempfile::tempdir().unwrap();
    write_page(&page_dir(temp.path(), 1), "one").unwrap();
    write_page(&page_dir(temp.path(), 2), "two").unwrap();
    forget(temp.path(), 1);
    forget(temp.path(), 3);
    assert!(!page_dir(temp.path(), 1).exists());
    assert!(page_dir(temp.path(), 2).join(PAGE_FILE_NAME).is_file());
}
