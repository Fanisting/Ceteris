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
    let offers_download = |window: &mut VisualTestContext| {
        window.update(|_, cx| viewer.update(cx, |viewer, cx| viewer.render_download(cx).is_some()))
    };
    assert!(offers_download(&mut window));

    window.update(|window, cx| super::super::open_beside(21, vec![local.clone()], window, cx));
    window.run_until_parked();
    window.update(|_, cx| {
        let viewer = viewer.read(cx);
        assert!(viewer.shown_remote().is_none());
        assert!(!viewer.body.file_editor(cx).unwrap().read(cx).is_ceteris_read_only());
    });
    assert!(!offers_download(&mut window), "a local file is already here");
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

/// A one page PDF with computed xref offsets.
fn tiny_pdf(text: &str) -> Vec<u8> {
    let content = format!("BT /F1 18 Tf 72 700 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [4 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out += &format!("{} 0 obj\n{object}\nendobj\n", index + 1);
    }
    let xref = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        out += &format!("{offset:010} 00000 n \n");
    }
    out += &format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.into_bytes()
}

#[gpui::test]
fn a_recopied_remote_pdf_keeps_its_view_so_page_and_zoom_stay(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("paper.pdf");
    std::fs::write(&copy, tiny_pdf("first")).unwrap();
    let mut window = window(cx);
    let pdf_origin = RemoteOrigin { server: "me@box".into(), path: "/srv/paper.pdf".into() };
    window
        .update(|window, cx| open_remote_beside(23, copy.clone(), pdf_origin.clone(), window, cx));
    window.run_until_parked();
    let viewer = viewer(23, &mut window);
    let view_id = |window: &mut VisualTestContext| {
        window.update(|_, cx| match &viewer.read(cx).body {
            super::super::Body::Pdf { handle } => handle.view.entity_id(),
            _ => panic!("a PDF body"),
        })
    };
    let before = view_id(&mut window);
    // A recopy replaces the file whole, then the remote view reopens nothing
    // new: the viewer's poll and a repeated open must both keep the view.
    let part = dir.path().join(".paper.pdf.part");
    std::fs::write(&part, tiny_pdf("second, longer")).unwrap();
    std::fs::rename(&part, &copy).unwrap();
    for _ in 0..2 {
        window
            .executor()
            .advance_clock(super::super::REFRESH_POLL + std::time::Duration::from_millis(10));
        window.run_until_parked();
    }
    window.update(|window, cx| open_remote_beside(23, copy.clone(), pdf_origin, window, cx));
    window.run_until_parked();
    assert_eq!(view_id(&mut window), before, "the PDF view must survive a recopy");
}
