use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::*;

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

#[test]
fn kinds_follow_the_electron_table() {
    assert_eq!(file_kind(Path::new("a/paper.PDF")), Some(FileKind::Pdf));
    assert_eq!(file_kind(Path::new("notes.md")), Some(FileKind::Markdown));
    assert_eq!(file_kind(Path::new("plot.png")), Some(FileKind::Image));
    assert_eq!(file_kind(Path::new("x.svg")), Some(FileKind::Image));
    for text in ["a.txt", "a.json", "a.tex", "a.do", "a.R", "a.f90", "a.ps1", "a.csv", "a.hive"] {
        assert_eq!(file_kind(Path::new(text)), Some(FileKind::Text), "{text}");
    }
    assert_eq!(file_kind(Path::new("setup.exe")), None);
    assert_eq!(file_kind(Path::new("README")), None);
}

#[test]
fn linters_attach_to_python_r_and_sql_only() {
    let linter = |name: &str| code_file_info(Path::new(name)).and_then(|info| info.linter);
    assert_eq!(linter("a.py"), Some(Linter::Ruff));
    assert_eq!(linter("a.R"), Some(Linter::Lintr));
    assert_eq!(linter("a.qmd"), Some(Linter::Lintr));
    assert_eq!(linter("a.hive"), Some(Linter::Sqlfluff));
    assert_eq!(linter("a.js"), None);
    assert!(code_file_info(Path::new("a.md")).is_some_and(|info| info.wrap));
    assert!(code_file_info(Path::new("a.csv")).is_some_and(|info| !info.wrap));
}

#[test]
fn a_list_needs_a_file() {
    assert_eq!(FileList::new(Vec::new()), None);
}

#[test]
fn open_shows_the_first_and_lists_the_rest_once() {
    let mut list = FileList::new(paths(&["a"])).unwrap();
    assert!(list.open(paths(&["b", "a", "c"])));
    assert_eq!(list.files(), paths(&["a", "b", "c"]).as_slice());
    assert_eq!(list.shown(), Path::new("b"));
    assert!(!list.open(paths(&["b"])));
    assert!(list.open(paths(&["a"])));
    assert_eq!(list.shown_index(), 0);
}

#[test]
fn removing_the_shown_file_shows_its_neighbour() {
    let mut list = FileList::new(paths(&["a", "b", "c"])).unwrap();
    assert!(list.select(1));
    assert_eq!(list.remove(Path::new("b")), Removal::ShowNeighbour(1));
    assert_eq!(list.shown(), Path::new("c"));
    assert_eq!(list.remove(Path::new("c")), Removal::ShowNeighbour(0));
    assert_eq!(list.shown(), Path::new("a"));
    assert_eq!(list.remove(Path::new("zzz")), Removal::NotListed);
    assert_eq!(list.remove(Path::new("a")), Removal::Empty);
}

#[test]
fn removing_another_file_keeps_the_shown_one() {
    let mut list = FileList::new(paths(&["a", "b", "c"])).unwrap();
    list.select(2);
    assert_eq!(list.remove(Path::new("a")), Removal::Kept);
    assert_eq!(list.shown(), Path::new("c"));
    assert_eq!(list.shown_index(), 1);
}

#[test]
fn select_ignores_the_current_and_out_of_range() {
    let mut list = FileList::new(paths(&["a", "b"])).unwrap();
    assert!(!list.select(0));
    assert!(!list.select(9));
    assert!(list.select(1));
}

#[test]
fn the_list_is_capped_and_never_drops_the_shown_file() {
    let names: Vec<String> = (0..MAX_LISTED_FILES + 5).map(|i| format!("f{i}")).collect();
    let mut list = FileList::new([PathBuf::from("keep")]).unwrap();
    list.open(names.iter().map(PathBuf::from));
    list.open([PathBuf::from("keep")]);
    list.open([PathBuf::from("last")]);
    list.open([PathBuf::from("keep")]);
    for extra in 0..5 {
        list.open([PathBuf::from(format!("more{extra}"))]);
        list.open([PathBuf::from("keep")]);
    }
    assert_eq!(list.files().len(), MAX_LISTED_FILES);
    assert_eq!(list.shown(), Path::new("keep"));
}

#[test]
fn rename_follows_files_and_folders() {
    let mut list = FileList::new(paths(&["d/a.md", "d/sub/b.md", "e.md"])).unwrap();
    list.rename(Path::new("d"), Path::new("x"));
    list.rename(Path::new("e.md"), Path::new("f.md"));
    assert_eq!(list.files(), paths(&["x/a.md", "x/sub/b.md", "f.md"]).as_slice());
}

#[test]
fn placement_by_terminals_on_screen() {
    assert_eq!(placement(0), Placement::Full);
    assert_eq!(placement(1), Placement::Half);
    assert_eq!(placement(4), Placement::Card);
}

#[test]
fn a_dragged_line_leaves_room_on_both_sides() {
    assert_eq!(file_share(700.0, 1000.0), 0.7);
    assert_eq!(file_share(-50.0, 1000.0), 0.2);
    assert_eq!(file_share(990.0, 1000.0), 0.8);
    assert_eq!(file_share(10.0, 300.0), HALF);
}

#[test]
fn pills_all_fit_or_fold_but_keep_the_shown_one() {
    let widths = [50.0, 50.0, 50.0, 50.0];
    assert_eq!(split_pills(&widths, 0, 4.0, 40.0, 1000.0), (vec![0, 1, 2, 3], vec![]));
    let (visible, hidden) = split_pills(&widths, 3, 4.0, 40.0, 160.0);
    assert_eq!(visible, vec![0, 3]);
    assert_eq!(hidden, vec![1, 2]);
    let (visible, hidden) = split_pills(&widths, 2, 4.0, 40.0, 10.0);
    assert_eq!(visible, vec![2]);
    assert_eq!(hidden, vec![0, 1, 3]);
}

#[test]
fn refresh_waits_for_two_equal_stamps() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    let read = FileStamp { len: 10, modified: Some(t0) };
    let writing = FileStamp { len: 20, modified: Some(t0 + Duration::from_secs(1)) };
    let done = FileStamp { len: 30, modified: Some(t0 + Duration::from_secs(2)) };
    let mut watch = RefreshWatch::default();
    watch.loaded(Some(read));
    assert!(!watch.poll(Some(read)));
    assert!(!watch.poll(Some(writing)));
    assert!(!watch.poll(Some(done)));
    assert!(!watch.poll(None));
    assert!(!watch.poll(Some(done)));
    assert!(watch.poll(Some(done)));
    assert!(!watch.poll(Some(done)));
    assert!(!watch.changed_since_load(Some(done)));
    assert!(watch.changed_since_load(Some(read)));
    assert!(!watch.changed_since_load(None));
}
