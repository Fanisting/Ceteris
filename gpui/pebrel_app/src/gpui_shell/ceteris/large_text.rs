//! Read only paged view for text files over 2 MB (features/large-text-files.md):
//! one page in memory, a slider to move through the file. Paging rules live
//! in `ceteris::large_text`.
//!
//! Do not make this editable: saving a page would truncate the file.

use std::path::PathBuf;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Task, Window, div, px,
};

use crate::ceteris::large_text::{self, Page};
use crate::gpui_shell::prelude::*;
use crate::i18n::Message;

pub(crate) struct LargeTextView {
    path: PathBuf,
    page: Option<Page>,
    error: Option<String>,
    editor: Entity<InputState>,
    slider: Entity<SliderState>,
    load: Option<Task<()>>,
    _slider: Subscription,
}

impl LargeTextView {
    /// `len` is the file size the caller already read (it decided the file
    /// is large); the page count follows from it.
    pub(crate) fn new(
        path: PathBuf,
        len: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let language =
            crate::ceteris::file_viewer::code_file_info(&path).map_or("text", |info| info.language);
        let editor = cx.new(|cx| {
            InputState::new(window, cx).code_editor(language).line_number(true).soft_wrap(false)
        });
        let last = large_text::page_count(len).saturating_sub(1) as f32;
        let slider =
            cx.new(|_| SliderState::new().min(0.0).max(last.max(1.0)).step(1.0).default_value(0.0));
        let subscription =
            cx.subscribe_in(&slider, window, |this, _, event: &SliderEvent, window, cx| {
                if let SliderEvent::Release(value) = event {
                    this.load_page(value.start().round() as u64, window, cx);
                }
            });
        let mut this = Self {
            path,
            page: None,
            error: None,
            editor,
            slider,
            load: None,
            _slider: subscription,
        };
        this.load_page(0, window, cx);
        this
    }

    fn load_page(&mut self, index: u64, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let read =
            cx.background_executor().spawn(async move { large_text::read_page(&path, index) });
        self.load = Some(cx.spawn_in(window, async move |this, cx| {
            let result = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(page) => {
                        this.editor.update(cx, |editor, cx| {
                            editor.set_value(page.text.clone(), window, cx);
                        });
                        this.page = Some(page);
                        this.error = None;
                    },
                    Err(error) => {
                        log::error!("ceteris large text: {error}");
                        this.error = Some(error);
                    },
                }
                cx.notify();
            });
        }));
    }

    /// Reread the page on screen after the file changed.
    pub(crate) fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.page.as_ref().map_or(0, |page| page.index);
        self.load_page(index, window, cx);
    }

    fn status(&self, cx: &App) -> String {
        let language = crate::gpui_shell::config::ui_language(cx);
        if let Some(error) = &self.error {
            return language.format(Message::CeterisFilesPageFailed, &[("error", error)]);
        }
        match &self.page {
            Some(page) => language.format(
                Message::CeterisFilesLargePage,
                &[("page", &(page.index + 1).to_string()), ("count", &page.count.to_string())],
            ),
            None => language.text(Message::CeterisFilesOpening).to_owned(),
        }
    }
}

impl Render for LargeTextView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let many_pages = self.page.as_ref().is_some_and(|page| page.count > 1);
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .h(px(28.0))
                    .px_3()
                    .gap_3()
                    .items_center()
                    .flex_shrink_0()
                    .text_size(px(12.0))
                    .text_color(if self.error.is_some() {
                        cx.theme().danger
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(div().flex_shrink_0().child(self.status(cx)))
                    .when(many_pages, |bar| {
                        bar.child(div().flex_1().min_w_0().child(Slider::new(&self.slider)))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(Input::new(&self.editor).h_full().disabled(true).bordered(false)),
            )
    }
}
