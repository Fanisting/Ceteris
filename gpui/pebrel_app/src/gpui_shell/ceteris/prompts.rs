//! Prompts card (Ceteris feature `preset-prompts`, ADR-060) as a right drawer
//! panel: saved prompts with name and first line; a click types the prompt
//! into the focused terminal pane without sending it; × deletes; the field at
//! the top adds one (name optional, first words used).
//!
//! The list lives in `prompts.json` (`crate::preset_prompts`), shared with the
//! `add_prompt` agent tool, so additions from any tab show here. The file is
//! re-read only when its modification time changes.
//!
//! Not done yet: editing a prompt in place and drag to reorder.

use std::path::PathBuf;
use std::time::SystemTime;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, Global, InteractiveElement as _,
    IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};

use crate::ceteris::PanelId;
use crate::gpui_shell::ceteris::panels::PanelSpec;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;
use crate::preset_prompts::{self, PresetPrompt};

pub(crate) const ID: PanelId = PanelId("prompts");

pub(crate) const PANEL: PanelSpec =
    PanelSpec { id: ID, render, icon: IconName::Inbox, title: Message::CeterisPromptsTitle };

#[derive(Default)]
struct Cache {
    path: Option<PathBuf>,
    modified: Option<SystemTime>,
    items: Vec<PresetPrompt>,
    error: Option<String>,
    input: Option<Entity<InputState>>,
}
impl Global for Cache {}

fn refresh(cache: &mut Cache) {
    let path = preset_prompts::store_path();
    let modified = std::fs::metadata(&path).and_then(|meta| meta.modified()).ok();
    if cache.path.as_ref() == Some(&path) && cache.modified == modified && modified.is_some() {
        return;
    }
    match preset_prompts::load_from(&path) {
        Ok(items) => {
            cache.items = items;
            cache.error = None;
        },
        Err(error) => cache.error = Some(error.to_string()),
    }
    cache.path = Some(path);
    cache.modified = modified;
}

fn type_into_active(
    workspace: &mut NebulaWorkspace,
    text: &str,
    cx: &mut Context<NebulaWorkspace>,
) {
    let Some(view) = workspace.active_terminal_view() else {
        let language = crate::gpui_shell::config::ui_language(cx);
        log::info!("prompts: no terminal pane to type into");
        cx.defer(move |cx| {
            if let Some(window) = cx.active_window() {
                let _ = window.update(cx, |_, window, cx| {
                    crate::gpui_shell::toast::toast(
                        window,
                        cx,
                        crate::gpui_shell::toast::ToastKind::Info,
                        language.text(Message::CeterisPromptsNoTerminal),
                    );
                });
            }
        });
        return;
    };
    let text = text.to_owned();
    view.update(cx, |view, cx| view.type_saved_prompt(&text, cx));
}

fn add(text: String, cx: &mut Context<NebulaWorkspace>) {
    let path = preset_prompts::store_path();
    let result = preset_prompts::add_in(&path, &text, None);
    let cache = cx.global_mut::<Cache>();
    match result {
        Ok(_) => {
            cache.modified = None;
            if let Some(input) = cache.input.clone() {
                cx.defer(move |cx| {
                    if let Some(window) = cx.active_window() {
                        let _ = window.update(cx, |_, window, cx| {
                            input.update(cx, |input, cx| input.set_value("", window, cx));
                        });
                    }
                });
            }
        },
        Err(error) => cache.error = Some(error),
    }
    cx.notify();
}

fn render(
    _workspace: &mut NebulaWorkspace,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    if !cx.has_global::<Cache>() {
        cx.set_global(Cache::default());
    }
    if cx.global::<Cache>().input.is_none() {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(language.text(Message::CeterisPromptsAddPlaceholder))
        });
        cx.global_mut::<Cache>().input = Some(input);
    }
    refresh(cx.global_mut::<Cache>());
    let cache = cx.global::<Cache>();
    let input = cache.input.clone().expect("input was created above");
    let items = cache.items.clone();
    let error = cache.error.clone();
    let theme = cx.theme();
    let (muted, hover, danger) = (theme.muted_foreground, theme.list_hover, theme.danger);
    let add_button = Button::new("ceteris-prompts-add")
        .icon(IconName::Plus)
        .small()
        .ghost()
        .tooltip(language.text(Message::CeterisPromptsAdd))
        .on_click(cx.listener(move |_, _, _, cx| {
            let Some(input) = cx.global::<Cache>().input.clone() else { return };
            let text = input.read(cx).value().to_string();
            if !text.trim().is_empty() {
                add(text, cx);
            }
        }));
    let rows = items.into_iter().enumerate().map(|(index, prompt)| {
        let first_line = prompt.text.lines().next().unwrap_or("").to_owned();
        let text = prompt.text.clone();
        let id = prompt.id.clone();
        h_flex()
            .id(("ceteris-prompt", index))
            .debug_selector(move || format!("ceteris-prompt-{index}"))
            .w_full()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(px(8.0))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(
                cx.listener(move |workspace, _, _, cx| type_into_active(workspace, &text, cx)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().truncate().child(prompt.name))
                    .child(div().text_xs().text_color(muted).truncate().child(first_line)),
            )
            .child(
                Button::new(("ceteris-prompt-delete", index))
                    .icon(IconName::Close)
                    .xsmall()
                    .ghost()
                    .tooltip(language.text(Message::CeterisPromptsDelete))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        let path = preset_prompts::store_path();
                        let cache = cx.global_mut::<Cache>();
                        match preset_prompts::remove_in(&path, &id) {
                            Ok(_) => cache.modified = None,
                            Err(error) => cache.error = Some(error),
                        }
                        cx.notify();
                    })),
            )
    });
    v_flex()
        .size_full()
        .gap_2()
        .p_2()
        .child(div().text_xs().text_color(muted).child(language.text(Message::CeterisPromptsHint)))
        .child(h_flex().gap_1().child(div().flex_1().child(Input::new(&input))).child(add_button))
        .children(error.map(|error| div().text_xs().text_color(danger).child(error)))
        .child(v_flex().id("ceteris-prompts-list").overflow_y_scroll().gap_1().children(rows))
        .into_any_element()
}
