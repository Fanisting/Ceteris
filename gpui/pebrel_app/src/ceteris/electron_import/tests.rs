//! Fixtures are written here by hand from the Electron v1 schemas; no test
//! reads a real Electron data folder.

use super::*;

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap();
}

const SETTINGS: &str = r#"{
  "version": 1,
  "appearance": {
    "theme": "light-pink",
    "language": "zh-CN",
    "terminalFontFamily": "'Cascadia Mono', 'JetBrains Mono', monospace",
    "terminalFontSize": 15,
    "terminalLineHeight": 1.25,
    "uiFontFamily": "system-ui, 'Segoe UI'",
    "uiZoom": 1
  },
  "shell": { "defaultShellId": "pwsh", "newTerminalShellPolicy": "last-used" },
  "behavior": {
    "startupBehavior": "tray-only",
    "autoStart": true,
    "confirmOnQuit": false,
    "selectOnCopy": true,
    "terminalRightClick": "paste",
    "bracketedPaste": true,
    "restoreTabsOnLaunch": false,
    "userName": "Ada"
  },
  "advanced": { "logLevel": "DEBUG" },
  "prompts": { "items": [
    { "id": "p1", "name": "Review", "text": "Review the diff" },
    { "id": "p2", "name": "Tests", "text": "Run the tests\nthen report" }
  ] },
  "link": { "hostToken": "secret-token" }
}"#;

const BOOKMARKS: &str = r#"{
  "version": 1,
  "paths": [
    { "id": "c:/work/a", "path": "C:/work/a", "tags": ["paper", "code"], "addedAt": 1 },
    { "id": "c:/work/b", "path": "C:/work/b", "tags": ["code"], "addedAt": 2 },
    { "id": "ssh:p1:/srv", "path": "/srv", "kind": "ssh", "sshProfileId": "p1", "addedAt": 3 },
    { "id": "ssh:gone", "path": "/old", "kind": "ssh", "addedAt": 4 }
  ],
  "tagColors": { "paper": "pink" }
}"#;

const TEMPLATES: &str = r#"{
  "version": 1,
  "defaultTemplateId": "shell",
  "templates": [
    { "id": "shell", "name": "Shell", "icon": ">", "isBuiltin": true, "command": "", "args": [], "env": {}, "shellFirst": false, "postExitAction": "close_session" },
    { "id": "u1", "name": "Notebook", "icon": "N", "isBuiltin": false, "command": "jupyter", "args": ["lab"], "env": {}, "shellFirst": true, "postExitAction": "keep_shell" }
  ]
}"#;

