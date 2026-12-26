//! One test per rule of `TypeAhead` (ADR-047), ported from the Electron
//! `type-ahead.test.ts`.

use super::*;

fn type_all(ta: &mut TypeAhead, keys: &[&str]) -> Vec<Write> {
    keys.iter().flat_map(|k| ta.feed(k, &[])).collect()
}

fn k(data: &str) -> Write {
    Write::Key(data.to_owned())
}

fn text(data: &str) -> Write {
    Write::Text(data.to_owned())
}

fn names() -> Vec<NameCommand> {
    vec![NameCommand { name: "compact".into(), command: "/compact".into() }]
}

#[test]
fn holds_typed_text_and_sends_nothing() {
    let mut ta = TypeAhead::default();
    assert!(type_all(&mut ta, &["h", "i", " ", "你好"]).is_empty());
    assert_eq!(ta.text(), "hi 你好");
}

#[test]
fn enter_submits_the_whole_text() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["f", "i", "x"]);
    assert_eq!(ta.feed("\r", &[]), [Write::Submit("fix".into())]);
    assert_eq!(ta.text(), "");
}

#[test]
fn enter_passes_when_nothing_is_held() {
    assert_eq!(TypeAhead::default().feed("\r", &[]), [k("\r")]);
}

#[test]
fn shift_enter_adds_a_line() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["a", "\n", "b"]);
    assert_eq!(ta.text(), "a\nb");
}

#[test]
fn backspace_removes_one_character_outside_the_bmp_too() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["a", "😀", "\x7f"]);
    assert_eq!(ta.text(), "a");
}

#[test]
fn edit_keys_go_to_the_agent_when_nothing_is_held() {
    for key in ["\x7f", "\x08", "\x03", "\x15", "\x17", "\n"] {
        assert_eq!(TypeAhead::default().feed(key, &[]), [k(key)]);
    }
}

#[test]
fn ctrl_c_clears_without_sending() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["a", "b"]);
    assert!(ta.feed("\x03", &[]).is_empty());
    assert_eq!(ta.text(), "");
}

#[test]
fn ctrl_u_clears_the_current_line_only() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["one", "\n", "two"]);
    ta.feed("\x15", &[]);
    assert_eq!(ta.text(), "one\n");
}

#[test]
fn ctrl_w_deletes_the_last_word_and_the_spaces_after_it() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["foo bar  "]);
    ta.feed("\x17", &[]);
    assert_eq!(ta.text(), "foo ");
}

#[test]
fn a_paste_joins_with_its_line_breaks_as_newlines() {
    let mut ta = TypeAhead::default();
    ta.feed("x", &[]);
    assert!(ta.feed("\x1b[200~a\r\nb\x1b[201~", &[]).is_empty());
    assert_eq!(ta.text(), "xa\nb");
}

#[test]
fn terminal_replies_and_mouse_reports_pass_untouched() {
    let mut ta = TypeAhead::default();
    ta.feed("ab", &[]);
    for reply in ["\x1b[I", "\x1b[O", "\x1b[?1;2c", "\x1b[<64;3;4M", "\x1b[<0;10;5M", "\x1b[<0;10;5m", "\x1b[M !!"] {
        assert_eq!(ta.feed(reply, &[]), [k(reply)], "{reply:?}");
    }
    assert_eq!(ta.text(), "ab");
}

#[test]
fn arrows_and_tab_flush_first_then_pass() {
    let mut ta = TypeAhead::default();
    ta.feed("ab", &[]);
    assert_eq!(ta.feed("\x1b[D", &[]), [text("ab"), k("\x1b[D")]);
    assert_eq!(ta.feed("\t", &[]), [k("\t")]);
    assert_eq!(ta.text(), "");
}

#[test]
fn esc_passes_and_keeps_the_text_and_a_second_esc_clears_it() {
    let mut ta = TypeAhead::default();
    ta.feed("ab", &[]);
    assert_eq!(ta.feed("\x1b", &[]), [k("\x1b")]);
    assert_eq!(ta.text(), "ab");
    assert!(ta.feed("\x1b", &[]).is_empty());
    assert_eq!(ta.text(), "");
}

#[test]
fn esc_a_letter_esc_does_not_clear() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["a", "\x1b", "b", "\x1b"]);
    assert_eq!(ta.text(), "ab");
}

