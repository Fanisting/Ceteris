//! Render of the PDF viewer: toolbar (Scroll | Slides, page counter, zoom or page arrows,
//! find), the page area with its notices and find bar, and the thumbnail strip in Slides.
//!
//! Key design: render first asks for missing bitmaps (cheap when nothing changed), then
//! builds plain paint plans (`paint.rs`). Motion follows Pebrel: the mode switch slides the
//! segmented indicator (`widgets::segmented`), a slide change fades the page in
//! (`MotionRole::Fade`), the strip and the find bar enter with `MotionRole::Enter`, and
//! everything is static under reduced motion.
//!
//! Do not: start engine work here except through `pages.rs`; do not block on the lock.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, CursorStyle, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Render, StatefulInteractiveElement as _,
    Styled as _, Window, canvas, div, hsla, px,
};

use super::input::SCROLLBAR_HIT;
use super::paint::{self, PagePaint, Plan};
use super::{
    CloseFind, CopySelection, KEY_CONTEXT, OPENING_NOTICE_DELAY, OpenFind, PdfView, PdfViewMode,
    SelectAllText, ZoomIn, ZoomOut, ZoomReset,
};
use crate::ceteris::pdf::layout::{self, Area};
use crate::ceteris::pdf::slides::THUMB_HEIGHT;
use crate::gpui_shell::prelude::*;
use crate::i18n::Message;

/// Stage behind a slide and the strip: dark in every theme, as in the Electron build.
const SLIDE_STAGE: Hsla = Hsla { h: 0.0, s: 0.0, l: 0.11, a: 1.0 };
const STRIP_BACKGROUND: Hsla = Hsla { h: 0.0, s: 0.0, l: 0.08, a: 1.0 };
/// Strip height: thumbnails plus a margin above and below.
const STRIP_HEIGHT: f32 = THUMB_HEIGHT + 2.0 * 8.0;
/// Scroll bar thickness and its distance from the edge.
const BAR_THICKNESS: f32 = 6.0;
const BAR_INSET: f32 = 3.0;

impl PdfView {
    /// Selection and find rectangles of `page` drawn at `area` with `scale`.
    fn highlights(
        &mut self,
        page: usize,
        area: Area,
        scale: f32,
        cx: &Context<Self>,
    ) -> Vec<(Area, Hsla)> {
        let theme = cx.theme();
        let (hit, current, selected) = (
            theme.warning.opacity(0.35),
            theme.primary.opacity(0.45),
            theme.selection.opacity(0.6),
        );
        let to_area = |rect: ceteris_mupdf::Rect| Area {
            x: area.x + rect.x as f32 * scale,
            y: area.y + rect.y as f32 * scale,
            width: (rect.width as f32 * scale).max(1.0),
            height: (rect.height as f32 * scale).max(1.0),
        };
        let mut out: Vec<(Area, Hsla)> = self
            .find_rects(page)
            .into_iter()
            .map(|(rect, is_current)| (to_area(rect), if is_current { current } else { hit }))
            .collect();
        if let Some(text) = self.page_text(page)
            && let Some(range) = self.selection.page_range(page, text.len())
        {
            out.extend(text.rects(range).into_iter().map(|rect| (to_area(rect), selected)));
        }
        out
    }

    fn body_plan(&mut self, cx: &Context<Self>) -> (Plan, Vec<(Area, String)>) {
        let theme = cx.theme();
        let mut plan = Plan {
            background: None,
            sheet: gpui::white(),
            border: theme.border,
            pages: Vec::new(),
            scrollbars: Vec::new(),
        };
        let mut notes = Vec::new();
        let (width, height) = self.body_size();
        let language = crate::gpui_shell::config::ui_language(cx);
        let mut add_page = |view: &mut Self, page: usize, area: Area, scale: f32| {
            let highlights = view.highlights(page, area, scale, cx);
            let error = view.doc.as_ref().and_then(|doc| doc.broken[page].clone());
            let error = error.or_else(|| view.pages[page].error.clone());
            if let Some(error) = error {
                notes.push((
                    area,
                    language.format(
                        Message::CeterisPdfPageBroken,
                        &[("page", &(page + 1).to_string()), ("error", &error)],
                    ),
                ));
            }
            plan.pages.push(PagePaint {
                area,
                image: view.pages[page].image.clone(),
                highlights,
                outline: None,
            });
        };
        match self.mode {
            PdfViewMode::Scroll => {
                let Some(layout) = self.scroll_layout() else { return (plan, notes) };
                for page in layout.visible(self.scroll_y, height) {
                    let mut area = layout.page_area(page);
                    area.x -= self.scroll_x;
                    area.y -= self.scroll_y;
                    add_page(self, page, area, layout.scale);
                }
                let color = theme.scrollbar_thumb;
                if let Some((start, length)) =
                    layout::scrollbar_thumb(height, layout.content_height(), self.scroll_y)
                {
                    plan.scrollbars.push((
                        Area {
                            x: width - BAR_THICKNESS - BAR_INSET,
                            y: start,
                            width: BAR_THICKNESS,
                            height: length,
                        },
                        color,
                    ));
                }
                if let Some((start, length)) =
                    layout::scrollbar_thumb(width, layout.content_width(), self.scroll_x)
                {
                    plan.scrollbars.push((
                        Area {
                            x: start,
                            y: height - BAR_THICKNESS - BAR_INSET,
                            width: length,
                            height: BAR_THICKNESS,
                        },
                        color,
                    ));
                }
            },
            PdfViewMode::Slides => {
                plan.background = Some(SLIDE_STAGE);
                plan.border = SLIDE_STAGE;
                let page = self.slide;
                if let Some((area, scale)) = self.slide_fit(page) {
                    add_page(self, page, area, scale);
                }
            },
        }
        (plan, notes)
    }

