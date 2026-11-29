use super::*;

#[test]
fn front_matter_reads_plain_quoted_and_block_values() {
    let text = "---\nname: \"my skill\"\ndescription: >\n  folded\n  text\nother: x\n---\nbody";
    assert_eq!(parse_front_matter(text), (Some("my skill".into()), Some("folded text".into())));
    let quoted = "---\nname: a\ndescription: 'it''s fine'\n---\n";
    assert_eq!(parse_front_matter(quoted).1.as_deref(), Some("it's fine"));
    let wrapped = "\u{feff}---\ndescription: one\n  two\n---\n";
    assert_eq!(parse_front_matter(wrapped).1.as_deref(), Some("one two"));
}

#[test]
fn unclosed_or_missing_front_matter_is_ignored() {
    assert_eq!(parse_front_matter("---\nname: a\nno end"), (None, None));
    assert_eq!(parse_front_matter("# Title\ndescription: x"), (None, None));
}

fn skill(root: &Path, folder: &str, header: &str) {
    std::fs::create_dir_all(root.join(folder)).unwrap();
    std::fs::write(root.join(folder).join("SKILL.md"), header).unwrap();
}

#[test]
fn claude_groups_project_personal_and_enabled_plugins() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let repo = home.join("repo");
    let cwd = repo.join("sub");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(&cwd).unwrap();
    let claude = temp.path().join("claude");
    skill(
        &repo.join(".claude").join("skills"),
        "lint",
        "---\nname: lint\ndescription: Lints\n---\n",
    );
    skill(&claude.join("skills"), "notes", "no header");
    let plugin = temp.path().join("plugin");
    skill(&plugin.join("skills"), "plan", "---\nname: plan\n---\n");
    std::fs::create_dir_all(claude.join("plugins")).unwrap();
    std::fs::write(
        claude.join("plugins").join("installed_plugins.json"),
        serde_json::json!({"plugins": {"omc@market": [{"scope": "user", "installPath": plugin}]}})
            .to_string(),
    )
    .unwrap();
    std::fs::write(
        claude.join("settings.json"),
        r#"{"enabledPlugins": {"omc@market": true, "off@market": false}}"#,
    )
    .unwrap();
    let dirs = Dirs { home: home.clone(), claude, codex: temp.path().join("codex") };
    let groups = list(ModelAgent::Claude, &cwd, &dirs);
    let kinds: Vec<_> = groups.iter().map(|g| (g.kind, g.skills[0].name.as_str())).collect();
    assert_eq!(
        kinds,
        [(GroupKind::Project, "lint"), (GroupKind::Personal, "notes"), (GroupKind::Plugin, "plan")]
    );
    assert_eq!(groups[0].skills[0].description, "Lints");
    assert_eq!(groups[2].label, "omc");
}

#[test]
fn codex_lists_personal_agents_skills_and_built_in_once() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let codex = temp.path().join("codex");
    skill(&codex.join("skills"), "a", "---\nname: a\n---\n");
    skill(&home.join(".agents").join("skills"), "b", "---\nname: b\n---\n");
    skill(&codex.join("skills").join(".system"), "c", "---\nname: c\n---\n");
    // A git root stops the walk up, so folders above the temp dir are never read.
    let cwd = temp.path().join("work");
    std::fs::create_dir_all(cwd.join(".git")).unwrap();
    let dirs = Dirs { home, claude: temp.path().join("claude"), codex };
    let groups = list(ModelAgent::Codex, &cwd, &dirs);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].skills.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(groups[1].kind, GroupKind::System);
}
