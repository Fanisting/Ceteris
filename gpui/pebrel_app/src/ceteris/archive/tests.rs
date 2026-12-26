use super::*;

fn data_dir_with_stores() -> tempfile::TempDir {
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(stores::dir(data.path())).unwrap();
    let write = |name: &str, value: Value| {
        std::fs::write(stores::path(data.path(), name), value.to_string()).unwrap();
    };
    write(
        stores::BOOKMARKS,
        json!({"version": 1, "paths": [{"id": "c:/a", "path": "C:/a", "tags": ["x"]}],
               "tagColors": {"x": "blue"}}),
    );
    write(
        stores::TEMPLATES,
        json!({"version": 1, "defaultTemplateId": "shell", "templates": [
            {"id": "u1", "name": "Bot", "isBuiltin": false, "command": "bot", "env": {"API_KEY": "k"}}
        ]}),
    );
    write(stores::PROMPTS, json!({"version": 1, "items": [{"id": "p", "name": "N", "text": "T"}]}));
    write(
        stores::ELECTRON_SETTINGS,
        json!({"version": 1, "behavior": {"userName": "Ada"},
               "link": {"hostEnabled": true, "hostToken": "tok", "savedHosts": [{"id": "h", "token": "t2"}]}}),
    );
    data
}

const SETTINGS_TEXT: &str = "language=zh-CN\ncopy_on_select=0\nceteris_terminal_right_click=paste\n\
                             ssh_proxy_url=http://user:pw@proxy:8080\n";

#[test]
fn export_is_an_electron_archive_without_tokens_and_public_by_default() {
    let data = data_dir_with_stores();
    assert!(has_secrets(data.path(), SETTINGS_TEXT));
    let archive = export(data.path(), SETTINGS_TEXT, false, "0.5.0", 7).unwrap();
    assert_eq!(archive["format"], FORMAT);
    assert_eq!(archive["version"], 1);
    assert_eq!(archive["exportedAt"], 7);
    let settings = &archive["settings"];
    assert_eq!(settings["appearance"]["language"], "zh-CN");
    assert_eq!(settings["behavior"]["selectOnCopy"], false);
    assert_eq!(settings["behavior"]["terminalRightClick"], "paste");
    assert_eq!(settings["behavior"]["userName"], "Ada");
    assert_eq!(settings["prompts"]["items"][0]["text"], "T");
    assert_eq!(settings["link"]["hostToken"], "");
    assert_eq!(settings["link"]["hostEnabled"], false);
    assert_eq!(settings["link"]["savedHosts"][0]["token"], "");
    assert_eq!(archive["bookmarks"]["tagColors"]["x"], "blue");
    assert_eq!(archive["templates"]["templates"][0]["env"], json!({}));
    assert!(archive["gpuiSettings"].get("ssh_proxy_url").is_none());
    assert_eq!(archive["gpuiSettings"]["language"], "zh-CN");

    let full = export(data.path(), SETTINGS_TEXT, true, "0.5.0", 7).unwrap();
    assert_eq!(full["templates"]["templates"][0]["env"]["API_KEY"], "k");
    assert_eq!(full["gpuiSettings"]["ssh_proxy_url"], "http://user:pw@proxy:8080");
    assert_eq!(full["settings"]["link"]["hostToken"], "", "link tokens never leave");
}

#[test]
fn export_then_import_round_trips_stores_and_settings() {
    let data = data_dir_with_stores();
    let archive = export(data.path(), SETTINGS_TEXT, true, "0.5.0", 7).unwrap();
    let bytes = serde_json::to_vec(&archive).unwrap();
    let plan = plan(&bytes, Path::new("archive.json")).unwrap();
    assert_eq!(plan.summary.folders, 1);
    assert_eq!(plan.summary.custom_templates, 1);
    assert_eq!(plan.summary.prompts, 1);
    let settings: std::collections::HashMap<_, _> =
        plan.settings.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
    assert_eq!(settings["language"], "zh-CN");
    assert_eq!(settings["copy_on_select"], "0");
    assert_eq!(settings["ceteris_terminal_right_click"], "paste");
    assert_eq!(settings["ssh_proxy_url"], "http://user:pw@proxy:8080");

    let target = tempfile::tempdir().unwrap();
    electron_import::apply(&plan, target.path()).unwrap();
    let read = |name: &str| -> Value {
        serde_json::from_slice(&std::fs::read(stores::path(target.path(), name)).unwrap()).unwrap()
    };
    assert_eq!(read(stores::BOOKMARKS)["paths"][0]["path"], "C:/a");
    assert_eq!(read(stores::TEMPLATES)["version"], 1);
    assert_eq!(read(stores::PROMPTS)["items"][0]["name"], "N");
}

#[test]
fn electron_and_legacy_archives_import_and_other_files_are_refused() {
    let electron = json!({
        "format": "easyterm-archive", "version": 1, "exportedAt": 1, "exportedFrom": "1.4.0",
        "settings": {"version": 1, "behavior": {"confirmOnQuit": false}},
        "bookmarks": {"paths": [{"id": "ssh:x", "path": "/x", "kind": "ssh"}]},
        "recent": {"paths": []},
        "sshProfiles": {"profiles": [{"id": "p"}]},
        "templates": {"defaultTemplateId": "shell", "templates": []}
    });
    let plan = plan(&serde_json::to_vec(&electron).unwrap(), Path::new("a.json")).unwrap();
    assert_eq!(plan.summary.folders, 0, "SSH folders without a server are dropped");
    assert!(plan.skipped.contains(&Skipped::SshProfiles));
    assert!(plan.settings.contains(&("ceteris_confirm_on_quit".to_owned(), "0".to_owned())));

    let injected = json!({"format": FORMAT, "version": 1,
        "gpuiSettings": {"theme": "Nord\nshell=evil", "Bad-Key": "1", "tray": "0"}});
    let plan = plan_of(&injected);
    assert_eq!(plan.settings, [("tray".to_owned(), "0".to_owned())]);

    assert!(matches!(
        plan_err(&json!({"format": "something-else", "version": 1})),
        ArchiveError::Format(_)
    ));
    assert!(matches!(plan_err(&json!({"format": FORMAT, "version": 2})), ArchiveError::Version(_)));
    assert!(matches!(
        super::plan(b"not json", Path::new("a.json")).unwrap_err(),
        ArchiveError::Parse(_)
    ));
}

fn plan_of(value: &Value) -> ImportPlan {
    plan(&serde_json::to_vec(value).unwrap(), Path::new("a.json")).unwrap()
}

fn plan_err(value: &Value) -> ArchiveError {
    plan(&serde_json::to_vec(value).unwrap(), Path::new("a.json")).unwrap_err()
}