    fn strip_plan(&self, cx: &Context<Self>) -> Plan {
        let theme = cx.theme();
        let mut plan = Plan {
            background: Some(STRIP_BACKGROUND),
            sheet: gpui::white(),
            border: hsla(0.0, 0.0, 0.3, 1.0),
            pages: Vec::new(),
            scrollbars: Vec::new(),
        };
        let Some(strip) = self.thumb_strip() else { return plan };
        for page in strip.wanted(self.strip_scroll, self.strip_width()) {
            let (left, width) = strip.thumb(page);
            plan.pages.push(PagePaint {
                area: Area {
                    x: left - self.strip_scroll,
                    y: (STRIP_HEIGHT - THUMB_HEIGHT) / 2.0,
                    width,
                    height: THUMB_HEIGHT,
                },
                image: self.thumbs[page].image.clone(),
                highlights: Vec::new(),
                outline: (page == self.slide).then_some((theme.primary, 2.0)),
            });
        }
        plan
    }

    fn render_toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        let t = |message| language.text(message);
        let (page, total) = self.page();
        let slides = self.mode == PdfViewMode::Slides;
        let theme = cx.theme().clone();
        let mode_button = |id: &'static str, mode: PdfViewMode, label: Message| {
            Button::new(id)
                .ghost()
                .xsmall()
                .label(t(label))
                .on_click(cx.listener(move |view, _, _, cx| view.switch_mode(mode, cx)))
        };
        let modes = h_flex()
            .p(px(2.0))
            .rounded(crate::gpui_shell::ceteris::look::block_radius())
            .bg(theme.muted)
            .child(crate::gpui_shell::widgets::segmented::SegmentedRow::new(
                "ceteris-pdf-mode",
                usize::from(slides),
                h_flex().h(px(22.0)).children([
                    mode_button(
                        "ceteris-pdf-scroll",
                        PdfViewMode::Scroll,
                        Message::CeterisPdfModeScroll,
                    ),
                    mode_button(
                        "ceteris-pdf-slides",
                        PdfViewMode::Slides,
                        Message::CeterisPdfModeSlides,
                    ),
                ]),
                // The thumb sits 2 px inside the control: 10 - 2, the row radius.
                div().rounded(crate::gpui_shell::ceteris::look::item_radius()).bg(theme.background),
            ));
        let counter = (total > 0).then(|| {
            language.format(
                Message::CeterisPdfPageCount,
                &[("page", &(page + 1).to_string()), ("total", &total.to_string())],
            )
        });
        let icon = |id: &'static str, icon: IconName, tip: Message| {
            Button::new(id).ghost().size(px(26.0)).icon(icon).tooltip(t(tip))
        };
        let zoom_label = self
            .layout
            .as_ref()
            .map(|(_, layout)| format!("{:.0}%", layout.scale * 100.0))
            .unwrap_or_default();
        h_flex()
            .id("ceteris-pdf-toolbar")
            .h(px(34.0))
            .px(px(8.0))
            .gap(px(4.0))
            .flex_shrink_0()
            .border_b_1()
            .border_color(theme.border)
            .text_size(px(12.0))
            .text_color(theme.muted_foreground)
            .child(modes)
            .child(div().flex_1())
            .when(slides, |bar| {
                bar.child(
                    icon(
                        "ceteris-pdf-previous",
                        IconName::ChevronLeft,
                        Message::CeterisPdfPreviousPage,
                    )
                    .disabled(page == 0)
                    .on_click(cx.listener(|view, _, _, cx| view.step_page(-1, cx))),
                )
            })
            .children(counter.map(|text| div().min_w(px(56.0)).text_center().child(text)))
            .when(slides, |bar| {
                bar.child(
                    icon("ceteris-pdf-next", IconName::ChevronRight, Message::CeterisPdfNextPage)
                        .disabled(page + 1 >= total)
                        .on_click(cx.listener(|view, _, _, cx| view.step_page(1, cx))),
                )
            })
            .when(!slides, |bar| {
                bar.child(
                    icon("ceteris-pdf-zoom-out", IconName::Minus, Message::CeterisPdfZoomOut)
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.set_zoom(view.zoom / layout::BUTTON_ZOOM_STEP, cx)
                        })),
                )
                .child(div().min_w(px(40.0)).text_center().child(zoom_label))
                .child(
                    icon("ceteris-pdf-zoom-in", IconName::Plus, Message::CeterisPdfZoomIn)
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.set_zoom(view.zoom * layout::BUTTON_ZOOM_STEP, cx)
                        })),
                )
                .child(
                    icon("ceteris-pdf-fit", IconName::Maximize, Message::CeterisPdfFitWidth)
                        .on_click(cx.listener(|view, _, _, cx| view.set_zoom(1.0, cx))),
                )
            })
            .child(
                icon("ceteris-pdf-find-open", IconName::Search, Message::CeterisPdfFind)
                    .on_click(cx.listener(|view, _, window, cx| view.open_find(window, cx))),
            )
            .into_any_element()
    }

    /// Opening, failure and "Cannot refresh" notices.
    fn render_status(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme().clone();
        let name = self.title();
        if let Some(error) = self.refresh_error.clone() {
            return Some(
                div()
                    .id("ceteris-pdf-refresh-failed")
                    .absolute()
                    .bottom(px(10.0))
                    .left(px(10.0))
                    .max_w(px(520.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(crate::gpui_shell::ceteris::look::MENU_RADIUS))
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .text_size(px(12.0))
                    .text_color(theme.foreground)
                    .cursor_pointer()
                    .child(language.format(Message::CeterisPdfRefreshFailed, &[("error", &error)]))
                    .on_click(cx.listener(|view, _, _, cx| view.reload(cx)))
                    .into_any_element(),
            );
        }
        let centered = |child: AnyElement| {
            v_flex()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .p(px(24.0))
                .text_size(px(13.0))
                .text_color(theme.muted_foreground)
                .child(child)
        };
        if let Some(error) = self.open_error.clone() {
            return Some(
                centered(
                    div()
                        .max_w(px(560.0))
                        .child(language.format(
                            Message::CeterisPdfOpenFailed,
                            &[("name", &name), ("error", &error)],
                        ))
                        .into_any_element(),
                )
                .child(
                    Button::new("ceteris-pdf-retry")
                        .small()
                        .label(language.text(Message::CeterisPdfRetry))
                        .on_click(cx.listener(|view, _, _, cx| view.reload(cx))),
                )
                .into_any_element(),
            );
        }
        if self.doc.as_ref().is_some_and(|doc| doc.sizes.is_empty()) {
            return Some(
                centered(language.text(Message::CeterisPdfNoPages).into_any_element())
                    .into_any_element(),
            );
        }
        let slow = self.opening_since.is_some_and(|since| since.elapsed() >= OPENING_NOTICE_DELAY);
        (self.doc.is_none() && slow).then(|| {
            // The view keeps its own delay (OPENING_NOTICE_DELAY), so the loader shows at once.
            centered(
                crate::gpui_shell::ceteris::shape_loader::ShapeLoader::new(
                    "ceteris-pdf-opening",
                    48.0,
                )
                .contained()
                .label(language.text(Message::CeterisPdfOpening))
                .delay(std::time::Duration::ZERO)
                .into_any_element(),
            )
            .into_any_element()
        })
    }
}

