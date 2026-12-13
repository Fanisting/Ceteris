//! 自定义标题栏里的横向标签布局。
//!
//! 这里只负责同一组 workspace tab 的第二种呈现；激活、关闭、重命名、排序
//! 与 dock 都调用 `NebulaWorkspace` 既有动作，不维护平行状态。

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Context, FontWeight, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, Length, MouseButton, MouseDownEvent, ObjectFit,
    ParentElement as _, ScrollWheelEvent, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Window, div, img, px,
};

use crate::gpui_shell::prelude::*;
use crate::gpui_shell::terminal::view::SidebarActivity;
use crate::gpui_shell::widgets::toolbar_button;
use crate::i18n::{Message, UiLanguage};

use super::window_titlebar::title_bar_right_controls;
use super::{
    NebulaWorkspace, TAB_LABEL_ICON_SIZE, TAB_LABEL_ICON_W, TabDrag,
    TabDragAxis, TabPresentation, pane_header, title_bar_panel_controls,
};

/// 与顶部模式正文卡片的 `px_2` 左边距同源，让首个 tab 和终端左缘对齐。
pub(crate) const TOP_TAB_LEFT_INSET: f32 = 8.0;
/// 单个 tab 的最小宽。WT 的 TabView 同一条取舍：标签**不压到读不出来**，
/// 宁可溢出让用户翻页。120 曾经是下限，但分屏 tab 的行首 2×2 图标 + 尾部
/// 数量胶囊各要 20 多像素，120 里标题只剩两三个字符（实测挤成 `te`）。
/// 翻页按钮到位之后，早一点溢出比早一点读不出来划算。
const TOP_TAB_MIN_W: f32 = 160.0;
const TOP_TAB_MAX_W: f32 = 220.0;
const TOP_TAB_GAP: f32 = 4.0;
const TOP_TAB_STATUS_W: f32 = 28.0;
/// Height of every block in the tab row: the tabs, other windows' tabs, the
/// quick launch box and the + button (option B: controls share one height and
/// centre line). 28 fits the 34 px row of standard density and the 32 px row
/// of compact density with room for the active tab's triangle above it.
pub(super) const TOP_PILL_H: f32 = 28.0;
/// What the tab row keeps besides the tab viewport: its two insets and the
/// + button. The Ceteris items (shelf box, other windows' tabs, the
/// quick launch box) come from `ceteris_strip_extras_w`.
pub(super) const TOP_STRIP_RESERVED_W: f32 = TOP_TAB_LEFT_INSET * 2.0 + TOP_PILL_H;

/// Height of the tab row in the main panel: the tabs plus a 3 px margin above
/// and below, 40 px at standard density like Electron's `.tab-bar`.
pub(super) fn top_strip_height(density: pebrel_settings::DensityName) -> f32 {
    super::tab_scroll::tab_row_height(density) + 6.0
}
/// 溢出翻页按钮（WT 的 TabView 在 tab 溢出时于两端给 `‹ ›`）单枚占的宽。
const TOP_TAB_NUDGE_W: f32 = 22.0;
/// 拖拽越界自动滚的触发带宽：指针进到视口左/右这么近就开始滚。
const TOP_TAB_EDGE_BAND: f32 = 24.0;

fn tab_width(viewport_w: f32, count: usize) -> f32 {
    tab_width_for_share(viewport_w, count as f32)
}

/// [`tab_width`] while tabs enter or leave: `share` counts a moving tab as
/// the fraction of it that is there (`top_tab_motion`).
fn tab_width_for_share(viewport_w: f32, share: f32) -> f32 {
    if share <= f32::EPSILON || viewport_w <= 1.0 {
        return TOP_TAB_MAX_W;
    }
    (viewport_w / share).clamp(TOP_TAB_MIN_W, TOP_TAB_MAX_W)
}

fn tab_strip_width(tab_w: f32, count: usize) -> f32 {
    tab_strip_width_for_share(tab_w, count as f32)
}

/// [`tab_strip_width`] while tabs enter or leave. A moving tab also pulls in
/// its gap by the part of it that is missing (a negative right margin), so the
/// laid out row is exactly this wide.
fn tab_strip_width_for_share(tab_w: f32, share: f32) -> f32 {
    tab_w * share + TOP_TAB_GAP * (share - 1.0).max(0.0)
}

/// tab 条是否装不下。装不下才画翻页按钮，也才允许自动滚。
fn strip_overflows(strip_w: f32, capacity_w: f32) -> bool {
    strip_w > capacity_w + 0.5
}

