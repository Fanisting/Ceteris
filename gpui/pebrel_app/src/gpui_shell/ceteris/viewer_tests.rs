use std::path::PathBuf;
use std::time::Duration;

use gpui::{AppContext as _, TestAppContext, VisualTestContext};

use super::*;

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn window(cx: &mut TestAppContext) -> VisualTestContext {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::gpui_shell::math_view::register(cx);
        crate::gpui_shell::file_editor::init(cx);
    });
    let (_, window) = cx.add_window_view(|_, _| Empty);
    window.clone()
}

fn files(dir: &Path, names: &[(&str, &str)]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|(name, text)| {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            path
        })
        .collect()
}

fn shown(pane: u64, window: &mut VisualTestContext) -> Option<(PathBuf, usize)> {
    window.update(|_, cx| {
        viewer_for(pane, cx).map(|viewer| {
            let viewer = viewer.read(cx);
            (viewer.shown().to_path_buf(), viewer.files().len())
        })
    })
}

#[gpui::test]
fn pills_switch_remove_and_close_the_viewer(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &[("a.md", "# A"), ("b.txt", "bee"), ("c.py", "x = 1")]);
    let mut window = window(cx);
    window.update(|window, cx| open_beside(7, paths.clone(), window, cx));
    window.run_until_parked();
    assert_eq!(shown(7, &mut window), Some((paths[0].clone(), 3)));
    assert_eq!(shown(8, &mut window), None);

    let viewer = window.update(|_, cx| viewer_for(7, cx).unwrap());
    window.update(|window, cx| viewer.update(cx, |viewer, cx| viewer.select(1, window, cx)));
    window.run_until_parked();
    assert_eq!(shown(7, &mut window), Some((paths[1].clone(), 3)));
    let copied = window.update(|_, cx| match viewer.read(cx).copy_contents_state(cx) {
        CopyContents::Text(text) => Some(text.to_string()),
        _ => None,
    });
    assert_eq!(copied.as_deref(), Some("bee"));

    window
        .update(|window, cx| viewer.update(cx, |viewer, cx| viewer.remove(&paths[1], window, cx)));
    assert_eq!(shown(7, &mut window), Some((paths[2].clone(), 2)));
    window
        .update(|window, cx| viewer.update(cx, |viewer, cx| viewer.remove(&paths[2], window, cx)));
    window
        .update(|window, cx| viewer.update(cx, |viewer, cx| viewer.remove(&paths[0], window, cx)));
    assert_eq!(shown(7, &mut window), None);
}

#[gpui::test]
fn opening_again_joins_the_same_viewer(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &[("a.md", "# A"), ("b.json", "{}")]);
    let mut window = window(cx);
    window.update(|window, cx| open_beside(3, vec![paths[0].clone()], window, cx));
    window.update(|window, cx| open_beside(3, vec![paths[1].clone()], window, cx));
    window.run_until_parked();
    assert_eq!(shown(3, &mut window), Some((paths[1].clone(), 2)));
    window.update(|_, cx| close(3, cx));
    assert_eq!(shown(3, &mut window), None);
}

#[gpui::test]
fn a_changed_file_reloads_after_two_equal_polls(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &[("notes.txt", "one")]);
    let mut window = window(cx);
    window.update(|window, cx| open_beside(5, paths.clone(), window, cx));
    window.run_until_parked();
    std::fs::write(&paths[0], "two, longer").unwrap();
    for _ in 0..2 {
        window.executor().advance_clock(REFRESH_POLL + Duration::from_millis(10));
        window.run_until_parked();
    }
    let viewer = window.update(|_, cx| viewer_for(5, cx).unwrap());
    let text = window.update(|_, cx| match viewer.read(cx).copy_contents_state(cx) {
        CopyContents::Text(text) => text.to_string(),
        _ => String::new(),
    });
    assert_eq!(text, "two, longer");
}

