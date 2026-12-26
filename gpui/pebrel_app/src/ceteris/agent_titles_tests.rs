use super::*;

#[test]
fn fit_title_cuts_at_a_word_with_an_ellipsis() {
    assert_eq!(fit_title("Fix login bug", 24), "Fix login bug");
    assert_eq!(fit_title("Refactor the session restore code", 20), "Refactor the…");
    assert_eq!(fit_title("abcdefghijkl", 8), "abcdefg…");
    assert_eq!(fit_title("修复登录页面的错误提示", 8), "修复登录页面的…");
}

#[test]
fn agent_titles_lose_spinners_and_symbols() {
    assert_eq!(shorten_agent_title("✳ Fix   login", 24), "Fix login");
    assert_eq!(shorten_agent_title("◐ ", 24), "");
}

#[test]
fn agent_tab_label_prefers_ai_title_then_task_then_new_tab() {
    assert_eq!(agent_tab_label(Some("✳ Claude Code"), None, 24, "New Tab"), "New Tab");
    assert_eq!(agent_tab_label(None, None, 24, "新标签"), "新标签");
    assert_eq!(agent_tab_label(Some("◐ Fix login"), None, 24, "New Tab"), "Fix login");
    assert_eq!(agent_tab_label(Some("Fix login"), Some("Login fix"), 24, "N"), "Login fix");
}

#[test]
fn clean_title_drops_prefixes_quotes_and_keep() {
    assert_eq!(clean_title("Title: \"Fix login.\"", 24), Some("Fix login".into()));
    assert_eq!(clean_title("KEEP", 24), None);
    assert_eq!(clean_title("keep.", 24), None);
    assert_eq!(clean_title("  ", 24), None);
    assert_eq!(clean_title("「修复登录」\nwhy", 24), Some("修复登录".into()));
    assert_eq!(clean_title("a\u{202e}b", 24), Some("a b".into()));
}

#[test]
fn prompts_carry_guide_limit_and_bounded_screens() {
    let system = system_prompt("", 24);
    assert!(system.contains("at most 24 characters"));
    assert!(system.contains(DEFAULT_GUIDE));
    assert!(system_prompt("Verb first", 30).contains("rules for titles: Verb first"));
    let screen = "x".repeat(5000);
    let user = user_prompt(Some(&screen), Some("asked"), "", Some("◐ Fix"));
    assert!(user.starts_with("Current title: (none)\nTitle the agent set itself: ◐ Fix"));
    assert!(user.contains("last prompt:\nasked"));
    assert_eq!(user.lines().last().unwrap().len(), 4000);
    assert!(user_prompt(None, Some("asked"), "", None).ends_with("last prompt:\nasked"));
}

#[test]
fn the_first_prompt_names_an_untitled_tab_and_later_ones_wait_for_the_turn() {
    use AgentStatus::{Blocked, Done, Idle, Unknown, Working};
    assert_eq!(title_step(Idle, Working, false), TitleStep::NameFromPrompt);
    assert_eq!(title_step(Done, Working, false), TitleStep::NameFromPrompt);
    assert_eq!(title_step(Idle, Working, true), TitleStep::Remember);
    assert_eq!(title_step(Unknown, Working, false), TitleStep::Remember);
    assert_eq!(title_step(Blocked, Working, false), TitleStep::Nothing);
    assert_eq!(title_step(Working, Blocked, false), TitleStep::Nothing);
    assert_eq!(title_step(Working, Done, true), TitleStep::NameFromTurn);
    assert_eq!(title_step(Working, Idle, false), TitleStep::NameFromTurn);
}