fn electron_folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "settings.json", SETTINGS);
    write(dir.path(), "bookmarks.json", BOOKMARKS);
    write(dir.path(), "templates.json", TEMPLATES);
    write(
        dir.path(),
        "shelf.json",
        r#"{"version":1,"entries":[{"id":"s1","pathId":"c:/work/a"}]}"#,
    );
    write(
        dir.path(),
        "restore.json",
        r#"{"version":1,"savedAt":5,"tabs":[{"pathId":"c:/work/a"},{"pathId":"c:/work/b"}]}"#,
    );
    write(dir.path(), "template-usage.json", r#"{"version":1,"entries":[]}"#);
    write(dir.path(), "secrets.json", r#"{"version":1,"nextPromptKey":"djEw"}"#);
    dir
}

#[test]
fn plan_counts_everything_and_maps_settings() {
    let source = electron_folder();
    let plan = plan(source.path()).unwrap();
    assert_eq!(
        plan.summary,
        Summary {
            folders: 3,
            tags: 2,
            custom_templates: 1,
            prompts: 2,
            shelved_tabs: 1,
            restore_tabs: 2,
            settings: plan.settings.len(),
        }
    );
    let settings: std::collections::HashMap<_, _> =
        plan.settings.iter().map(|(key, value)| (key.as_str(), value.clone())).collect();
    assert_eq!(settings["language"], "zh-CN");
    assert_eq!(settings["font_family"], "Cascadia Mono");
    assert_eq!(settings["font_size"], "15");
    assert_eq!(settings["ceteris_terminal_line_height"], "1.25");
    assert_eq!(settings["ui_font_family"], "Segoe UI");
    assert_eq!(settings["copy_on_select"], "1");
    assert_eq!(settings["restore_session"], "0");
    assert_eq!(settings["silent_start"], "1");
    assert_eq!(settings["tray"], "1");
    assert_eq!(settings["ceteris_confirm_on_quit"], "0");
    assert_eq!(settings["ceteris_terminal_right_click"], "paste");
    assert_eq!(settings["ceteris_bracketed_paste"], "1");
    assert_eq!(settings["ceteris_new_terminal_shell"], "last-used");
    assert_eq!(settings["ceteris_log_level"], "debug");
    assert!(!settings.contains_key("shell"), "Electron shell ids are not this build's ids");
    assert_eq!(
        plan.skipped,
        [
            Skipped::OrphanSshFolders(1),
            Skipped::DefaultShell("pwsh".to_owned()),
            Skipped::OpenRouterKey,
        ]
    );
    assert!(plan.auto_start, "start at sign in is turned on by the caller");
    assert_eq!(settings["ceteris_user_name"], "Ada");
}

fn empty_plan() -> ImportPlan {
    ImportPlan {
        source: PathBuf::new(),
        stores: Vec::new(),
        settings: Vec::new(),
        summary: Summary::default(),
        skipped: Vec::new(),
        openrouter_key: None,
        auto_start: false,
    }
}

#[test]
fn profile_ai_name_commands_and_folder_models_are_imported() {
    let mut plan = empty_plan();
    add_bookmarks(&mut plan, serde_json::from_str(BOOKMARKS).unwrap());
    let settings = json!({
        "version": 1,
        "behavior": {
            "mainAgent": "codex", "mainAgentAsked": true,
            "userName": "  Ada\u{7} ", "userNameAsked": true, "autoStart": false
        },
        "ai": {
            "tabTitles": { "enabled": true, "guide": "Short.\nNo emoji.", "maxChars": 30 },
            "nextPrompt": { "enabled": true, "keySaved": true, "baseURL": "", "model": "" }
        },
        "extensions": { "colonCommands": { "enabled": true, "commands": [
            { "name": "n", "command": "/name" }, { "name": "c", "command": "/compact" }
        ] } },
        "agents": { "folderDefaults": [
            { "pathId": "c:/work/a", "agent": "claude-code", "model": "opus", "effort": "high" },
            { "pathId": "c:/work/a", "agent": "codex", "model": "bad value;", "effort": "" },
            { "pathId": "missing", "agent": "codex", "model": "o3", "effort": "" },
            { "pathId": "c:/work/b", "agent": "pi", "model": "x", "effort": "" }
        ] }
    });
    add_settings(&mut plan, settings);
    let map: std::collections::HashMap<_, _> =
        plan.settings.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
    assert_eq!(map["ceteris_main_agent"], "codex");
    assert_eq!(map["ceteris_main_agent_asked"], "1");
    assert_eq!(map["ceteris_user_name"], "Ada");
    assert_eq!(map["ceteris_user_name_asked"], "1");
    assert_eq!(map["ceteris_tab_titles_ai"], "1");
    assert_eq!(map["ceteris_tab_titles_guide"], "Short. No emoji.");
    assert_eq!(map["ceteris_tab_titles_max_chars"], "30");
    assert_eq!(map["prompt_suggestions_enabled"], "1");
    assert_eq!(map["prompt_suggestions_model"], NEXT_PROMPT_DEFAULT_MODEL);
    assert_eq!(map["ceteris_name_commands_enabled"], "1");
    assert_eq!(map["ceteris_name_commands"], "n=/name;c=/compact");
    assert!(!plan.auto_start);
    let models = &plan.stores.iter().find(|(name, _)| *name == stores::FOLDER_MODELS).unwrap().1;
    let items = models["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "unsafe values, unknown folders and agents are left out");
    assert_eq!(items[0]["agent"], "claude-code");
    assert_eq!(items[0]["model"], "opus");
    assert_eq!(
        items[0]["folder"],
        json!(
            crate::ceteris::folders::normalize_local("C:/work/a")
                .unwrap_or_else(|_| "C:/work/a".to_owned())
        )
    );
}

#[test]
fn a_custom_next_prompt_address_is_reported_not_imported() {
    let mut plan = empty_plan();
    add_settings(
        &mut plan,
        json!({ "version": 1, "ai": { "nextPrompt": {
            "enabled": true, "baseURL": "http://localhost:1234/v1", "model": "local"
        } } }),
    );
    assert!(plan.settings.iter().all(|(key, _)| !key.starts_with("prompt_suggestions")));
    assert_eq!(plan.skipped, [Skipped::NextPromptAddress("http://localhost:1234/v1".into())]);
    assert!(plan.stores.iter().all(|(name, _)| *name != stores::FOLDER_MODELS));
}

#[test]
fn apply_writes_every_store_into_the_ceteris_dir_only() {
    let source = electron_folder();
    let data = tempfile::tempdir().unwrap();
    let plan = plan(source.path()).unwrap();
    apply(&plan, data.path()).unwrap();

    let read = |name: &str| -> Value {
        serde_json::from_slice(&std::fs::read(stores::path(data.path(), name)).unwrap()).unwrap()
    };
    let bookmarks = read(stores::BOOKMARKS);
    assert_eq!(bookmarks["paths"].as_array().unwrap().len(), 3);
    assert_eq!(bookmarks["tagColors"]["paper"], "pink");
    assert_eq!(read(stores::TEMPLATES)["templates"][1]["command"], "jupyter");
    assert_eq!(
        read(stores::PROMPTS),
        json!({"version": 1, "items": [
            {"id": "p1", "name": "Review", "text": "Review the diff"},
            {"id": "p2", "name": "Tests", "text": "Run the tests\nthen report"}
        ]})
    );
    assert_eq!(read(stores::SHELF)["entries"][0]["id"], "s1");
    assert_eq!(read(stores::RESTORE)["tabs"].as_array().unwrap().len(), 2);
    assert_eq!(read(stores::TEMPLATE_USAGE)["version"], 1);
    assert_eq!(read(stores::ELECTRON_SETTINGS)["behavior"]["userName"], "Ada");

    let mut written: Vec<_> = std::fs::read_dir(data.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    written.sort();
    let mut expected = vec![
        stores::BOOKMARKS,
        stores::TEMPLATES,
        stores::PROMPTS,
        stores::SHELF,
        stores::RESTORE,
        stores::TEMPLATE_USAGE,
        stores::ELECTRON_SETTINGS,
    ];
    expected.sort_unstable();
    assert_eq!(written, expected, "only the named stores are written");
    let mut source_files: Vec<_> = std::fs::read_dir(source.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    source_files.sort();
    assert!(!source_files.iter().any(|name| name == stores::ELECTRON_SETTINGS));
}

#[test]
fn broken_store_falls_back_to_its_backup_like_the_electron_app() {
    let source = electron_folder();
    write(source.path(), "templates.json", "{ not json");
    write(source.path(), "templates.json.bak", TEMPLATES);
    assert_eq!(plan(source.path()).unwrap().summary.custom_templates, 1);

    std::fs::remove_file(source.path().join("templates.json.bak")).unwrap();
    let error = plan(source.path()).unwrap_err();
    assert!(matches!(error, ImportError::Parse { .. }), "{error}");
    assert!(error.to_string().contains("templates.json"));
}

#[test]
fn unknown_versions_and_foreign_folders_are_refused() {
    let source = electron_folder();
    write(source.path(), "shelf.json", r#"{"version":2,"entries":[]}"#);
    let error = plan(source.path()).unwrap_err();
    assert!(matches!(error, ImportError::Version { .. }), "{error}");

    let empty = tempfile::tempdir().unwrap();
    write(empty.path(), "notes.txt", "hello");
    let error = plan(empty.path()).unwrap_err();
    assert!(matches!(error, ImportError::NotCeterisFolder(_)), "{error}");
}

#[test]
fn a_folder_with_only_bookmarks_imports_folders_without_settings() {
    let source = tempfile::tempdir().unwrap();
    write(source.path(), "bookmarks.json", BOOKMARKS);
    let plan = plan(source.path()).unwrap();
    assert_eq!(plan.summary.folders, 3);
    assert!(plan.settings.is_empty());
    assert_eq!(plan.stores.len(), 1);
}

#[test]
fn font_stacks_yield_the_first_concrete_family() {
    assert_eq!(first_font_family("'A B', monospace").as_deref(), Some("A B"));
    assert_eq!(first_font_family("monospace, \"C\"").as_deref(), Some("C"));
    assert_eq!(first_font_family("system-ui, sans-serif"), None);
}
