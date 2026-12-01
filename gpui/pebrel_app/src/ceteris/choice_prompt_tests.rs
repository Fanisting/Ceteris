//! Screens recorded from Claude Code 2.1.319 to 2.1.322 and Codex, ported from
//! Electron `src/shared/agent-phase.test.ts`.

use super::*;

fn rule() -> String {
    "─".repeat(40)
}

fn join(rows: &[&str]) -> String {
    rows.join("\n")
}

const CLAUDE_APPROVAL: &str = "╭──────────────────────────────────────────────╮
│ Bash command                                 │
│   npm test                                   │
│ Do you want to proceed?                      │
│ ❯ 1. Yes                                     │
│   2. Yes, and don't ask again for npm test   │
│   3. No, and tell Claude what to do (esc)    │
╰──────────────────────────────────────────────╯";

const CODEX_APPROVAL: &str = "Would you like to run the following command?
  $ cargo build
› 1. Yes, proceed (y)
  2. Yes, and don't ask again for this command (a)
  3. No, and tell Codex what to do differently (esc)";

const APPROVAL_2_1_322: &str = " Do you want to create approval-probe.txt?
 ❯ 1. Yes
   2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session;
      Yes, and always allow access to C:\\tmp for this session (shift+tab)
   3. No
 Esc to cancel · Tab to amend";

fn claude_choice() -> String {
    let rule = rule();
    join(&[
        &rule,
        " ☐ Colour ",
        "Which colour do you prefer?",
        "❯ 1. Red (Recommended)",
        "     Choose red.",
        "  2. Blue",
        "     Choose blue.",
        "  3. Type something.",
        &rule,
        "  4. Chat about this",
        "Enter to select · ↑/↓ to navigate · Esc to cancel",
    ])
}

fn paged_q1() -> String {
    let rule = rule();
    join(&[
        &rule,
        "←  ☐ Colour  ☐ Size  ✔ Submit  →",
        "Which colour?",
        "❯ 1. Red",
        "     Red",
        "  2. Blue",
        "     Blue",
        "  3. Type something.",
        &rule,
        "  4. Chat about this",
        "Enter to select · Tab/Arrow keys to navigate · Esc to cancel",
    ])
}

fn paged_q2_back() -> String {
    let rule = rule();
    join(&[
        "←  ☒ Colour  ☒ Size  ✔ Submit  →",
        "Which size?",
        "❯ 1. Small ✔",
        "     Small",
        "  2. Large",
        "     Large",
        "  3. Type something.",
        &rule,
        "  4. Chat about this",
        "Enter to select · Tab/Arrow keys to navigate · Esc to cancel",
    ])
}

fn review() -> String {
    let rule = rule();
    join(&[
        &rule,
        "←  ☒ Colour  ☒ Size  ✔ Submit  →",
        "Review your answers",
        " ● Which colour?",
        "   → Red",
        " ● Which size?",
        "   → Small",
        "Ready to submit your answers?",
        "❯ 1. Submit answers",
        "  2. Cancel",
    ])
}

fn multi() -> String {
    let rule = rule();
    join(&[
        "←  ☒ Fruit  ✔ Submit  →",
        "Which fruits?",
        "  1. [✔] Apple",
        "         Apple",
        "❯ 2. [✔] Pear",
        "         Pear",
        "  3. [ ] Plum",
        "         Plum",
        "  4. [ ] Type something",
        "     Submit",
        &rule,
        "  5. Chat about this",
        "Enter to select · ↑/↓ to navigate · Esc to cancel",
    ])
}

fn preview() -> String {
    let rule = rule();
    join(&[
        &rule,
        " ☐ Layout ",
        "",
        "Which layout should the settings page use?",
        "",
        "❯ 1. Two columns                  ┌────────────────────────┐",
        "  2. Tabs                         │ +------------+-------+ │",
        "  3. One long page                │ | General    | Name: | │",
        "                                  │ | Privacy    | Theme | │",
        "                                  └────────────────────────┘",
        "",
        "                                  Notes: press n to add notes",
        "",
        &rule,
        "  Chat about this",
        "",
        "Enter to select · ↑/↓ to navigate · n to add notes · Esc to cancel",
    ])
}

fn rows(from: usize, to: usize) -> ScreenRows {
    ScreenRows { from, to }
}

