use super::*;

#[test]
fn unrelated_keys_parse_to_defaults() {
    let parsed = CeterisSettings::from_raw(&RawSettings::from_text("theme=Nord\n"));
    assert_eq!(parsed, CeterisSettings::from_raw(&RawSettings::from_text("")));
    assert_eq!(ui_value_kind("theme"), None);
}

#[test]
fn every_reset_key_has_a_value_kind_and_profile_answers_survive_reset() {
    for key in RESET_KEYS {
        assert!(ui_value_kind(key).is_some(), "{key}");
    }
    // Asked once: restoring defaults must not ask the user again.
    for key in ProfileSettings::KEYS {
        assert!(!RESET_KEYS.contains(key), "{key}");
        assert!(ui_value_kind(key).is_some(), "{key}");
    }
    let all = [
        NextPromptSettings::KEYS,
        AgentTitleSettings::KEYS,
        NameCommandSettings::KEYS,
        UpdateSettings::KEYS,
        &sidebar::RESET_KEYS,
        agent_notices::KEYS,
        sessions::KEYS,
        look::LookSettings::KEYS,
        explorer::ExplorerSettings::KEYS,
        &[
            behavior::RIGHT_CLICK_KEY,
            behavior::CONFIRM_ON_QUIT_KEY,
            behavior::BRACKETED_PASTE_KEY,
            behavior::NEW_TERMINAL_SHELL_KEY,
            logs::LOG_LEVEL_KEY,
        ],
        auto_compact::AutoCompactSettings::KEYS,
        link::LinkSettings::RESET_KEYS,
    ]
    .concat();
    assert_eq!(all, RESET_KEYS);
}

#[test]
fn defaults_are_off_except_update_checks() {
    let s = CeterisSettings::from_raw(&RawSettings::from_text(""));
    assert!(!s.next_prompt.native && !s.agent_titles.ai && !s.name_commands.enabled);
    assert_eq!(s.agent_titles.max_chars, agent_titles::DEFAULT_MAX_CHARS);
    assert!(s.updates.check_ceteris && s.updates.check_agents);
    assert!(!s.updates.auto_update_agents);
    assert_eq!(s.profile, ProfileSettings::default());
    assert_eq!(s.name_commands.commands.len(), 4);
    let empty = CeterisSettings::from_raw(&RawSettings::from_text("ceteris_name_commands=-\n"));
    assert!(empty.name_commands.commands.is_empty());
    let blank = CeterisSettings::from_raw(&RawSettings::from_text("ceteris_name_commands=\n"));
    assert_eq!(blank.name_commands.commands.len(), 4);
}

#[test]
fn values_parse_clamp_and_round_trip() {
    let text = [
        "ceteris_tab_titles_max_chars=3",
        "ceteris_tab_titles_ai=1",
        "ceteris_tab_titles_guide=Verb first",
        "ceteris_user_name=  Ada\u{7}  ",
        "ceteris_main_agent=codex",
        "ceteris_auto_check_updates=0",
        "ceteris_name_commands_enabled=yes",
        "ceteris_name_commands=plan=/omc:plan a%3Bb;review=/review;bad name=/x;Plan=/x;nocmd",
    ]
    .join("\n");
    let s = CeterisSettings::from_raw(&RawSettings::from_text(&text));
    assert_eq!(s.agent_titles.max_chars, agent_titles::MIN_MAX_CHARS);
    assert!(s.agent_titles.ai);
    assert_eq!(s.agent_titles.guide, "Verb first");
    assert_eq!(s.profile.user_name, "Ada");
    assert_eq!(s.profile.main_agent, "codex");
    assert!(!s.updates.check_ceteris);
    assert!(s.name_commands.enabled);
    let commands: Vec<_> = s.name_commands.commands.iter().map(|c| c.command.as_str()).collect();
    assert_eq!(commands, ["/omc:plan a;b", "/review"]);
    assert_eq!(
        name_commands::format_commands(&s.name_commands.commands).as_deref(),
        Ok("plan=/omc:plan a%3Bb;review=/review")
    );
    let twice = [s.name_commands.commands[0].clone(), s.name_commands.commands[0].clone()];
    assert!(name_commands::format_commands(&twice).is_err());
    assert_eq!(name_commands::format_commands(&[]).as_deref(), Ok("-"));
    let big =
        CeterisSettings::from_raw(&RawSettings::from_text("ceteris_tab_titles_max_chars=999\n"));
    assert_eq!(big.agent_titles.max_chars, agent_titles::MAX_MAX_CHARS);
}

#[test]
fn user_name_is_cleaned_and_capped() {
    assert_eq!(profile::clean_user_name("  \u{1b} "), None);
    assert_eq!(profile::clean_user_name(&"é".repeat(50)).map(|n| n.chars().count()), Some(40));
}
