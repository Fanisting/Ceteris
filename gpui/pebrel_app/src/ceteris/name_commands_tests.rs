use super::*;

fn commands() -> Vec<NameCommand> {
    vec![
        NameCommand { name: "plan".into(), command: "/oh-my-claudecode:plan".into() },
        NameCommand { name: "compact".into(), command: "/compact".into() },
    ]
}

fn type_all(tracker: &mut Tracker, keys: &[&str]) -> String {
    keys.iter().map(|key| tracker.feed(key, &commands())).collect()
}

#[test]
fn name_and_colon_at_input_start_becomes_the_command() {
    let mut tracker = Tracker::default();
    let out = type_all(&mut tracker, &["p", "l", "a", "n", ":"]);
    assert_eq!(out, "plan\x7f\x7f\x7f\x7f/oh-my-claudecode:plan");
}

#[test]
fn names_are_case_insensitive_and_work_after_a_space_or_full_width_colon() {
    let mut tracker = Tracker::default();
    let out = type_all(&mut tracker, &["x", " ", "C", "o", "m", "p", "a", "c", "t", "："]);
    assert!(out.ends_with("\x7f\x7f\x7f\x7f\x7f\x7f\x7f/compact"));
}

#[test]
fn unknown_names_and_mid_word_colons_pass_through() {
    let mut tracker = Tracker::default();
    assert_eq!(type_all(&mut tracker, &["h", "i", ":"]), "hi:");
    let mut tracker = Tracker::default();
    assert_eq!(type_all(&mut tracker, &["x", "p", "l", "a", "n", ":"]), "xplan:");
}

#[test]
fn enter_starts_a_fresh_input_and_backspace_edits_the_line() {
    let mut tracker = Tracker::default();
    type_all(&mut tracker, &["a", "\r"]);
    assert!(type_all(&mut tracker, &["p", "l", "a", "n", "x", "\x7f", ":"]).contains("/oh-my"));
}

#[test]
fn cursor_keys_lose_track_so_the_colon_is_left_alone() {
    let mut tracker = Tracker::default();
    assert_eq!(type_all(&mut tracker, &["\x1b[D", "p", "l", "a", "n", ":"]), "\x1b[Dplan:");
}

#[test]
fn focus_reports_and_lone_escape_do_not_disturb_the_line() {
    let mut tracker = Tracker::default();
    let out = type_all(&mut tracker, &["\x1b", "\x1b[O", "p", "l", "a", "n", "\x1b[I", ":"]);
    assert!(out.ends_with("/oh-my-claudecode:plan"));
}

#[test]
fn pasted_text_counts_and_pasted_breaks_end_the_input_start() {
    let mut tracker = Tracker::default();
    assert!(tracker.feed("\x1b[200~plan\x1b[201~", &commands()).starts_with("\x1b[200~"));
    assert!(tracker.feed(":", &commands()).ends_with("/oh-my-claudecode:plan"));
    let mut tracker = Tracker::default();
    tracker.feed("\x1b[200~a\nplan\x1b[201~", &commands());
    assert_eq!(tracker.feed(":", &commands()), ":");
}

#[test]
fn terminal_replies_are_recognised() {
    for reply in ["\x1b[I", "\x1b[O", "\x1b[?1;2c", "\x1b[12;40R", "\x1b]11;rgb:0/0/0\x07"] {
        assert!(is_terminal_reply(reply), "{reply:?}");
    }
    for typing in ["a", "\x1b[D", "\x1b[;R"] {
        assert!(!is_terminal_reply(typing), "{typing:?}");
    }
}
