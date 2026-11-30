use gpui::{AppContext as _, TestAppContext, VisualTestContext};

use super::*;
use crate::gpui_shell::ceteris::viewer::FileViewer;

struct Empty;

impl gpui::Render for Empty {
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

fn origin() -> RemoteOrigin {
    RemoteOrigin { server: "me@box".into(), path: "/srv/app/notes.txt".into() }
}

fn viewer(pane: u64, window: &mut VisualTestContext) -> gpui::Entity<FileViewer> {
    window.update(|_, cx| viewer_for(pane, cx).unwrap())
}

#[gpui::test]
fn remote_copies_open_read_only_and_local_files_stay_editable(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    // Stub of remote_access::mirror: the copy is just a local file.
    let copy = dir.path().join("notes.txt");
    let local = dir.path().join("local.txt");
    std::fs::write(&copy, "from the server").unwrap();
    std::fs::write(&local, "mine").unwrap();
    let mut window = window(cx);
    window.update(|window, cx| open_remote_beside(21, copy.clone(), origin(), window, cx));
    window.run_until_parked();
    let viewer = viewer(21, &mut window);
    window.update(|_, cx| {
        let viewer = viewer.read(cx);
        assert_eq!(viewer.shown_remote().map(|entry| entry.origin.clone()), Some(origin()));
        let editor = viewer.body.file_editor(cx).unwrap();
        assert!(editor.read(cx).is_ceteris_read_only());
    });

    window.update(|window, cx| super::super::open_beside(21, vec![local.clone()], window, cx));
    window.run_until_parked();
    window.update(|_, cx| {
        let viewer = viewer.read(cx);
        assert!(viewer.shown_remote().is_none());
        assert!(!viewer.body.file_editor(cx).unwrap().read(cx).is_ceteris_read_only());
    });
}

#[gpui::test]
fn refresh_failures_show_and_clear_and_leave_with_the_pill(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("notes.txt");
    std::fs::write(&copy, "x").unwrap();
    let mut window = window(cx);
    window.update(|window, cx| open_remote_beside(22, copy.clone(), origin(), window, cx));
    window.run_until_parked();
    let viewer = viewer(22, &mut window);
    let state = |window: &mut VisualTestContext| {
        window.update(|_, cx| viewer.read(cx).shown_remote().map(|entry| entry.state.clone()))
    };
    let login = format!("stat: {}", crate::ssh_prompt::LOGIN_REQUIRED);
    window.update(|_, cx| set_remote_state(22, &copy, RemoteState::after_error(&login), cx));
    assert_eq!(state(&mut window), Some(RemoteState::SignInNeeded));
    window.update(|_, cx| {
        set_remote_state(22, &copy, RemoteState::after_error("connection reset"), cx);
    });
    assert_eq!(state(&mut window), Some(RemoteState::CannotRefresh("connection reset".into())));
    window.update(|_, cx| set_remote_state(22, &copy, RemoteState::Following, cx));
    assert_eq!(state(&mut window), Some(RemoteState::Following));

    window.update(|window, cx| viewer.update(cx, |viewer, cx| viewer.remove(&copy, window, cx)));
    assert!(window.update(|_, cx| viewer_for(22, cx).is_none()), "the last pill closes the viewer");
}