#[test]
fn pdfs_show_in_app_exactly_when_a_pdf_view_is_registered() {
    assert_eq!(shows_in_app(Path::new("paper.pdf")), PDF_VIEW.is_some());
    assert!(shows_in_app(Path::new("paper.tex")));
    assert!(!shows_in_app(Path::new("setup.exe")));
}

#[gpui::test]
fn unsaved_edits_come_back_as_a_draft(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &[("draft-check.txt", "on disk")]);
    let store = crate::ceteris::text_drafts::DraftStore::in_data_dir();
    let mut window = window(cx);
    window.update(|window, cx| open_beside(9, paths.clone(), window, cx));
    window.run_until_parked();
    let viewer = window.update(|_, cx| viewer_for(9, cx).unwrap());
    let editor = window.update(|_, cx| viewer.read(cx).body.file_editor(cx).unwrap());
    window.update(|window, cx| {
        let input = editor.read(cx).editor_input().clone();
        input.update(cx, |input, cx| input.replace_all("typed, not saved", window, cx));
    });
    window.run_until_parked();
    window.update(|window, cx| viewer.update(cx, |viewer, cx| viewer.close(window, cx)));
    assert_eq!(store.load(&paths[0]).unwrap().as_deref(), Some("typed, not saved"));
    assert_eq!(std::fs::read_to_string(&paths[0]).unwrap(), "on disk");

    window.update(|window, cx| open_beside(9, paths.clone(), window, cx));
    window.run_until_parked();
    let viewer = window.update(|_, cx| viewer_for(9, cx).unwrap());
    let text = window.update(|_, cx| match viewer.read(cx).copy_contents_state(cx) {
        CopyContents::Text(text) => text.to_string(),
        _ => String::new(),
    });
    assert_eq!(text, "typed, not saved");
    store.remove(&paths[0]).unwrap();
}

#[gpui::test]
fn a_page_viewer_moves_beside_a_pane_with_its_files(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &[("a.md", "# A"), ("b.txt", "bee")]);
    let mut window = window(cx);
    let key = page::page_key(gpui::EntityId::from(5u64));
    window.update(|window, cx| open_beside(key, paths.clone(), window, cx));
    window.run_until_parked();
    window.update(|_, cx| rekey(key, 11, cx));
    assert_eq!(shown(key, &mut window), None);
    assert_eq!(shown(11, &mut window), Some((paths[0].clone(), 2)));
    let viewer = window.update(|_, cx| viewer_for(11, cx).unwrap());
    window.update(|window, cx| viewer.update(cx, |viewer, cx| viewer.close(window, cx)));
    assert_eq!(shown(11, &mut window), None, "closing uses the new key");
}

#[gpui::test]
fn a_closed_viewer_is_dropped_after_its_way_out_and_a_reopened_one_stays(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let paths = files(dir.path(), &[("a.txt", "a")]);
    let mut window = window(cx);
    let wait = |window: &mut VisualTestContext, time| {
        window.executor().advance_clock(time);
        window.run_until_parked();
    };
    let open = |window: &mut VisualTestContext| {
        window.update(|window, cx| open_beside(21, paths.clone(), window, cx));
        window.update(|_, cx| viewer_for(21, cx).unwrap().downgrade())
    };
    let old = open(&mut window);
    wait(&mut window, FOLD);
    window.update(|_, cx| close(21, cx));
    assert_eq!(shown(21, &mut window), None, "closed for everyone at once");
    wait(&mut window, FOLD / 2);
    assert!(old.upgrade().is_some(), "still sliding out");
    let new = open(&mut window);
    wait(&mut window, FOLD * 2);
    assert!(old.upgrade().is_none());
    assert_eq!(shown(21, &mut window), Some((paths[0].clone(), 1)));
    window.update(|_, cx| close(21, cx));
    wait(&mut window, FOLD * 2);
    assert!(new.upgrade().is_none());
}