impl Render for PdfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.device_scale = window.scale_factor();
        self.flush_drops(window);
        self.clamp_scroll();
        self.request_pages(cx);
        self.request_thumbs(cx);
        #[cfg(debug_assertions)]
        if self.doc.is_some()
            && self.body_size().0 > 0.0
            && let Some(steps) = self.dev_steps.take()
        {
            self.apply_dev_steps(&steps, window, cx);
            self.request_pages(cx);
        }
        let slides = self.mode == PdfViewMode::Slides;
        let reduced = cx.reduce_motion();
        let (plan, notes) = self.body_plan(cx);
        let view = cx.entity().downgrade();
        let (store, prepaint_view) = (self.body.clone(), view.clone());
        let body_canvas = canvas(
            move |bounds, _, cx| paint::record_bounds(&store, bounds, &prepaint_view, cx),
            move |bounds, (), window, _| {
                paint::paint(plan, bounds, window);
                paint::listen_for_drag(view, window);
            },
        )
        .absolute()
        .inset_0();
        let pages = if slides && !reduced {
            let role = crate::motion::MotionRole::Fade.spec();
            div()
                .absolute()
                .inset_0()
                .child(body_canvas)
                .with_animation(
                    ("ceteris-pdf-slide", self.slide_epoch),
                    Animation::new(role.duration).with_easing(move |t| role.easing.sample(t)),
                    |stage, t| stage.opacity(0.35 + 0.65 * t),
                )
                .into_any_element()
        } else {
            body_canvas.into_any_element()
        };
        let theme = cx.theme().clone();
        let notes = notes.into_iter().map(|(area, text)| {
            div()
                .absolute()
                .left(px(area.x + 12.0))
                .top(px(area.y + 12.0))
                .max_w(px((area.width - 24.0).max(80.0)))
                .text_size(px(12.0))
                .text_color(theme.danger)
                .child(text)
        });
        let find_bar = self.render_find_bar(cx);
        let status = self.render_status(cx);
        let toolbar = self.render_toolbar(cx);
        let (width, _) = self.body_size();
        let body = div()
            .id("ceteris-pdf-body")
            .debug_selector(|| "ceteris-pdf-body".to_owned())
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .when(slides, |body| body.bg(SLIDE_STAGE))
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_body_down))
            .on_scroll_wheel(cx.listener(Self::on_body_wheel))
            .child(pages)
            .children(notes)
            .children(status)
            .children(find_bar)
            // Arrow cursor over the scroll bar strip.
            .when(!slides && width > SCROLLBAR_HIT, |body| {
                body.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .w(px(SCROLLBAR_HIT))
                        .cursor(CursorStyle::Arrow),
                )
            });
        let strip = slides.then(|| {
            let plan = self.strip_plan(cx);
            let (store, view) = (self.strip.clone(), cx.entity().downgrade());
            let strip = div()
                .id("ceteris-pdf-strip")
                .debug_selector(|| "ceteris-pdf-strip".to_owned())
                .relative()
                .flex_shrink_0()
                .h(px(STRIP_HEIGHT))
                .overflow_hidden()
                .bg(STRIP_BACKGROUND)
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(Self::on_strip_down))
                .on_scroll_wheel(cx.listener(Self::on_strip_wheel))
                .child(
                    canvas(
                        move |bounds, _, cx| paint::record_bounds(&store, bounds, &view, cx),
                        move |bounds, (), window, _| paint::paint(plan, bounds, window),
                    )
                    .absolute()
                    .inset_0(),
                );
            if reduced {
                return strip.into_any_element();
            }
            let role = crate::motion::MotionRole::Enter.spec();
            strip
                .with_animation(
                    "ceteris-pdf-strip-enter",
                    Animation::new(role.duration).with_easing(move |t| role.easing.sample(t)),
                    |strip, t| strip.opacity(t).h(px(STRIP_HEIGHT * (0.6 + 0.4 * t))),
                )
                .into_any_element()
        });
        div()
            .id("ceteris-pdf")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .on_action(cx.listener(|view, _: &CopySelection, _, cx| view.copy_selection(cx)))
            .on_action(cx.listener(|view, _: &SelectAllText, _, cx| view.select_all(cx)))
            .on_action(cx.listener(|view, _: &OpenFind, window, cx| view.open_find(window, cx)))
            .on_action(cx.listener(|view, _: &CloseFind, window, cx| {
                if view.find.open {
                    view.close_find(window, cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|view, _: &ZoomIn, _, cx| {
                view.set_zoom(view.zoom * layout::BUTTON_ZOOM_STEP, cx)
            }))
            .on_action(cx.listener(|view, _: &ZoomOut, _, cx| {
                view.set_zoom(view.zoom / layout::BUTTON_ZOOM_STEP, cx)
            }))
            .on_action(cx.listener(|view, _: &ZoomReset, _, cx| view.set_zoom(1.0, cx)))
            .child(toolbar)
            .child(body)
            .children(strip)
    }
}
