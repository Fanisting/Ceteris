//! Fake agent folders in temp dirs; no test touches a real ~/.claude or ~/.codex.

use super::*;

fn put(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn agent_dirs() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let claude = temp.path().join("claude");
    let codex = temp.path().join("codex");
    put(&claude, "projects/C--Users-old-work/chat.jsonl", "claude chat");
    put(&claude, "history.jsonl", "history");
    put(&claude, ".credentials.json", "never copied");
    put(&claude, "settings.json", "never copied");
    put(&codex, "sessions/2026/11/rollout.jsonl", "codex chat");
    put(&codex, "thread_history_1.sqlite", "index");
    put(&codex, "auth.json", "never copied");
    (temp, claude, codex)
}

#[test]
fn measure_counts_only_allowlisted_chat_files() {
    let (_temp, claude, codex) = agent_dirs();
    assert_eq!(measure(Agent::Claude, &claude), CopyStats { files: 2, bytes: 18, failed: 0 });
    assert_eq!(measure(Agent::Codex, &codex), CopyStats { files: 2, bytes: 15, failed: 0 });
}

#[test]
fn bundle_round_trip_adds_chats_and_never_copies_credentials() {
    let (temp, claude, codex) = agent_dirs();
    let bundle = temp.path().join("bundle");
    let tabs = vec![BundleTab {
        path_id: "C:\\Users\\old\\work".to_owned(),
        template_id: "claude-code".to_owned(),
        display_name: "work".to_owned(),
        current_cwd: Some("C:\\Users\\old\\work\\src".to_owned()),
        agent: Some("claude".to_owned()),
    }];
    let manifest = write(
        &bundle,
        &json!({"format": "ceteris-archive", "version": 1}),
        &tabs,
        &[(Agent::Claude, claude.clone()), (Agent::Codex, codex.clone())],
        "C:\\Users\\old",
        "OLDPC",
        5,
    )
    .unwrap();
    assert_eq!(manifest["agents"]["claude"]["files"], 2);
    assert_eq!(read_manifest(&bundle).unwrap()["home"], "C:\\Users\\old");
    assert!(!bundle.join("agents/claude/.credentials.json").exists());
    assert!(!bundle.join("agents/codex/auth.json").exists());
    assert_eq!(archive_bytes(&bundle).unwrap().is_empty(), false);

    let new_claude = temp.path().join("new-claude");
    let new_codex = temp.path().join("new-codex");
    put(&new_codex, "thread_history_1.sqlite", "local index");
    put(&new_codex, "history.jsonl", "local history kept");
    let results = import_agents(
        &bundle,
        "C:\\Users\\old",
        "D:\\Users\\new",
        &[(Agent::Claude, new_claude.clone()), (Agent::Codex, new_codex.clone())],
    );
    assert_eq!(results.len(), 2);
    let moved = new_claude.join("projects").join("D--Users-new-work").join("chat.jsonl");
    assert_eq!(std::fs::read_to_string(moved).unwrap(), "claude chat");
    assert_eq!(
        std::fs::read_to_string(new_codex.join("thread_history_1.sqlite")).unwrap(),
        "local index",
        "the sqlite index is copied only when absent"
    );
    assert_eq!(
        std::fs::read_to_string(new_codex.join("history.jsonl")).unwrap(),
        "local history kept",
        "files missing from the bundle stay"
    );
    assert!(new_codex.join("sessions/2026/11/rollout.jsonl").is_file());
}

#[test]
fn tabs_move_to_the_new_home_and_missing_folders_are_counted() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    std::fs::create_dir_all(home.join("work")).unwrap();
    let tabs = vec![
        BundleTab {
            path_id: "C:\\Users\\old\\work".to_owned(),
            template_id: "shell".to_owned(),
            display_name: "work".to_owned(),
            current_cwd: None,
            agent: None,
        },
        BundleTab {
            path_id: "C:\\Users\\old\\gone".to_owned(),
            template_id: "shell".to_owned(),
            display_name: "gone".to_owned(),
            current_cwd: None,
            agent: None,
        },
    ];
    let bundle = temp.path().join("bundle");
    write(&bundle, &json!({}), &tabs, &[], "C:\\Users\\old", "pc", 1).unwrap();
    let home_text = home.to_string_lossy().into_owned();
    let (kept, missing) = read_tabs(&bundle, "C:\\Users\\old", &home_text).unwrap();
    assert_eq!(missing, 1);
    assert_eq!(kept[0].path_id, format!("{home_text}\\work"));
}

#[test]
fn folders_that_are_not_bundles_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    assert!(matches!(read_manifest(temp.path()), Err(BundleError::NotBundle(_))));
    std::fs::write(temp.path().join(MANIFEST), r#"{"format":"other","version":1}"#).unwrap();
    assert!(matches!(read_manifest(temp.path()), Err(BundleError::Format(_))));
}

#[test]
fn claude_project_names_follow_the_home_folder() {
    assert_eq!(encode_claude_project("C:\\Users\\a b"), "C--Users-a-b");
    assert_eq!(
        remap_claude_project("C--Users-old-repo", "C:\\Users\\old", "D:\\me"),
        "D--me-repo"
    );
    assert_eq!(remap_claude_project("C--Other-repo", "C:\\Users\\old", "D:\\me"), "C--Other-repo");
}
