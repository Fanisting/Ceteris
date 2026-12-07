//! The model and effort buttons over a Claude Code pane (ADR-038): a click
//! must open the menu and a pick must start the relaunch, even while the agent
//! has mouse reporting on (Claude Code and Codex turn it on).
use super::*;

/// A Claude Code idle screen with SGR mouse reporting on.
const CLAUDE_IDLE: &[u8] =
    b"\x1b[?1002h\x1b[?1006h\x1b[2J\x1b[H\xe2\x94\x80\xe2\x94\x80\r\n\xe2\x9d\xaf \r\n\xe2\x94\x80\xe2\x94\x80\r\n? for shortcuts";

fn inputs(receiver: &std::sync::mpsc::Receiver<Msg>) -> Vec<Vec<u8>> {
    receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .collect()
}

/// A Claude Code turn in progress: the spinner line and the interrupt hint.
const CLAUDE_WORKING: &[u8] = b"\x1b[2J\x1b[H\xe2\x9c\xbb Cogitating\xe2\x80\xa6 (5s)\r\n\xe2\x94\x80\xe2\x94\x80\r\n\xe2\x9d\xaf \r\n\xe2\x94\x80\xe2\x94\x80\r\nesc to interrupt";

fn claude_pane(
    cx: &mut TestAppContext,
) -> (Entity<TerminalView>, VisualTestContext, std::sync::mpsc::Receiver<Msg>) {
    claude_pane_showing(cx, CLAUDE_IDLE)
}

fn claude_pane_showing(
    cx: &mut TestAppContext,
    screen: &[u8],
) -> (Entity<TerminalView>, VisualTestContext, std::sync::mpsc::Receiver<Msg>) {
    cx.update(crate::gpui_shell::ceteris::model_effort::seed_options_for_tests);
    let (view, mut window, receiver) = link_fixture(cx, screen);
    view.update(&mut window, |view, cx| {
        view.running_program = Some("claude".into());
        cx.notify();
    });
    draw(&mut window);
    draw(&mut window);
    assert!(inputs(&receiver).is_empty(), "the fixture must not type anything");
    (view, window, receiver)
}

/// Centre of the first (model) button: the row's left end, half its height in.
fn model_button(window: &mut VisualTestContext) -> Point<Pixels> {
    let row = window
        .debug_bounds("ceteris-model-buttons")
        .expect("a Claude pane shows its model buttons");
    assert_eq!(row.size.height, px(crate::gpui_shell::ceteris::look::BAR_BUTTON));
    point(row.origin.x + px(12.0), row.center().y)
}

#[gpui::test]
fn model_button_opens_its_menu_without_reporting_the_click_to_the_agent(cx: &mut TestAppContext) {
    let (_view, mut window, receiver) = claude_pane(cx);
    let at = model_button(&mut window);
    window.simulate_click(at, Modifiers::default());
    draw(&mut window);
    assert!(inputs(&receiver).is_empty(), "the click belongs to the button, not to Claude Code");
    window.simulate_keystrokes("down enter");
    for _ in 0..20 {
        window.executor().advance_clock(std::time::Duration::from_millis(200));
        draw(&mut window);
    }
    let typed = inputs(&receiver);
    assert!(
        !typed.is_empty(),
        "picking a model must start the relaunch (clear the input, then /exit)"
    );
}

#[gpui::test]
fn the_veil_stays_while_the_agent_is_gone_between_exit_and_relaunch(cx: &mut TestAppContext) {
    let (view, mut window, _receiver) = claude_pane(cx);
    view.update(&mut window, |view, cx| {
        view.ceteris_prompting.model.switching = Some("Switching to Sonnet".into());
        // `/exit` went through: the shell prompt is back and no agent runs.
        view.running_program = None;
        cx.notify();
    });
    draw(&mut window);
    assert!(view.read_with(&window, |view, _| view.ceteris_model_agent().is_none()));
    assert!(
        window.debug_bounds("ceteris-model-veil").is_some(),
        "the shell must stay hidden until the relaunched agent is ready"
    );
}

#[gpui::test]
fn the_menu_opens_while_the_agent_is_busy(cx: &mut TestAppContext) {
    use crate::ai_agents::AgentStatus;
    let (view, mut window, receiver) = claude_pane(cx);
    view.update(&mut window, |view, _| view.agent_activity.begin_command(true));
    assert_eq!(
        view.read_with(&window, |view, _| view.agent_activity.status()),
        AgentStatus::Working
    );
    let at = model_button(&mut window);
    window.simulate_click(at, Modifiers::default());
    draw(&mut window);
    // The turn ends while the menu is open; the pick then goes through.
    // Screen samples need two quiet looks before they call the turn over.
    view.update(&mut window, |view, cx| {
        for _ in 0..3 {
            view.refresh_agent_screen_state(cx);
        }
    });
    assert_eq!(view.read_with(&window, |view, _| view.agent_activity.status()), AgentStatus::Idle);
    window.simulate_keystrokes("down enter");
    for _ in 0..20 {
        window.executor().advance_clock(std::time::Duration::from_millis(200));
        draw(&mut window);
    }
    assert!(!inputs(&receiver).is_empty(), "a busy agent must not leave the button dead");
}

