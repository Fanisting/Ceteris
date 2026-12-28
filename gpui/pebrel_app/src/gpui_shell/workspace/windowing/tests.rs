use super::*;
use crate::ai_agents::AgentKind;
use crate::runtime_api::{RuntimeKey, RuntimeKeyModifiers, RuntimeSplitDirection};

#[test]
fn notification_target_routes_by_live_pane_not_original_window() {
    let windows = vec![(10, WindowRole::Regular, vec![1, 2]), (20, WindowRole::Regular, vec![3])];
    assert_eq!(notification_target(Some(3), windows.clone()), Some(20));
    // The pane is gone: the click still brings the most recent window forward.
    assert_eq!(notification_target(Some(99), windows.clone()), Some(10));
    assert_eq!(notification_target(None, windows), Some(10));
    let moved =
        vec![(10, WindowRole::Regular, vec![1, 2, 3]), (20, WindowRole::Regular, Vec::new())];
    assert_eq!(notification_target(Some(3), moved), Some(10));
}

#[cfg(windows)]
#[test]
fn notification_target_includes_quick_terminal_only_for_exact_pane() {
    let windows =
        vec![(30, WindowRole::QuickTerminal, vec![7]), (10, WindowRole::Regular, vec![1])];
    assert_eq!(notification_target(Some(7), windows.clone()), Some(30));
    assert_eq!(notification_target(None, windows), Some(10));
    assert_eq!(notification_target(Some(9), [(30, WindowRole::QuickTerminal, vec![7])]), None);
}

#[test]
fn cross_window_client_position_uses_target_scale_factor() {
    assert_eq!(logical_client_position(240, 180, 1.5), (160.0, 120.0));
    assert_eq!(logical_client_position(240, 180, 2.0), (120.0, 90.0));
}

#[test]
fn cross_window_client_position_keeps_signed_coordinates() {
    assert_eq!(logical_client_position(-120, -60, 1.5), (-80.0, -40.0));
}

#[test]
fn runtime_window_policy_only_explicit_focus_activates() {
    assert_eq!(
        runtime_window_policy(&RuntimeCommand::Focus { window_id: Some(1), pane_id: Some(2) }),
        RuntimeWindowPolicy::Focus
    );
    assert_eq!(
        runtime_window_policy(&RuntimeCommand::NewWindow { cwd: None, shell_id: None }),
        RuntimeWindowPolicy::CreateWithoutActivation
    );

    let preserve = vec![
        RuntimeCommand::Snapshot,
        RuntimeCommand::CloseWindow { window_id: Some(1) },
        RuntimeCommand::NewTab {
            window_id: Some(1),
            cwd: None,
            host_cwd: None,
            shell_id: None,
            command: None,
        },
        RuntimeCommand::CloseTab { window_id: Some(1), tab_index: 0 },
        RuntimeCommand::RenameTab { window_id: Some(1), tab_index: 0, name: "renamed".to_owned() },
        RuntimeCommand::MoveTab { window_id: Some(1), tab_index: 0, to_index: 1 },
        RuntimeCommand::Split {
            window_id: Some(1),
            pane_id: Some(2),
            direction: RuntimeSplitDirection::LeftRight,
        },
        RuntimeCommand::ClosePane { window_id: Some(1), pane_id: 2 },
        RuntimeCommand::ZoomPane { window_id: Some(1), pane_id: 2, zoomed: true },
        RuntimeCommand::ResizePane { window_id: Some(1), pane_id: 2, ratio: 0.5 },
        RuntimeCommand::Prompt {
            window_id: Some(1),
            pane_id: 2,
            text: "prompt".to_owned(),
            submit: true,
        },
        RuntimeCommand::Paste {
            window_id: Some(1),
            pane_id: 2,
            text: "paste".to_owned(),
            submit: false,
        },
        RuntimeCommand::ReadPane { window_id: Some(1), pane_id: 2, lines: 20, screen: None },
        RuntimeCommand::Procs { window_id: Some(1), pane_id: 2 },
        RuntimeCommand::SendKey {
            window_id: Some(1),
            pane_id: 2,
            key: RuntimeKey::Enter,
            modifiers: RuntimeKeyModifiers::default(),
            repeat: 1,
        },
        RuntimeCommand::Run {
            window_id: Some(1),
            pane_id: 2,
            command: "echo ok".to_owned(),
            wait: false,
            timeout_ms: 1_000,
        },
        RuntimeCommand::Exec {
            window_id: Some(1),
            pane_id: 2,
            argv: vec!["cmd".to_owned()],
            timeout_ms: 1_000,
            max_output_bytes: 1024,
        },
        RuntimeCommand::AgentStart {
            window_id: Some(1),
            pane_id: Some(2),
            name: "agent".to_owned(),
            kind: AgentKind::Codex,
            cwd: None,
            session_id: None,
            command: "codex".to_owned(),
            worktree: None,
        },
        RuntimeCommand::AgentFork {
            window_id: Some(1),
            source_pane_id: Some(2),
            source_cwd: None,
            name: "fork".to_owned(),
            kind: AgentKind::Codex,
            session_id: None,
            command: "codex".to_owned(),
            branch: None,
            base: None,
            path: None,
            allow_dirty_source: false,
        },
        RuntimeCommand::AgentPrompt {
            agent: "agent".to_owned(),
            generation: Some(1),
            text: "prompt".to_owned(),
            submit: true,
        },
        RuntimeCommand::AgentPaste {
            agent: "agent".to_owned(),
            generation: Some(1),
            text: "paste".to_owned(),
            submit: false,
        },
        RuntimeCommand::AgentRead { agent: "agent".to_owned(), generation: Some(1), lines: 20 },
    ];

    for command in preserve {
        assert_eq!(
            runtime_window_policy(&command),
            RuntimeWindowPolicy::Preserve,
            "{command:?} must preserve foreground and visibility"
        );
    }
}
