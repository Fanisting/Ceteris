use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use super::*;

const ID: &str = "0b7c1d2e-1111-2222-3333-444455556666";

/// Every fake sleep is ready at once, so one poll runs the whole switch.
fn run_now<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("the fake pane never waits"),
    }
}

#[derive(Default)]
struct Fake {
    screen: String,
    prompt: bool,
    log: Vec<String>,
    clock: u64,
    /// What the agent prints when it exits; `None` means it never exits.
    exit_print: Option<String>,
    /// The input box keeps a draft the clear keys do not reach.
    stuck_draft: bool,
    /// Empty rows under the input box, as in a chat that just started.
    blank_below: usize,
    gone: bool,
}

impl Fake {
    fn agent(exit_print: Option<&str>) -> Self {
        Self {
            screen: "PS C:\\a> claude\n\n❯ \u{a0}\n".into(),
            exit_print: exit_print.map(str::to_owned),
            ..Self::default()
        }
    }
}

impl SwitchPane for Fake {
    fn write(&mut self, text: &str) -> bool {
        if self.gone {
            return false;
        }
        if text == "/exit" {
            let draft = if self.stuck_draft { "draft " } else { "" };
            let blank = "\n".repeat(self.blank_below);
            self.screen = format!("PS C:\\a> claude\n\n❯ {draft}/exit\n{blank}");
        }
        self.log.push(text.escape_default().to_string());
        true
    }

    fn enter(&mut self) -> bool {
        self.log.push("<enter>".into());
        if let Some(print) = &self.exit_print {
            self.screen = format!("{print}\nPS C:\\a> ");
            self.prompt = true;
        }
        true
    }

    fn screen(&mut self) -> Option<String> {
        (!self.gone).then(|| self.screen.clone())
    }

    fn shell_prompt(&mut self) -> bool {
        self.prompt
    }

    fn blocked(&mut self) -> bool {
        false
    }

    fn run(&mut self, line: &str) -> bool {
        self.log.push(format!("<run {line}>"));
        self.prompt = false;
        self.screen = format!("PS C:\\a> {line}\n welcome back\n❯ \u{a0}\n");
        true
    }

    fn sleep(&mut self, ms: u64) -> impl Future<Output = ()> {
        self.clock += ms;
        std::future::ready(())
    }
}

fn plan(agent: ModelAgent, known_id: Option<&str>) -> Plan {
    Plan {
        agent,
        model: "sonnet".into(),
        effort: "high".into(),
        known_id: known_id.map(str::to_owned),
        new_id: "new-id".into(),
    }
}

#[test]
fn relaunch_resumes_the_printed_id_with_new_flags() {
    let mut pane = Fake::agent(Some(&format!("Resume this session with:\nclaude --resume {ID}")));
    let outcome = run_now(relaunch(
        &mut pane,
        &plan(ModelAgent::Claude, Some("ffffffff-0000-0000-0000-000000000000")),
    ));
    let line = format!("claude --resume {ID} --model sonnet --effort high");
    assert_eq!(
        outcome,
        Outcome::Relaunched { line: line.clone(), resumed: true, ready: Ready::Ready }
    );
    let clears = pane.log.iter().filter(|k| *k == "\\u{b}" || *k == "\\u{15}").count();
    assert_eq!(clears, 2 * CLEAR_PRESSES, "one key per write");
    let tail: Vec<&str> = pane.log[2 * CLEAR_PRESSES..].iter().map(String::as_str).collect();
    assert_eq!(tail, ["/exit", "<enter>", &format!("<run {line}>")]);
}