/// GPUI 横向滚动偏移是 ≤ 0（内容向左移）。
/// 可滚范围因此是 `[-(strip - viewport), 0]`。
fn clamp_strip_offset(x: f32, strip_w: f32, viewport_w: f32) -> f32 {
    let max = (strip_w - viewport_w).max(0.0);
    x.clamp(-max, 0.0)
}

/// 一次翻页：`dir` 为 -1 向左（露出前面的 tab）、+1 向右。
fn nudge_offset(x: f32, step: f32, dir: f32, strip_w: f32, viewport_w: f32) -> f32 {
    clamp_strip_offset(x - dir * step, strip_w, viewport_w)
}

/// 已经贴住某一端时按钮要灰掉——一枚点了没反应的箭头比没有箭头更让人怀疑
/// 是不是卡了。
fn at_strip_start(x: f32) -> bool {
    x >= -0.5
}

fn at_strip_end(x: f32, strip_w: f32, viewport_w: f32) -> bool {
    x <= -(strip_w - viewport_w).max(0.0) + 0.5
}

/// 顶部加号的生产调用点与鼠标测试共用同一个元素构造，避免测试只证明
/// `title_bar_panel_controls` 本身，却漏掉真实按钮没有接入它。
pub(super) fn top_new_tab_control(
    language: UiLanguage,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Div {
    // Ceteris: a filled button, so it reads apart from the quick launch box
    // beside it; it opens the new tab page (shells and agents).
    title_bar_panel_controls().h_auto().child(
        Button::new("top-new-tab")
            .icon(IconName::Plus)
            .secondary()
            // The box only: `with_size` would also scale the icon.
            .size(px(TOP_PILL_H))
            .tooltip(language.text(Message::CeterisSidebarNewTab))
            .on_click(on_click),
    )
}

/// 紧邻 TabView 的操作按钮占满同一条标签行，再在槽内居中 32px 按钮。
/// 外层仍贴标题栏底边，tab 与正文相接的既有布局不变。
pub(super) fn top_tab_action_slot(height: Length, child: impl gpui::IntoElement) -> gpui::Div {
    h_flex().h(height).items_center().child(child)
}

impl NebulaWorkspace {
    /// Shell 面板缓存打开时的候选；导入后只刷新现有面板，关闭态下次打开会读盘。
    pub(super) fn refresh_shell_if_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shell_picker_open {
            self.open_shell_palette(window, cx);
        }
    }

    /// Ceteris title bar with tabs on top (Electron's `window-chrome`): the
    /// name and the Local badge on the left, the tool buttons on the right.
    /// The tabs live in their own row in the main panel, see
    /// [`Self::render_top_tab_strip`].
    pub(super) fn render_top_title_bar(
        &self,
        settings_active: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let link_badge = crate::gpui_shell::ceteris::link_badge::render(self, cx).into_any_element();
        let port_forward_button = self.render_port_forward_button(cx);
        let language = crate::gpui_shell::config::ui_language(cx);
        h_flex()
            .size_full()
            .min_w_0()
            .items_center()
            .child(crate::gpui_shell::ceteris::titlebar::top_tabs_app_name(Some(link_badge)))
            .child(div().h_full().flex_1().min_w_0())
            .child(
                title_bar_right_controls()
                    .child(self.render_terminal_find_button(settings_active, cx))
                    .child(
                        toolbar_button(
                            "top-toggle-command-manager",
                            Icon::new(Icon::empty())
                                .path(crate::gpui_shell::assets::nav::COMMAND_MANAGER),
                            false,
                        )
                            .debug_selector(|| "command-manager-toggle".into())
                            .selected(self.command_manager_open)
                            .when(self.command_manager_open, |button| {
                                crate::gpui_shell::theme::selected_glass(button, cx)
                            })
                            .tooltip(language.text(Message::ChromeCommandList))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_command_manager(window, cx);
                            })),
                    )
                    .when_some(port_forward_button, |controls, button| controls.child(button))
                    .child(self.render_right_sidebar_button(settings_active, cx)),
            )
            .into_any_element()
    }

    /// The tab row at the top of the main panel (Electron's `.tab-bar` inside
    /// `.main-pane`): the shelf box, the tabs, other windows' tabs, the quick
    /// launch box, + and the menu. Its width is the panel's, from
    /// [`Self::ceteris_top_strip_span`].
    pub(super) fn render_top_tab_strip(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let row_height: Length = px(super::tab_scroll::tab_row_height(self.density)).into();
        let language = crate::gpui_shell::config::ui_language(cx);
        let strip_line = crate::gpui_shell::theme::card_divider_color(cx);
        // Ceteris layout: no line under the tabs, so the panel is one plain
        // block (Electron's `.tab-bar` has no bottom border).
        let strip_underline = !self.ceteris_top_sidebar(cx);
        // Ceteris wave and burst need `cx` mutably, so they are built before the theme borrows.
        let mut ceteris_decor: Vec<_> = (0..self.top_tab_count())
            .map(|ix| {
                let active = !self.settings_open && ix == self.active;
                let mut decor = self.ceteris_tab_decor(ix, active, window, cx);
                if active {
                    decor.push(super::ceteris_tab_items::active_tab_triangle(cx));
                }
                decor
            })
            .collect();
        // Ceteris: the shelf's grey box at the start of the strip (ADR-036).
        let ceteris_shelf_box = crate::gpui_shell::ceteris::shelf_box::render(cx);
        // Ceteris: the ghost tab (quick launch) at the end of the strip.
        // Ceteris: tabs, the quick launch box and other windows' tabs share
        // one block height.
        let pill_h = TOP_PILL_H;
        let ceteris_ghost =
            crate::gpui_shell::ceteris::folder_sidebar::rows::top_ghost(self, pill_h, cx);
        // Ceteris: tabs held by other windows, greyed; a click focuses them.
        let ceteris_other_tabs = super::ceteris_tab_items::other_window_tabs(self, cx);
        // Built before the theme borrows `cx`: room for the items above.
        let ceteris_extras_w = self.ceteris_strip_extras_w(cx);
        let (_, tab_capacity_w) = self.ceteris_top_strip_capacity(window, ceteris_extras_w, cx);
        // Ceteris Silk motion (`top_tab_motion.rs`), worked out before the theme
        // borrows `cx`: a tab entering or leaving counts as the share of it that
        // is there, so its neighbours resize smoothly.
        let motion_now = std::time::Instant::now();
        let motion_still = cx.reduce_motion() || crate::gpui_shell::config::tab_reveal_instant(cx);
        let arrivals: Vec<f32> = (0..self.top_tab_count())
            .map(|ix| {
                let born = self.tab_meta.get(ix).and_then(|meta| meta.born);
                if motion_still { 1.0 } else { super::top_tab_motion::arrival(born, motion_now) }
            })
            .collect();
        let leaving = self
            .leaving_tab
            .as_ref()
            .filter(|leaving| !motion_still && !leaving.gone(motion_now))
            .map(|leaving| (leaving.ix, leaving.share(motion_now), leaving.title.clone()));
        if arrivals.iter().any(|arrival| *arrival < 1.0) || leaving.is_some() {
            window.request_animation_frame();
        }
        let tab_share = arrivals.iter().sum::<f32>() + leaving.as_ref().map_or(0.0, |l| l.1);
        let tab_w = tab_width_for_share(tab_capacity_w, tab_share);
        let pitch = tab_w + TOP_TAB_GAP;
        let drag = self
            .tab_drag
            .as_ref()
            .filter(|drag| drag.active && drag.axis == TabDragAxis::Horizontal)
            .map(|drag| (drag.source, Self::drag_slot(drag, self.tabs.len()), drag.offset));
        // Tabs making way for a dragged tab glide there and back.
        let make_way: Vec<f32> = match drag {
            Some((source, target, _)) => (0..self.top_tab_count())
                .map(|ix| {
                    let shift = if source < target && ix > source && ix <= target {
                        -pitch
                    } else if source > target && ix >= target && ix < source {
                        pitch
                    } else {
                        0.0
                    };
                    crate::gpui_shell::motion::glide(
                        window,
                        cx,
                        ("top-tab-make-way", ix),
                        0.0,
                        shift,
                        crate::gpui_shell::motion::ENTER,
                    )
                })
                .collect(),
            None => Vec::new(),
        };
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        // No fill behind the active tab, so its text is the plain foreground.
        let active_fg = theme.foreground;
        let hover_bg = theme.list_hover;
        let dark = theme.is_dark();
        let settings = cx.try_global::<crate::gpui_shell::config::Settings>();
        let tab_close_visible = settings.map(|settings| settings.tab_close_visible).unwrap_or(true);
        let chrome_family = theme.font_family.clone();
        let metadata_family = theme.mono_font_family.clone();
        let symbol_family: SharedString = crate::font_install::SYMBOL_FONT_FAMILY.into();
        let label_px = settings.map(|settings| settings.ui_font_size_px).unwrap_or(15.0);
        // Moving tabs count as their share here too, so the visible strip and
        // the buttons after it glide with them instead of jumping.
        let strip_w = tab_strip_width_for_share(tab_w, tab_share);
        // 溢出时两端各让出一枚翻页按钮。这个反馈是单调的：`tab_w` 已被
        // `TOP_TAB_MIN_W` 钳死，扣掉按钮宽只会让溢出更成立，不会在"画了按钮
        // → 不溢出了 → 撤掉按钮"之间抖。
        let overflow = strip_overflows(strip_w, tab_capacity_w);
        let tab_viewport_w = if overflow {
            (tab_capacity_w - TOP_TAB_NUDGE_W * 2.0).max(TOP_TAB_MIN_W)
        } else {
            strip_w.min(tab_capacity_w)
        };
        let scroll_x = f32::from(self.top_tabs_scroll.offset().x);
        let mut items = (0..self.top_tab_count())
            .map(|ix| {
                let settings_navigation = self.settings_tab_open && ix == self.tabs.len();
                let active = if settings_navigation {
                    self.settings_open
                } else {
                    !self.settings_open && ix == self.active
                };
                let TabPresentation {
                    title,
                    tooltip,
                    is_settings,
                    activity,
                    logo_image,
                    logo_pending,
                    program_glyph,
                    shell_tag,
                    color,
                    renaming,
                    pane_count,
                    local_administrator,
                } = self.top_tab_presentation(ix, cx, dark);
                let hover_group: SharedString = format!("top-tab-hover-{ix}").into();
                let cross_window_drag = self.cross_window_drag_payload(ix, cx);
                let status_color = if active { active_fg } else { muted };
                let status_width = Self::shell_status_width(
                    window,
                    shell_tag.as_ref(),
                    &metadata_family,
                    label_px * 0.8,
                    TOP_TAB_STATUS_W,
                    tab_w * 0.4,
                );
                let resting_status: Option<gpui::AnyElement> = match activity {
                    SidebarActivity::Running => {
                        let (track, head) =
                            crate::gpui_shell::theme::sidebar_spinner_colors(cx, active);
                        Some(Self::spinner(self.spinner_phase, track, head, cx.weak_entity()).into_any_element())
                    },
                    SidebarActivity::Paused => Some(
                        Icon::new(IconName::Pause)
                            .xsmall()
                            .text_color(theme.warning)
                            .into_any_element(),
                    ),
                    SidebarActivity::Done => Some(
                        div().size(px(6.0)).rounded_full().bg(theme.primary).into_any_element(),
                    ),
                    SidebarActivity::Completed => Some(
                        Icon::new(IconName::Check)
                            .xsmall()
                            .text_color(theme.success)
                            .into_any_element(),
                    ),
                    SidebarActivity::CommandFailed => Some(
                        Icon::new(IconName::TriangleAlert)
                            .xsmall()
                            .text_color(theme.danger)
                            .into_any_element(),
                    ),
                    SidebarActivity::WaitingInput => Some(
                        Self::waiting_hand(label_px, theme.primary)
                            .into_any_element(),
                    ),
                    SidebarActivity::Attention => Some(
                        Self::waiting_hand(label_px, theme.warning)
                            .into_any_element(),
                    ),
                    SidebarActivity::Failed => Some(
                        Icon::new(IconName::CircleX)
                            .xsmall()
                            .text_color(theme.danger)
                            .into_any_element(),
                    ),
                    SidebarActivity::Idle => shell_tag.map(|tag| {
                        Self::shell_status_label(
                            tag,
                            metadata_family.clone(),
                            label_px * 0.8,
                            status_color,
                        )
                        .into_any_element()
                    }),
                };
                let strip = color.map(|color| gpui::Rgba {
                    r: color.r as f32 / 255.0,
                    g: color.g as f32 / 255.0,
                    b: color.b as f32 / 255.0,
                    a: 1.0,
                });
                let dragged = drag.is_some_and(|(source, _, _)| ix == source);
                let shift = make_way.get(ix).copied().unwrap_or(0.0);
                let arrival = arrivals.get(ix).copied().unwrap_or(1.0);

                let ceteris_decor = std::mem::take(&mut ceteris_decor[ix]);
                let row = h_flex()
                    .id(("top-tab", ix))
                    .children(ceteris_decor)
                    .when_some(tooltip, |row, text| row.tooltip(move |window, cx| {
                        super::tab_presentation::tooltip(text.clone(), window, cx)
                    }))
                    .debug_selector(|| format!("top-tab-{ix}"))
                    .group(hover_group.clone())
                    .relative()
                    .w(px(tab_w))
                    .h(px(pill_h))
                    .flex_shrink_0()
                    .min_w_0()
                    // Not clipped: the wave and the ▼ sit just outside the
                    // tab's box (Electron `.tab-wave`, active tab triangle).
                    // The title truncates itself and the other items are fixed.
                    .items_center()
                    .gap_2()
                    .px_2()
                    .font_family(chrome_family.clone())
                    // Ceteris: a block like the sidebar rows and the quick launch
                    // box beside it (same height, all corners rounded), not a
                    // Pebrel tab attached to the content below.
                    .rounded(crate::gpui_shell::ceteris::look::block_radius())
                    .font_weight(FontWeight::NORMAL)
                    .cursor_pointer()
                    // TitleBar 的父层是 WindowControlArea::Drag；tab 必须自己
                    // 占住普通鼠标命中区，滚轮仍交给外层标签滚动容器。
                    .block_mouse_except_scroll()
                    // Ceteris: no fill on the active tab; the ▼ above it marks
                    // it (Electron active tab triangle), the text goes bright.
                    .when(active, |item| item.text_color(active_fg))
                    .when(!active && !dragged, |item| {
                        item.text_color(muted).hover(|style| style.bg(hover_bg))
                    })
                    .when(!active && dragged, |item| item.text_color(muted).bg(hover_bg))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.activate_top_tab(ix, window, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if settings_navigation {
                                return;
                            }
                            this.tab_drag = Some(TabDrag {
                                source: ix,
                                cross_window: this.cross_window_drag_payload(ix, cx),
                                cross_window_target: None,
                                press_x: f32::from(event.position.x),
                                press_y: f32::from(event.position.y),
                                axis: TabDragAxis::Horizontal,
                                pitch,
                                offset: 0.0,
                                active: false,
                                force_tear_out: false,
                                dock: None,
                            });
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_top_tab(ix, window, cx);
                        }),
                    )
                    .on_double_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if !settings_navigation {
                            this.begin_rename(ix, window, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            if !settings_navigation {
                                this.open_tab_context_menu(ix, event.position, window, cx);
                            }
                        }),
                    )
                    .when_some(strip, |row, color| {
                        row.child(
                            div()
                                .absolute()
                                .left(px(6.0))
                                .right(px(6.0))
                                .bottom_0()
                                .h(px(2.5))
                                .rounded_full()
                                .bg(color),
                        )
                    })
                    .when(local_administrator, |row| {
                        row.child(super::tab_presentation::administrator_badge(
                            format!("top-tab-admin-{ix}").into(),
                            cx,
                        ))
                    })
                    // 图标优先级与侧栏同源：先身份（跟随聚焦 pane），分屏标记
                    // 只在没有身份图标时补位。理由见 sidebar.rs 同处注释。
                    .when(is_settings, |row| {
                        row.child(
                            div()
                                .w(px(TAB_LABEL_ICON_W))
                                .flex_shrink_0()
                                .flex()
                                .justify_center()
                                .child(
                                    Icon::new(IconName::Settings)
                                        .small()
                                        .text_color(if active { active_fg } else { muted }),
                                ),
                        )
                    })
                    .when_some(logo_image.clone(), |row, image| {
                        row.child(
                            img(image)
                                .size(px(TAB_LABEL_ICON_SIZE))
                                .flex_shrink_0()
                                .object_fit(ObjectFit::Contain),
                        )
                    })
                    .when_some(program_glyph, |row, glyph| {
                        row.child(
                            div()
                                .w(px(if logo_pending { TAB_LABEL_ICON_SIZE } else { TAB_LABEL_ICON_W }))
                                .flex_shrink_0()
                                .font_family(symbol_family.clone())
                                .text_size(px(label_px))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(if active { active_fg } else { muted })
                                .child(crate::gpui_shell::widgets::terminal_glyph(glyph, TAB_LABEL_ICON_SIZE)),
                        )
                    })
                    .when(
                        pane_count > 1
                            && !is_settings
                            && logo_image.is_none()
                            && program_glyph.is_none(),
                        |row| {
                            row.child(
                                div()
                                    .w(px(TAB_LABEL_ICON_W))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(pane_header::split_glyph(
                                        label_px * 0.78,
                                        if active { active_fg } else { muted },
                                )),
                            )
                        },
                    )
                    .child(match renaming {
                        Some(input) => div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_key_down(cx.listener(
                                |this, event: &KeyDownEvent, window, cx| {
                                    if event.keystroke.key == "escape" {
                                        cx.stop_propagation();
                                        this.cancel_rename(window, cx);
                                    }
                                },
                            ))
                            .child(
                                Input::new(&input)
                                    .w_full()
                                    .text_size(px(label_px))
                                    .font_family(chrome_family.clone()),
                            )
                            .into_any_element(),
                        None => div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(chrome_family.clone())
                            .text_size(px(label_px))
                            .font_weight(FontWeight::NORMAL)
                            .child(title)
                            .into_any_element(),
                    })
                    .when(pane_count > 1, |row| {
                        row.child(
                            div()
                                .id(("top-pane-count", ix))
                                .size(px(28.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                // A small mark inside the tab (a control): chip radius.
                                .rounded(px(crate::display::ui::tokens::radius::CHIP))
                                .hover(|style| style.bg(theme.muted.opacity(0.5)))
                                .active(|style| style.bg(theme.muted))
                                .flex_shrink_0()
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.cycle_pane_focus(ix, window, cx);
                                }))
                                .child(pane_header::split_layout_icon(
                                    &self.tabs[ix],
                                    label_px,
                                    if active { active_fg } else { muted },
                                )),
                        )
                    })
                    .child(
                        Self::tab_status_slot(status_width)
                            .when_some(resting_status, |slot, status| {
                                slot.child(
                                    h_flex()
                                        .absolute()
                                        .inset_0()
                                        .justify_end()
                                        .items_center()
                                        .group_hover(hover_group.clone(), |item| item.invisible())
                                        .child(if matches!(activity, SidebarActivity::Idle) {
                                            status
                                        } else {
                                            Self::tab_status_icon(status).into_any_element()
                                        }),
                                )
                            })
                            .child(
                                h_flex()
                                    .absolute()
                                    .inset_0()
                                    .justify_end()
                                    .items_center()
                                    .invisible()
                                    .group_hover(hover_group, |slot| slot.visible())
                                    .when(tab_close_visible || settings_navigation, |slot| {
                                            slot.child(Self::tab_status_icon(
                                                Button::new(("top-close-tab", ix))
                                                    .icon(IconName::Close)
                                                    .ghost()
                                                    .xsmall()
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            cx.stop_propagation();
                                                            this.close_top_tab(ix, window, cx);
                                                        },
                                                    )),
                                            ))
                                        }),
                            ),
                    )
                    .when_some(cross_window_drag, |row, payload| {
                        row.on_drag(payload, |payload, _, _, cx| {
                            NebulaWorkspace::cross_window_drag_preview(payload, cx)
                        })
                    });

                if dragged {
                    gpui::deferred(
                        row.left(px(drag.map(|(_, _, offset)| offset).unwrap_or(0.0))).shadow_md(),
                    )
                    .into_any_element()
                } else if shift != 0.0 {
                    row.left(px(shift)).into_any_element()
                } else if arrival < 1.0 {
                    // A new tab grows into its slot, fades in and drifts up
                    // into place (Silk enter). Clipped only while it grows.
                    // Its missing gap is pulled in before it (after it when it
                    // is first), so its right edge never passes the visible
                    // strip and scroll-to-active does not nudge the row.
                    let pull = px(-TOP_TAB_GAP * (1.0 - arrival));
                    let row = if ix > 0 { row.ml(pull) } else { row.mr(pull) };
                    row.w(px(tab_w * arrival))
                        .overflow_hidden()
                        .opacity(arrival)
                        .top(px(crate::gpui_shell::motion::DRIFT * (1.0 - arrival)))
                        .into_any_element()
                } else {
                    row.into_any_element()
                }
            })
            .collect::<Vec<_>>();
        // A closed tab fades and shrinks out of its old place, gap included,
        // so the tabs after it slide over instead of jumping.
        if let Some((ix, share, title)) = leaving {
            let ghost = div()
                .id("top-tab-leaving")
                .debug_selector(|| "top-tab-leaving".to_owned())
                .flex_shrink_0()
                .w(px(tab_w * share))
                .mr(px(-TOP_TAB_GAP * (1.0 - share)))
                .h(px(pill_h))
                .overflow_hidden()
                .opacity(share)
                .px_2()
                .flex()
                .items_center()
                .font_family(chrome_family.clone())
                .text_size(px(label_px))
                .text_color(muted)
                .child(div().truncate().child(title))
                .into_any_element();
            items.insert(ix.min(items.len()), ghost);
        }


        h_flex()
            .debug_selector(|| "top-tab-strip".to_owned())
            .w_full()
            .h(px(top_strip_height(self.density)))
            .flex_shrink_0()
            .min_w_0()
            .px(px(TOP_TAB_LEFT_INSET))
            .items_center()
            .when(strip_underline, |strip| strip.border_b_1().border_color(strip_line))
            .child(
                h_flex()
                    .h_full()
                    .flex_shrink(1.0)
                    .min_w_0()
                    .items_center()
                    .children(ceteris_shelf_box.map(|b| top_tab_action_slot(row_height, b)))
                    // 溢出翻页：只在装不下时出现。滚轮已经能滚，但滚轮是个
                    // 看不见的入口——tab 一多，用户根本不知道右边还有东西。
                    .when(overflow, |bar| {
                        bar.child(
                            div().h(row_height).flex().items_center().child(
                                title_bar_panel_controls().h_auto().child(
                                    Button::new("top-tabs-prev")
                                        .icon(IconName::ChevronLeft)
                                        .ghost()
                                        .xsmall()
                                        .disabled(at_strip_start(scroll_x))
                                        .tooltip(language.text(Message::ChromeScrollTabsLeft))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.nudge_top_tabs(
                                                -1.0,
                                                pitch,
                                                strip_w,
                                                tab_viewport_w,
                                                cx,
                                            );
                                        })),
                                ),
                            ),
                        )
                    })
                    .child(
                        div()
                            .id("top-tabs-viewport")
                            .relative()
                            .w(px(tab_viewport_w))
                            .flex_shrink(1.0)
                            .min_w_0()
                            .h(row_height)
                            .overflow_hidden()
                            // 保留内部滚动命中，截断外层原生标题栏 Drag 命中区。
                            .occlude()
                            // 待命拖拽在越过 4px 前由此接收移动；激活后根罩层接管。
                            .on_mouse_move(cx.listener(|this, event, window, cx| {
                                this.update_tab_drag(event, window, cx);
                            }))
                            // 内层 GPUI scroller 是唯一偏移所有者；这里只消费事件。
                            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                            .child(
                                h_flex()
                                    .id("top-tabs-scroll")
                                    .size_full()
                                    .items_center()
                                    .gap(px(TOP_TAB_GAP))
                                    .overflow_x_scroll()
                                    .track_scroll(&self.top_tabs_scroll)
                                    .children(items),
                            ),
                    )
                    .when(overflow, |bar| {
                        bar.child(
                            div().h(row_height).flex().items_center().child(
                                title_bar_panel_controls().h_auto().child(
                                    Button::new("top-tabs-next")
                                        .icon(IconName::ChevronRight)
                                        .ghost()
                                        .xsmall()
                                        .disabled(at_strip_end(scroll_x, strip_w, tab_viewport_w))
                                        .tooltip(language.text(Message::ChromeScrollTabsRight))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.nudge_top_tabs(
                                                1.0,
                                                pitch,
                                                strip_w,
                                                tab_viewport_w,
                                                cx,
                                            );
                                        })),
                                ),
                            ),
                        )
                    })
                    .children(
                        ceteris_other_tabs
                            .into_iter()
                            .map(|other| top_tab_action_slot(row_height, other)),
                    )
                    .children(ceteris_ghost.map(|ghost| top_tab_action_slot(row_height, ghost)))
                    .child(
                        top_tab_action_slot(row_height, top_new_tab_control(language, cx.listener(
                            |this, _, window, cx| {
                                // The new tab page of the current folder; with
                                // no folder yet, a plain terminal.
                                match crate::gpui_shell::ceteris::folder_sidebar::selected_folder(this) {
                                    Some(folder) => crate::gpui_shell::ceteris::folder_sidebar::open_new_tab_page(this, folder, cx),
                                    None => this.add_terminal(window, cx),
                                }
                            },
                        ))),
                    ),
            )
            .into_any_element()
    }

    /// 翻页按钮的落点：一次一个 tab 步距，钳在可滚范围内。
    fn nudge_top_tabs(
        &mut self,
        dir: f32,
        step: f32,
        strip_w: f32,
        viewport_w: f32,
        cx: &mut Context<Self>,
    ) {
        let mut offset = self.top_tabs_scroll.offset();
        let next = nudge_offset(f32::from(offset.x), step, dir, strip_w, viewport_w);
        if (next - f32::from(offset.x)).abs() < 0.5 {
            return;
        }
        offset.x = px(next);
        self.top_tabs_scroll.set_offset(offset);
        cx.notify();
    }

    /// 横向拖拽越界自动滚：指针进到视口左/右边缘 [`TOP_TAB_EDGE_BAND`] 内就
    /// 按半个步距推一次。翻页按钮解决的是"看不见后面还有 tab"，这条解决的是
    /// "拖着 tab 推不过滚动边界"——两者少一个，tab 一多都还是废的。
    ///
    /// 视口几何这里现算：`update_tab_drag` 拿不到 render 时的那份局部量，而
    /// 两处的减法必须同源，否则边缘带会和真实视口错开。
    pub(super) fn autoscroll_top_tabs_for_drag(
        &mut self,
        pointer_x: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.tabs_position != pebrel_settings::TabsPositionName::Top {
            return;
        }
        let ceteris_extras_w = self.ceteris_strip_extras_w(cx);
        let (viewport_left, capacity_w) =
            self.ceteris_top_strip_capacity(window, ceteris_extras_w, cx);
        let tab_w = tab_width(capacity_w, self.top_tab_count());
        let strip_w = tab_strip_width(tab_w, self.top_tab_count());
        if !strip_overflows(strip_w, capacity_w) {
            return;
        }
        let viewport_w = (capacity_w - TOP_TAB_NUDGE_W * 2.0).max(TOP_TAB_MIN_W);
        // 视口左缘 = 面板左缘 + 内边距 + 收纳盒 + 左侧翻页按钮。
        let left = viewport_left + TOP_TAB_NUDGE_W;
        let right = left + viewport_w;
        let dir = if pointer_x <= left + TOP_TAB_EDGE_BAND {
            -1.0
        } else if pointer_x >= right - TOP_TAB_EDGE_BAND {
            1.0
        } else {
            return;
        };
        self.nudge_top_tabs(dir, (tab_w + TOP_TAB_GAP) * 0.5, strip_w, viewport_w, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_width_fills_then_clamps_to_single_row_bounds() {
        assert_eq!(tab_width(600.0, 3), 200.0);
        assert_eq!(tab_width(1200.0, 3), TOP_TAB_MAX_W);
        assert_eq!(tab_width(500.0, 10), TOP_TAB_MIN_W);
        assert_eq!(tab_width(0.0, 3), TOP_TAB_MAX_W);
        assert_eq!(tab_strip_width(200.0, 3), 608.0);
    }

    #[test]
    fn nudge_buttons_only_exist_once_the_strip_overflows() {
        assert!(!strip_overflows(600.0, 800.0));
        assert!(!strip_overflows(800.0, 800.0));
        assert!(strip_overflows(801.0, 800.0));
    }

    #[test]
    fn strip_offset_stays_inside_the_scrollable_range() {
        // 可滚 200px：偏移合法区间是 [-200, 0]。
        assert_eq!(clamp_strip_offset(50.0, 1000.0, 800.0), 0.0);
        assert_eq!(clamp_strip_offset(-500.0, 1000.0, 800.0), -200.0);
        assert_eq!(clamp_strip_offset(-120.0, 1000.0, 800.0), -120.0);
        // 装得下时根本不该有偏移。
        assert_eq!(clamp_strip_offset(-30.0, 600.0, 800.0), 0.0);
    }

    #[test]
    fn nudge_walks_one_step_and_stops_at_both_ends() {
        assert_eq!(nudge_offset(0.0, 124.0, 1.0, 1000.0, 800.0), -124.0);
        assert_eq!(nudge_offset(-124.0, 124.0, -1.0, 1000.0, 800.0), 0.0);
        // 末端：再往右也只到 -200。
        assert_eq!(nudge_offset(-150.0, 124.0, 1.0, 1000.0, 800.0), -200.0);
        // 首端：再往左也只到 0。
        assert_eq!(nudge_offset(-50.0, 124.0, -1.0, 1000.0, 800.0), 0.0);
    }

    #[test]
    fn end_state_drives_the_disabled_arrows() {
        assert!(at_strip_start(0.0));
        assert!(!at_strip_start(-124.0));
        assert!(at_strip_end(-200.0, 1000.0, 800.0));
        assert!(!at_strip_end(-100.0, 1000.0, 800.0));
        // 装得下时两端同时成立——按钮本来也不画。
        assert!(at_strip_start(0.0));
        assert!(at_strip_end(0.0, 600.0, 800.0));
    }
}
