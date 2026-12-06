//! The recommended group at the top of the terminal font picker (fonts-zoom):
//! Cascadia Mono, JetBrains Mono, Consolas and LXGW WenKai Mono, in that
//! order. An installed one works like any listed font (click selects, + adds
//! it to the group); a missing one is greyed with a "Not installed" mark.
//! The CJK and interface font pickers do not show the group.
//!
//! Hook: `font_picker.rs::font_picker_panel` adds these rows above the
//! available fonts. The list comes from `crate::ceteris::recommended_fonts`.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _,
    px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex};

use super::SettingsPane;
use crate::i18n::Message;

impl SettingsPane {
    /// The group header and its rows, or nothing in the CJK and interface
    /// pickers (the group is monospace terminal fonts).
    pub(super) fn ceteris_recommended_font_rows(
        &self,
        families: &[String],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if self.font_picker_field != super::font_picker::FontField::Terminal {
            return Vec::new();
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        let (muted, hover_bg, border) = (theme.muted_foreground, theme.list_hover, theme.border);
        let system = self.font_system.clone().unwrap_or_default();
        let mut rows = vec![
            div()
                .mt_2()
                .pt_2()
                .border_t_1()
                .border_color(border.opacity(0.5))
                .px_1()
                .text_xs()
                .text_color(muted)
                .child(language.text(Message::CeterisFontsRecommended))
                .into_any_element(),
        ];
        for (index, (name, installed)) in
            crate::ceteris::recommended_fonts::recommended(&system).into_iter().enumerate()
        {
            let chosen = families.iter().any(|family| family.eq_ignore_ascii_case(name));
            let row = h_flex()
                .id(("ceteris-font-recommended", index))
                .debug_selector(move || format!("ceteris-font-recommended-{index}"))
                .h(px(38.0))
                .w_full()
                .min_w_0()
                .px_2()
                .gap_1()
                .items_center()
                .rounded(crate::gpui_shell::ceteris::look::block_radius())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .when(installed, |text| text.font_family(SharedString::from(name)))
                        .when(!installed, |text| text.text_color(muted))
                        .child(name),
                );
            let row = if installed {
                row.cursor_pointer()
                    .hover(move |row| row.bg(hover_bg))
                    .child(
                        Button::new(("ceteris-font-recommended-add", index))
                            .icon(IconName::Plus)
                            .ghost()
                            .xsmall()
                            .tooltip(language.text(Message::SettingsFontAddToFontGroup))
                            .disabled(chosen)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.append_font_family(name.to_owned(), window, cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_font_family(name.to_owned(), window, cx);
                    }))
            } else {
                row.child(
                    div()
                        .flex_shrink_0()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(crate::gpui_shell::ceteris::look::block_radius())
                        .text_xs()
                        .text_color(muted)
                        .border_1()
                        .border_color(muted.opacity(0.4))
                        .child(language.text(Message::CeterisFontsNotInstalled)),
                )
            };
            rows.push(row.into_any_element());
        }
        rows
    }
}