#[test]
fn without_a_printed_id_the_hook_id_or_a_new_session_is_used() {
    let mut pane = Fake::agent(Some("bye"));
    let outcome = run_now(relaunch(&mut pane, &plan(ModelAgent::Claude, Some(ID))));
    assert!(
        matches!(outcome, Outcome::Relaunched { resumed: true, ref line, .. } if line.contains(ID))
    );

    let mut pane = Fake::agent(Some("bye"));
    let outcome = run_now(relaunch(&mut pane, &plan(ModelAgent::Claude, None)));
    assert!(
        matches!(outcome, Outcome::Relaunched { resumed: false, ref line, .. } if line.contains("--session-id new-id"))
    );

    let mut pane = Fake::agent(Some(&format!("To continue: codex resume {ID}")));
    let outcome = run_now(relaunch(&mut pane, &plan(ModelAgent::Codex, None)));
    assert!(matches!(
        outcome,
        Outcome::Relaunched { ref line, .. }
            if line == &format!("codex resume {ID} -m sonnet -c model_reasoning_effort=high")
    ));
}

#[test]
fn a_box_high_up_in_a_short_chat_is_found() {
    let mut pane = Fake::agent(Some("bye"));
    pane.blank_below = 2 * INPUT_LINE_ROWS;
    let outcome = run_now(relaunch(&mut pane, &plan(ModelAgent::Claude, Some(ID))));
    assert!(matches!(outcome, Outcome::Relaunched { .. }), "{outcome:?}");
}

#[test]
fn enter_is_never_pressed_unless_the_box_reads_exactly_exit() {
    let mut pane = Fake::agent(Some("bye"));
    pane.stuck_draft = true;
    assert_eq!(
        run_now(relaunch(&mut pane, &plan(ModelAgent::Claude, None))),
        Outcome::InputNotClear
    );
    assert!(!pane.log.iter().any(|k| k == "<enter>"));
    assert_eq!(pane.log.last().unwrap(), "\\u{7f}\\u{7f}\\u{7f}\\u{7f}\\u{7f}");
    assert!(pane.clock >= INPUT_CHECK_MS);
}

#[test]
fn nothing_is_typed_when_the_shell_prompt_never_returns() {
    let mut pane = Fake::agent(None);
    assert_eq!(run_now(relaunch(&mut pane, &plan(ModelAgent::Claude, None))), Outcome::ExitTimeout);
    assert!(!pane.log.iter().any(|k| k.starts_with("<run")));
}

#[test]
fn an_unusable_id_refuses_before_the_agent_is_touched() {
    let mut pane = Fake::agent(Some("bye"));
    let outcome = run_now(relaunch(&mut pane, &plan(ModelAgent::Claude, Some("not an id"))));
    assert!(matches!(outcome, Outcome::CannotRestart(_)));
    assert!(pane.log.is_empty());
}

#[test]
fn a_closed_pane_ends_the_switch() {
    let mut pane = Fake::agent(Some("bye"));
    pane.gone = true;
    assert_eq!(run_now(relaunch(&mut pane, &plan(ModelAgent::Claude, None))), Outcome::Exited);
}

#[test]
fn an_agent_that_fails_to_start_ends_the_wait_at_the_shell() {
    struct FailingStart(Fake, u32);
    impl SwitchPane for FailingStart {
        fn write(&mut self, text: &str) -> bool {
            self.0.write(text)
        }
        fn enter(&mut self) -> bool {
            self.0.enter()
        }
        fn screen(&mut self) -> Option<String> {
            self.0.screen()
        }
        fn shell_prompt(&mut self) -> bool {
            // After the run: running for one poll, then the prompt is back.
            if self.0.log.last().is_some_and(|k| k.starts_with("<run")) {
                self.1 += 1;
                return self.1 > 1;
            }
            self.0.shell_prompt()
        }
        fn blocked(&mut self) -> bool {
            false
        }
        fn run(&mut self, line: &str) -> bool {
            self.0.log.push(format!("<run {line}>"));
            self.0.screen = format!("PS C:\\a> {line}\nerror: unknown model\nPS C:\\a> ");
            true
        }
        fn sleep(&mut self, ms: u64) -> impl Future<Output = ()> {
            self.0.sleep(ms)
        }
    }
    let mut pane = FailingStart(Fake::agent(Some("bye")), 0);
    let outcome = run_now(relaunch(&mut pane, &plan(ModelAgent::Claude, None)));
    assert!(matches!(outcome, Outcome::Relaunched { ready: Ready::Shell, .. }));
}
