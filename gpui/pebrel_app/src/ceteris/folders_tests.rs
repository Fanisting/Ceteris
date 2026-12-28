use super::*;

fn temp_dir() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir for folder store tests")
}

fn local(path: &str) -> PathBuf {
    PathBuf::from(format!("C:\\{path}"))
}

#[test]
fn posix_folders_keep_their_slashes() {
    assert_eq!(trim_posix("/Users/me/proj/"), "/Users/me/proj");
    assert_eq!(trim_posix(r"/Users/me/a\b"), r"/Users/me/a\b");
    assert_eq!(trim_posix("/"), "/");
}

#[test]
fn normalize_matches_the_electron_rules() {
    assert_eq!(normalize_local(r"c:\Work\proj\").unwrap(), r"C:\Work\proj");
    assert_eq!(normalize_local("c:/Work/proj").unwrap(), r"C:\Work\proj");
    assert_eq!(normalize_local(r"C:\").unwrap(), r"C:\");
    assert_eq!(normalize_local(r"C:\a\..\b").unwrap(), r"C:\b");
    assert!(normalize_local("  ").is_err());
}

#[test]
fn ssh_ids_encode_like_encode_uri_component() {
    assert_eq!(ssh_folder_id("p 1", "/home/me/"), "ssh:p%201:%2Fhome%2Fme");
    assert_eq!(ssh_folder_id("p", ""), "ssh:p:~");
}

#[test]
fn add_refuses_duplicates_and_ensure_is_idempotent() {
    let mut folders = Folders::default();
    let id = folders.add_local(&local("proj"), 1).unwrap();
    assert_eq!(folders.add_local(&local("proj/"), 2), Err(FolderError::AlreadyInList(id.clone())));
    assert!(!folders.ensure_local(&local("proj"), 3).unwrap());
    assert!(folders.ensure_local(&local("other"), 3).unwrap());
    assert_eq!(folders.bookmarks().len(), 2);
    assert_eq!(folders.bookmarks()[0].kind.as_deref(), Some("local"));
    assert_eq!(folders.bookmarks()[0].id.len(), 36, "bookmark ids are UUIDs like Electron's");
}

#[test]
fn remove_rename_and_default_template() {
    let mut folders = Folders::default();
    let id = folders.add_local(&local("proj"), 1).unwrap();
    folders.rename(&id, "  Paper  ").unwrap();
    assert_eq!(folders.get(&id).unwrap().display_name.as_deref(), Some("Paper"));
    folders.rename(&id, "").unwrap();
    assert_eq!(folders.get(&id).unwrap().display_name, None);
    assert!(matches!(folders.rename(&id, &"x".repeat(101)), Err(FolderError::InvalidName(_))));
    folders.set_default_template(&id, Some("codex")).unwrap();
    assert_eq!(folders.get(&id).unwrap().default_template_id.as_deref(), Some("codex"));
    folders.remove(&id).unwrap();
    assert_eq!(folders.remove(&id), Err(FolderError::NotInList(id.clone())));
    assert!(folders.rename(&id, "x").is_err());
}

#[test]
fn move_and_reorder() {
    let mut folders = Folders::default();
    let a = folders.add_local(&local("a"), 1).unwrap();
    let b = folders.add_local(&local("b"), 1).unwrap();
    let c = folders.add_local(&local("c"), 1).unwrap();
    folders.move_to(&c, 0).unwrap();
    let order: Vec<_> = folders.bookmarks().iter().map(Bookmark::folder_id).collect();
    assert_eq!(order, [c.clone(), a.clone(), b.clone()]);
    folders.move_to(&c, 99).unwrap();
    assert_eq!(folders.bookmarks()[2].folder_id(), c);
    assert!(folders.reorder(&[a.clone(), b.clone()]).is_err(), "must name every folder");
    assert!(folders.reorder(&[a.clone(), a.clone(), b.clone()]).is_err(), "no duplicates");
    folders.reorder(&[b.clone(), c.clone(), a.clone()]).unwrap();
    assert_eq!(folders.bookmarks()[0].folder_id(), b);
}

#[test]
fn a_folder_dropped_on_another_takes_its_place() {
    let mut folders = Folders::default();
    let a = folders.add_local(&local("a"), 1).unwrap();
    let b = folders.add_local(&local("b"), 1).unwrap();
    let c = folders.add_local(&local("c"), 1).unwrap();
    let order = |folders: &Folders| -> Vec<_> {
        folders.bookmarks().iter().map(Bookmark::folder_id).collect()
    };
    folders.move_onto(&a, &c).unwrap();
    assert_eq!(order(&folders), [b.clone(), c.clone(), a.clone()], "dragged down: after");
    folders.move_onto(&a, &b).unwrap();
    assert_eq!(order(&folders), [a.clone(), b.clone(), c.clone()], "dragged up: before");
    assert_eq!(folders.move_onto(&a, "missing"), Err(FolderError::NotInList("missing".into())));
    assert_eq!(order(&folders), [a, b, c], "a refused drop changes nothing");
}

#[test]
fn tags_rename_merges_and_keeps_the_target_colour() {
    let mut folders = Folders::default();
    let a = folders.add_local(&local("a"), 1).unwrap();
    let b = folders.add_local(&local("b"), 1).unwrap();
    folders.set_tags(&a, &["paper", "teach"]).unwrap();
    folders.set_tags(&b, &["Papr"]).unwrap();
    folders.set_tag_color("paper", "green").unwrap();
    folders.set_tag_color("Papr", "red").unwrap();
    assert!(folders.set_tag_color("paper", "mauve").is_err());
    // Renaming the typo to an existing tag (any case) merges into its spelling.
    folders.rename_tag("Papr", "PAPER").unwrap();
    assert_eq!(folders.get(&b).unwrap().tags, ["paper"]);
    assert_eq!(folders.tag_colors().get("paper").map(String::as_str), Some("green"));
    assert!(!folders.tag_colors().contains_key("Papr"));
    assert!(folders.rename_tag("paper", "   ").is_err());
    folders.delete_tag("paper");
    assert_eq!(folders.get(&a).unwrap().tags, ["teach"]);
    assert!(folders.get(&b).unwrap().tags.is_empty());
    assert!(folders.tag_colors().is_empty());
}

#[test]
fn electron_file_round_trips_and_keeps_remote_fields() {
    let text = r#"{
      "version": 1,
      "paths": [
        {"id": "u1", "path": "C:\\work\\a", "addedAt": 5, "tags": ["x", "X"], "displayName": "A"},
        {"id": "u2", "path": "/srv", "kind": "ssh", "sshProfileId": "p1", "addedAt": 6},
        {"id": "u3", "path": "/lost", "kind": "ssh", "addedAt": 7},
        {"nonsense": true}
      ],
      "tagColors": {"x": "blue", "y": "mauve"}
    }"#;
    let folders = Folders::parse(text).unwrap();
    assert_eq!(folders.bookmarks().len(), 2, "ssh without profile and junk are dropped");
    assert_eq!(folders.bookmarks()[0].tags, ["x"]);
    assert_eq!(folders.bookmarks()[1].folder_id(), "ssh:p1:%2Fsrv");
    assert_eq!(folders.tag_colors().len(), 1);
    let again = Folders::parse(&folders.to_json()).unwrap();
    assert_eq!(again, folders);
    let json: serde_json::Value = serde_json::from_str(&folders.to_json()).unwrap();
    assert_eq!(json["paths"][1]["sshProfileId"], "p1");
    assert_eq!(json["paths"][0]["addedAt"], 5);
    assert!(json["paths"][0].get("kind").is_none(), "absent fields stay absent");
}

#[test]
fn unknown_versions_are_refused() {
    assert!(Folders::parse(r#"{"version": 2, "paths": []}"#).is_err());
    assert!(Folders::parse("not json").is_err());
}

#[test]
fn load_falls_back_to_backup_then_keeps_the_unreadable_file() {
    let dir = temp_dir();
    let (empty, source) = Folders::load(dir.path());
    assert_eq!(source, LoadSource::Empty);
    assert!(empty.bookmarks().is_empty());

    let mut folders = Folders::default();
    folders.add_local(&local("a"), 1).unwrap();
    folders.save(dir.path()).unwrap();
    folders.add_local(&local("b"), 1).unwrap();
    folders.save(dir.path()).unwrap();
    assert_eq!(Folders::load(dir.path()), (folders.clone(), LoadSource::Main));

    std::fs::write(dir.path().join(FILE_NAME), "{broken").unwrap();
    let (from_backup, source) = Folders::load(dir.path());
    assert!(matches!(source, LoadSource::Backup { .. }));
    assert_eq!(from_backup.bookmarks().len(), 1, "the backup is the previous save");

    std::fs::write(dir.path().join("bookmarks.json.bak"), "{broken").unwrap();
    let (reset, source) = Folders::load(dir.path());
    assert!(reset.bookmarks().is_empty());
    let LoadSource::Reset { kept_as: Some(kept), .. } = source else {
        panic!("expected a reset that kept the file, got {source:?}");
    };
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "{broken");
}

#[test]
fn display_names_add_parents_until_unique() {
    let entries = vec![
        ("1".to_owned(), r"C:\a\src".to_owned(), None),
        ("2".to_owned(), r"C:\b\src".to_owned(), None),
        ("3".to_owned(), r"C:\paper".to_owned(), None),
        ("4".to_owned(), r"C:\c\paper".to_owned(), Some("Mine".to_owned())),
    ];
    let names = display_names(&entries);
    assert_eq!(names["1"], "a/src");
    assert_eq!(names["2"], "b/src");
    assert_eq!(names["3"], "paper");
    assert_eq!(names["4"], "Mine");
}