#[test]
fn slash_bang_and_hash_at_the_start_go_live_until_enter() {
    for first in ["/", "!", "#"] {
        let mut ta = TypeAhead::default();
        assert_eq!(type_all(&mut ta, &[first, "x"]), [k(first), k("x")]);
        assert!(ta.is_live());
        assert_eq!(ta.feed("\r", &[]), [k("\r")]);
        assert!(!ta.is_live());
        assert!(ta.feed("y", &[]).is_empty());
    }
}

#[test]
fn ctrl_c_ends_a_live_message() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["/", "x"]);
    assert_eq!(ta.feed("\x03", &[]), [k("\x03")]);
    assert!(ta.feed("a", &[]).is_empty());
}

#[test]
fn a_slash_inside_or_after_typed_out_text_is_plain() {
    let mut ta = TypeAhead::default();
    assert!(type_all(&mut ta, &["a", "/", "b"]).is_empty());
    assert_eq!(ta.text(), "a/b");
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["a", "\t"]);
    assert!(ta.feed("/", &[]).is_empty());
    assert_eq!(ta.text(), "/");
}

#[test]
fn at_flushes_and_goes_live_for_the_file_picker() {
    let mut ta = TypeAhead::default();
    ta.feed("look at ", &[]);
    assert_eq!(ta.feed("@", &[]), [text("look at "), k("@")]);
    assert_eq!(ta.feed("s", &[]), [k("s")]);
    let mut ta = TypeAhead::default();
    assert_eq!(ta.feed("see @src", &[]), [text("see "), k("@src")]);
}

#[test]
fn a_name_command_at_the_start_types_out_and_goes_live() {
    let mut ta = TypeAhead::default();
    let out: Vec<Write> = ["compact", ":"].iter().flat_map(|key| ta.feed(key, &names())).collect();
    assert_eq!(out, [text("/compact")]);
    assert!(ta.is_live());
}

#[test]
fn a_name_command_after_a_space_expands_inside_the_text() {
    let mut ta = TypeAhead::default();
    let out: Vec<Write> = ["then compact", ":"].iter().flat_map(|key| ta.feed(key, &names())).collect();
    assert!(out.is_empty());
    assert_eq!(ta.text(), "then /compact");
}

#[test]
fn an_unknown_name_keeps_the_colon() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["note", ":"]);
    assert_eq!(ta.text(), "note:");
}

#[test]
fn insert_adds_pasted_text_unless_live() {
    let mut ta = TypeAhead::default();
    assert!(ta.insert("a\r\nb"));
    assert_eq!(ta.text(), "a\nb");
    let mut live = TypeAhead::default();
    live.feed("/", &[]);
    assert!(!live.insert("x"));
}

#[test]
fn restore_puts_failed_text_first_and_ends_a_live_message() {
    let mut ta = TypeAhead::default();
    ta.feed("new", &[]);
    ta.restore("old ");
    assert_eq!(ta.text(), "old new");
    let mut ta = TypeAhead::default();
    ta.feed("/", &[]);
    ta.restore("hello");
    assert!(!ta.is_live());
    assert_eq!(ta.feed("\r", &[]), [Write::Submit("hello".into())]);
}

#[test]
fn starts_from_saved_text() {
    assert_eq!(TypeAhead::with_text("kept".into()).text(), "kept");
}

#[test]
fn long_paste_counts_lines_without_trailing_empty_ones() {
    assert!(!is_long_paste("a\nb\nc"));
    assert!(!is_long_paste("a\nb\nc\n\n\n"));
    assert!(is_long_paste("a\r\nb\r\nc\r\nd"));
    assert_eq!(pasted_line_count("a\rb\n\nc\n"), 4);
    assert_eq!(pasted_line_count(""), 0);
}

#[test]
fn held_text_goes_before_a_long_paste_and_a_later_slash_is_plain() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["f", "i", "x", " "]);
    assert_eq!(ta.before_immediate_paste(), [text("fix ")]);
    assert!(ta.feed("/", &[]).is_empty());
    assert_eq!(ta.text(), "/");
    let mut ta = TypeAhead::default();
    assert!(ta.before_immediate_paste().is_empty());
    assert!(ta.feed("!", &[]).is_empty());
    assert_eq!(ta.feed("\r", &[]), [Write::Submit("!".into())]);
}