/// The tracked state can stay Working after launch while the screen already
/// shows the idle input box (real Claude Code, 2026-12-07). The screen wins.
#[gpui::test]
fn a_pick_goes_through_when_the_screen_is_idle_but_the_state_says_working(cx: &mut TestAppContext) {
    use crate::ai_agents::AgentStatus;
    let (view, mut window, receiver) = claude_pane(cx);
    view.update(&mut window, |view, _| view.agent_activity.begin_command(true));
    assert_eq!(
        view.read_with(&window, |view, _| view.agent_activity.status()),
        AgentStatus::Working
    );
    let at = model_button(&mut window);
    window.simulate_click(at, Modifiers::default());
    draw(&mut window);
    window.simulate_keystrokes("down enter");
    for _ in 0..20 {
        window.executor().advance_clock(std::time::Duration::from_millis(200));
        draw(&mut window);
    }
    assert!(!inputs(&receiver).is_empty(), "an idle screen must let the switch start");
}

/// A turn in progress on screen still refuses the pick: nothing is typed.
#[gpui::test]
fn a_pick_is_refused_while_the_screen_shows_a_turn_in_progress(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = claude_pane_showing(cx, CLAUDE_WORKING);
    view.update(&mut window, |view, _| view.agent_activity.begin_command(true));
    let at = model_button(&mut window);
    window.simulate_click(at, Modifiers::default());
    draw(&mut window);
    window.simulate_keystrokes("down enter");
    for _ in 0..20 {
        window.executor().advance_clock(std::time::Duration::from_millis(200));
        draw(&mut window);
    }
    assert!(inputs(&receiver).is_empty(), "a working agent must not get /exit typed into it");
    assert!(view.read_with(&window, |view, _| view.ceteris_prompting.model.switching.is_none()));
}

/// Delivers an OSC 7501 state report the way the PTY reader does (the stream
/// processor records it in the terminal), then lets the view read it.
fn report(view: &mut TerminalView, cx: &mut Context<TerminalView>, bytes: &[u8]) {
    let (_, _, _events, proxy) = crate::gpui_shell::terminal::session::test_session_with_events();
    let mut stream = pebrel_terminal::event_loop::StreamProcessor::default();
    {
        let mut term = view.session.as_ref().unwrap().term.lock();
        stream.feed(&mut term, &proxy, bytes);
    }
    view.refresh_program_status(cx);
}

/// Runs the click, the second menu item and two seconds of switch steps.
fn pick_second_model(window: &mut VisualTestContext) {
    let at = model_button(window);
    window.simulate_click(at, Modifiers::default());
    draw(window);
    window.simulate_keystrokes("down enter");
    for _ in 0..20 {
        window.executor().advance_clock(std::time::Duration::from_millis(200));
        draw(window);
    }
}

/// Claude Code 2.1.3xx reports its state over OSC 7501 once Ceteris answers
/// its probe. While a report exists the screen check is off, so the tracked
/// state stays at its launch value Working; the report must decide.
#[gpui::test]
fn the_agents_own_idle_report_lets_the_pick_run(cx: &mut TestAppContext) {
    use crate::ai_agents::AgentStatus;
    let (view, mut window, receiver) = claude_pane(cx);
    view.update(&mut window, |view, cx| {
        view.agent_activity.begin_command(true);
        report(view, cx, b"\x1b]7501;state=idle:app=claude-code\x07");
    });
    assert_eq!(
        view.read_with(&window, |view, _| view.agent_activity.status()),
        AgentStatus::Working
    );
    assert_eq!(view.read_with(&window, |view, _| view.ceteris_agent_status()), AgentStatus::Idle);
    pick_second_model(&mut window);
    assert!(!inputs(&receiver).is_empty(), "an idle report must let the switch start");
}

/// A working report refuses the pick even when the screen looks idle.
#[gpui::test]
fn the_agents_own_working_report_refuses_the_pick(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = claude_pane(cx);
    view.update(&mut window, |view, cx| {
        report(view, cx, b"\x1b]7501;state=working:app=claude-code\x07");
    });
    pick_second_model(&mut window);
    assert!(inputs(&receiver).is_empty(), "a working agent must not get /exit typed into it");
}