#[test]
fn reads_a_one_page_prompt_with_option_descriptions() {
    let p = read_choice_prompt(&claude_choice()).expect("prompt");
    assert_eq!(p.question, "Which colour do you prefer?");
    let summary: Vec<_> = p
        .options
        .iter()
        .map(|o| {
            (o.index, o.label.as_str(), o.description.as_str(), o.pos, o.pointed, o.input, o.rows)
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (1, "Red (Recommended)", "Choose red.", 0, true, ChoiceInput::None, rows(3, 4)),
            (2, "Blue", "Choose blue.", 1, false, ChoiceInput::None, rows(5, 6)),
            (3, "Type something.", "", 2, false, ChoiceInput::Type, rows(7, 7)),
            (4, "Chat about this", "", 3, false, ChoiceInput::Chat, rows(9, 9)),
        ]
    );
    assert_eq!((p.pointer, p.multi_select, p.reviewing), (0, false, false));
    assert!(p.steps.is_empty() && p.review.is_empty());
    assert_eq!(p.region, rows(0, 10));
}

#[test]
fn finds_the_rows_of_the_whole_prompt_from_its_top_rule_to_its_footer() {
    let rule = rule();
    let edit = join(&[
        "Some prose with a list:",
        "1. not an option",
        &rule,
        " Edit file",
        " src/example.ts",
        "╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        "  1 - old",
        "  1 + new",
        "╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        " Do you want to make this edit to example.ts?",
        " ❯ 1. Yes",
        "   2. No",
        " Esc to cancel · Tab to amend",
        "",
    ]);
    assert_eq!(read_choice_prompt(&edit).unwrap().region, rows(2, 12));
    assert_eq!(read_choice_prompt(CLAUDE_APPROVAL).unwrap().region, rows(0, 7));
    assert_eq!(read_choice_prompt(&paged_q2_back()).unwrap().region, rows(0, 9));
    assert_eq!(read_choice_prompt(APPROVAL_2_1_322).unwrap().region, rows(0, 5));
    assert_eq!(read_choice_prompt(&review()).unwrap().region, rows(0, 9));
}

#[test]
fn reads_a_prompt_with_previews_and_numbers_the_chat_row_next() {
    let p = read_choice_prompt(&preview()).unwrap();
    let summary: Vec<_> =
        p.options.iter().map(|o| (o.index, o.label.as_str(), o.input, o.pos, o.rows)).collect();
    assert_eq!(
        summary,
        vec![
            (1, "Two columns", ChoiceInput::None, 0, rows(5, 5)),
            (2, "Tabs", ChoiceInput::None, 1, rows(6, 6)),
            (3, "One long page", ChoiceInput::None, 2, rows(7, 7)),
            (4, "Chat about this", ChoiceInput::Chat, 3, rows(14, 14)),
        ]
    );
    assert!(p.options.iter().all(|o| o.description.is_empty()));
    assert_eq!((p.pointer, p.region), (0, rows(0, 16)));
    let on_chat = preview()
        .replace("  3. One", "❯ 3. One")
        .replace("❯ 1. Two", "  1. Two")
        .replace("  Chat about this", "❯ Chat about this");
    let on_chat = read_choice_prompt(&on_chat).unwrap();
    assert_eq!(on_chat.pointer, 3);
    let pointed: Vec<_> = on_chat.options.iter().filter(|o| o.pointed).map(|o| o.index).collect();
    assert_eq!(pointed, vec![4]);
}

#[test]
fn option_rows_count_blank_rows_and_wrapped_options_take_two() {
    let spaced = claude_choice().replace("\n  2. Blue", "\n\n  2. Blue");
    let p = read_choice_prompt(&spaced).unwrap();
    let got: Vec<_> = p.options.iter().map(|o| o.rows).collect();
    assert_eq!(got, vec![rows(3, 4), rows(6, 7), rows(8, 8), rows(10, 10)]);
    assert_eq!(p.region, rows(0, 11));
    assert_eq!(read_choice_prompt(APPROVAL_2_1_322).unwrap().options[1].rows, rows(2, 3));
}

#[test]
fn reads_approval_prompts_old_and_new() {
    let old = read_choice_prompt(CLAUDE_APPROVAL).unwrap();
    assert_eq!(old.question, "Do you want to proceed?");
    let labels: Vec<_> = old.options.iter().map(|o| (o.label.as_str(), o.input)).collect();
    assert_eq!(
        labels,
        vec![
            ("Yes", ChoiceInput::None),
            ("Yes, and don't ask again for npm test", ChoiceInput::None),
            ("No, and tell Claude what to do (esc)", ChoiceInput::Chat),
        ]
    );
    let now = read_choice_prompt(APPROVAL_2_1_322).unwrap();
    assert_eq!(now.question, "Do you want to create approval-probe.txt?");
    assert_eq!(now.options[2].label, "No");
    assert_eq!(
        now.options[1].description,
        "Yes, and always allow access to C:\\tmp for this session (shift+tab)"
    );
    let codex = read_choice_prompt(CODEX_APPROVAL).unwrap();
    let pointed: Vec<_> = codex.options.iter().map(|o| o.pointed).collect();
    assert_eq!(pointed, vec![true, false, false]);
}