#[test]
fn esc_paste_esc_sends_the_second_esc() {
    let mut ta = TypeAhead::default();
    type_all(&mut ta, &["h", "i"]);
    assert_eq!(ta.feed("\x1b", &[]), [k("\x1b")]);
    ta.before_immediate_paste();
    assert_eq!(ta.feed("\x1b", &[]), [k("\x1b")]);
}

fn rows(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

fn rule() -> String {
    "─".repeat(100)
}

#[test]
fn claude_idle_or_working_with_its_footer_is_ready() {
    let input = rows(&[&"─".repeat(40), "❯", &"─".repeat(40), "  ⏵⏵ auto mode on (shift+tab to cycle)"]);
    assert!(agent_prompt_ready(&input, 1, false));
    let mut working = rows(&["✻ Cogitating… (5s · ↓ 24 tokens)"]);
    working.extend(input);
    assert!(agent_prompt_ready(&working, 2, false));
}

#[test]
fn the_input_box_alone_is_enough_even_fullscreen() {
    let r = rule();
    let full = rows(&[" ▐▛███▛█   Claude Code v2.1.322", "", "✶ Bloviating… ", "", &r, "❯ next q", &r, "", "  ⏸ manual mode on"]);
    assert!(agent_prompt_ready(&full, 5, false));
    assert!(agent_prompt_ready(&full, 5, true));
    let multi = rows(&[&r, "❯ first line", "  second line", "  third", &r]);
    assert!(agent_prompt_ready(&multi, 2, false));
    assert!(agent_prompt_ready(&multi, 3, false));
    let blank = rows(&[&r, "❯ first paragraph", "", "  second paragraph", &r]);
    assert!(agent_prompt_ready(&blank, 3, true));
}

#[test]
fn editors_fzf_shells_and_old_footers_are_not_ready() {
    let r = rule();
    assert!(!agent_prompt_ready(&rows(&["notes", "about 40% context left", "? for shortcuts", "~"]), 0, true));
    assert!(!agent_prompt_ready(&rows(&[&r, "> query", &r, "  12/300"]), 1, true));
    let input = rows(&[&"─".repeat(40), "❯", &"─".repeat(40), "  ⏵⏵ auto mode on (shift+tab to cycle)", "PS C:/work> "]);
    assert!(!agent_prompt_ready(&input, 4, false));
    assert!(!agent_prompt_ready(&rows(&["~/projects/example on main", "❯ ", ""]), 1, false));
    assert!(!agent_prompt_ready(&rows(&[&r, "❯ ", ""]), 1, false));
    assert!(!agent_prompt_ready(&rows(&["PS C:/> "]), 0, false));
}

#[test]
fn codex_is_ready_from_its_placeholder_and_footer() {
    assert!(agent_prompt_ready(&rows(&["› Ask Codex to do anything", "  ? for shortcuts"]), 0, false));
}

#[test]
fn an_approval_prompt_is_never_prompt_text() {
    let approval = rows(&[
        "│ Do you want to proceed?                      │",
        "│ ❯ 1. Yes                                     │",
        "│   2. No, and tell Claude what to do (esc)    │",
        "  ? for shortcuts",
    ]);
    assert!(!agent_prompt_ready(&approval, 1, false));
}

#[test]
fn a_choice_with_the_pointer_on_an_unnumbered_row_is_never_prompt_text() {
    // Claude Code's question prompt with the pointer moved to "Chat about
    // this": no `❯ 1.` row, yet a digit must still pick an option.
    let r = rule();
    let question = rows(&[
        &r,
        " ☐ Colour ",
        "Which colour do you prefer?",
        "  1. Red (Recommended)",
        "     Choose red.",
        "  2. Blue",
        "     Choose blue.",
        "  3. Type something.",
        &r,
        "❯ 4. Chat about this",
        "Enter to select · ↑/↓ to navigate · Esc to cancel",
    ]);
    assert!(!agent_prompt_ready(&question, 9, false));
    let unnumbered = rows(&[
        &r,
        " ☐ Layout ",
        "Which layout should the settings page use?",
        "  1. Two columns",
        "  2. Tabs",
        &r,
        "❯ Chat about this",
        "Enter to select · ↑/↓ to navigate · Esc to cancel",
    ]);
    assert!(choice_prompt(&unnumbered), "the full reader sees the prompt");
}
