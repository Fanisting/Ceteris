use super::*;

#[test]
fn launch_args_per_agent_drop_unsafe_values() {
    assert_eq!(
        launch_args(ModelAgent::Claude, "opus", "high"),
        ["--model", "opus", "--effort", "high"]
    );
    assert_eq!(
        launch_args(ModelAgent::Codex, "gpt-5.5", "xhigh"),
        ["-m", "gpt-5.5", "-c", "model_reasoning_effort=xhigh"]
    );
    assert!(launch_args(ModelAgent::Claude, "opus; rm", "").is_empty());
    assert!(launch_args(ModelAgent::Codex, "", "").is_empty());
}

#[test]
fn relaunch_args_resume_or_start_a_known_session() {
    let id = "0b7c1d2e-1111-2222-3333-444455556666";
    assert_eq!(
        relaunch_args(ModelAgent::Claude, "sonnet", "", Some(id), "new").unwrap(),
        ["--resume", id, "--model", "sonnet"]
    );
    assert_eq!(
        relaunch_args(ModelAgent::Claude, "", "", None, "new-id").unwrap(),
        ["--session-id", "new-id"]
    );
    assert_eq!(
        relaunch_args(ModelAgent::Codex, "", "low", Some(id), "x").unwrap()[..2],
        ["resume", id]
    );
    assert!(relaunch_args(ModelAgent::Codex, "", "", Some("a b"), "x").is_err());
}

#[test]
fn shell_command_line_refuses_words_that_need_quoting() {
    let args = vec!["--model".to_owned(), "opus".to_owned()];
    assert_eq!(shell_command_line("claude", &args).unwrap(), "claude --model opus");
    assert!(shell_command_line("claude", &["a b".to_owned()]).is_err());
}

#[test]
fn input_line_reads_only_the_exact_text() {
    let screen = "output\n❯\u{a0}/exit   \n  ? for shortcuts";
    assert!(input_line_reads(screen, "/exit"));
    assert!(!input_line_reads(screen, "/exi"));
    assert!(input_line_reads("› /exit", "/exit"));
    assert!(!input_line_reads("> /exit", "/exit"));
}

#[test]
fn agent_input_after_needs_a_box_below_the_typed_command() {
    let before = "❯ old prompt\nPS C:\\> claude --model opus\nloading";
    assert!(!agent_input_after(before, "claude --model opus"));
    let after = format!("{before}\n╭───╮\n❯\u{a0}\n╰───╯");
    assert!(agent_input_after(&after, "claude --model opus"));
}

#[test]
fn exit_resume_id_takes_the_last_printed_id() {
    let screen = "claude --resume 0B7C1D2E-1111-2222-3333-444455556666\n\
                  Resume with: claude --resume 11111111-2222-3333-4444-555555555555";
    assert_eq!(
        exit_resume_id(ModelAgent::Claude, screen).as_deref(),
        Some("11111111-2222-3333-4444-555555555555")
    );
    assert_eq!(exit_resume_id(ModelAgent::Codex, screen), None);
    let codex = "To continue this session, run codex resume 0b7c1d2e-1111-2222-3333-444455556666";
    assert!(exit_resume_id(ModelAgent::Codex, codex).is_some());
}