#[test]
fn reads_the_pages_of_a_several_question_prompt() {
    let q1 = read_choice_prompt(&paged_q1()).unwrap();
    assert_eq!(
        q1.steps,
        vec![
            ChoiceStep { label: "Colour".into(), done: false },
            ChoiceStep { label: "Size".into(), done: false },
        ]
    );
    assert_eq!(q1.question, "Which colour?");
    let back = read_choice_prompt(&paged_q2_back()).unwrap();
    assert_eq!(back.steps.iter().map(|s| s.done).collect::<Vec<_>>(), vec![true, true]);
    assert_eq!((back.options[0].label.as_str(), back.options[0].chosen), ("Small", true));
}

#[test]
fn reads_the_review_page_that_submits_them() {
    let p = read_choice_prompt(&review()).unwrap();
    assert_eq!(p.question, "Ready to submit your answers?");
    assert!(p.reviewing);
    assert_eq!(p.review, vec!["● Which colour?", "→ Red", "● Which size?", "→ Small"]);
    let labels: Vec<_> = p.options.iter().map(|o| (o.label.as_str(), o.pointed)).collect();
    assert_eq!(labels, vec![("Submit answers", true), ("Cancel", false)]);
}

#[test]
fn reads_multi_select_boxes_and_counts_the_submit_row_as_a_stop() {
    let p = read_choice_prompt(&multi()).unwrap();
    assert!(p.multi_select);
    let got: Vec<_> =
        p.options.iter().map(|o| (o.label.as_str(), o.checked, o.pos, o.input)).collect();
    assert_eq!(
        got,
        vec![
            ("Apple", Some(true), 0, ChoiceInput::None),
            ("Pear", Some(true), 1, ChoiceInput::None),
            ("Plum", Some(false), 2, ChoiceInput::None),
            ("Type something", Some(false), 3, ChoiceInput::Type),
            ("Chat about this", None, 5, ChoiceInput::Chat),
        ]
    );
    assert_eq!(p.pointer, 1);
    let on_submit = multi()
        .replace("❯ 2.", "  2.")
        .replace("  4. [ ] Type something", "  4. [✔] Kiwi")
        .replace("     Submit", "❯    Submit");
    let on_submit = read_choice_prompt(&on_submit).unwrap();
    assert_eq!(on_submit.pointer, 4);
    let kiwi = &on_submit.options[3];
    assert_eq!(
        (kiwi.label.as_str(), kiwi.checked, kiwi.input),
        ("Kiwi", Some(true), ChoiceInput::Type)
    );
}

#[test]
fn keeps_the_kind_of_a_text_field_that_already_holds_an_answer() {
    let rule = rule();
    let typed = join(&[
        " ☐ Colour ",
        "Which colour?",
        "  1. Red",
        "  2. Blue",
        "❯ 3. Green please",
        &rule,
        "  4. Chat about this",
        "Enter to select · ↑/↓ to navigate · ctrl+g to edit in Notepad · Esc to cancel",
    ]);
    let option = &read_choice_prompt(&typed).unwrap().options[2];
    assert_eq!(
        (option.label.as_str(), option.input, option.pointed),
        ("Green please", ChoiceInput::Type, true)
    );
}

#[test]
fn refuses_rows_that_are_not_a_live_prompt() {
    assert_eq!(read_choice_prompt("● Two options:\n  1. Keep it\n  2. Drop it\n❯"), None);
    assert_eq!(read_choice_prompt("Pick:\n❯ 2. Second\n  3. Third"), None);
    assert_eq!(
        read_choice_prompt("PS C:\\proj> npm install\nadded 12 packages\nPS C:\\proj>"),
        None
    );
}

#[test]
fn takes_the_last_numbered_run_so_prose_above_does_not_count() {
    let screen = format!("● Plan:\n  1. Read the file\n  2. Fix the bug\n{}", claude_choice());
    let labels: Vec<_> =
        read_choice_prompt(&screen).unwrap().options.into_iter().map(|o| o.label).collect();
    assert_eq!(labels, vec!["Red (Recommended)", "Blue", "Type something.", "Chat about this"]);
}

#[test]
fn turns_a_move_into_arrow_keys_and_makes_typed_answers_one_line() {
    assert_eq!(move_keys(1, 1), "");
    assert_eq!(move_keys(0, 2), "\x1b[B\x1b[B");
    assert_eq!(move_keys(3, 2), "\x1b[A");
    assert_eq!(one_line_answer("  two\r\nlines\x07 "), "two lines");
}
