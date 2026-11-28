use super::*;

fn turn(answer: &str) -> PushTurn {
    PushTurn {
        agent: "Claude Code".into(),
        tab: String::new(),
        folder: "webapp".into(),
        user_name: "Ana".into(),
        minutes: 0.2,
        sticker: 6,
        answer: answer.into(),
    }
}

#[test]
fn prompt_states_language_twice_and_the_honesty_rule_per_mode() {
    let blind = system_prompt(NoticeVoice::Mascot, false, 1, false);
    assert!(
        blind.starts_with("Language: English only.")
            && blind.ends_with("(you may leave a name as it is).")
    );
    assert!(blind.contains("Never say done"));
    assert!(blind.contains("title at most 32 characters, body at most 110"));
    let with_answer = system_prompt(NoticeVoice::Mascot, true, 1, true);
    assert!(
        with_answer.contains("Simplified Chinese") && with_answer.contains("name the real result")
    );
    assert!(with_answer.contains("title at most 14 characters"));
}

#[test]
fn sticker_voice_gets_the_count_from_ceteris() {
    let prompt = system_prompt(NoticeVoice::Stickers, false, 7, true);
    assert!(prompt.contains("sticker number 7;") && !prompt.contains("{sticker}"));
}

#[test]
fn user_message_lists_the_facts_and_marks_missing_ones() {
    let message = user_message(&turn(""));
    assert!(message.contains("Tab name: (none)") && message.contains("Turn length: 1 minutes"));
    assert!(message.ends_with("The answer text is not shared."));
    assert!(user_message(&turn("42 tests pass")).ends_with("screen:\n42 tests pass"));
}

#[test]
fn answer_tail_drops_chrome_and_keeps_the_end() {
    let screen = "● All 42 tests pass.\n────────\n❯ \n│ │\n\n  Want me to commit?   ";
    assert_eq!(answer_tail(screen), "● All 42 tests pass.\n❯\n  Want me to commit?");
    let long = "x".repeat(ANSWER_TAIL_CHARS + 50);
    assert_eq!(answer_tail(&long).chars().count(), ANSWER_TAIL_CHARS);
}

#[test]
fn reply_parsing_accepts_fences_and_cleans_dashes_and_length() {
    let raw = "```json\n{\"title\": \"Ana — done!\", \"body\": \"Tests pass - commit?\"}\n```";
    assert_eq!(parse_reply(raw, false), Some(("Ana, done!".into(), "Tests pass, commit?".into())));
    let long = format!("{{\"title\": \"{}\", \"body\": \"ok\"}}", "t".repeat(80));
    let (title, _) = parse_reply(&long, false).unwrap();
    assert_eq!(title.chars().count(), 48);
    assert!(title.ends_with('…'));
    assert_eq!(parse_reply("no json here", false), None);
    assert_eq!(parse_reply("{\"title\": \"\", \"body\": \"x\"}", false), None);
    assert_eq!(parse_reply("{\"title\": 3, \"body\": \"x\"}", true), None);
}
