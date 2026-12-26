//! Prompts card (Ceteris feature `preset-prompts`, ADR-060) as a right drawer
//! panel: saved prompts with name and first line; a click types the prompt
//! into the focused terminal pane without sending it; the edit button opens
//! an in place form (name, text, Save, Delete, Cancel); rows drag to
//! reorder; the field at the top adds one (name optional, first words used).
//!
//! The list lives in `prompts.json` (`crate::preset_prompts`), shared with the
//! `add_prompt` agent tool, so additions from any tab show here. The file is
//! re-read only when its modification time changes.
//!
//! Entry for the sidebar bottom panel switch: [`render`].

use std::path::PathBuf;
use std::time::SystemTime;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, Global, InteractiveElement as _,
    IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
    div,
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
    editing: Option<Editing>,
}
impl Global for Cache {}

/// The open edit form: the prompt id and its two fields.
#[derive(Clone)]
struct Editing {
    id: String,
    name: Entity<InputState>,
    text: Entity<InputState>,
}

/// A row being dragged; dropping it on another row moves it there.
#[derive(Clone)]
struct PromptDrag {
    id: String,
    name: String,
}

impl gpui::Render for PromptDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded(super::look::block_radius())
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .text_sm()
            .child(self.name.clone())
    }
}

fn start_edit(prompt: &PresetPrompt, window: &mut Window, cx: &mut Context<NebulaWorkspace>) {
    let (name, text) = (prompt.name.clone(), prompt.text.clone());
    let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
    let text = cx.new(|cx| InputState::new(window, cx).auto_grow(2, 8).default_value(text));
    cx.global_mut::<Cache>().editing = Some(Editing { id: prompt.id.clone(), name, text });
    cx.notify();
}

fn save_edit(cx: &mut Context<NebulaWorkspace>) {
    let Some(editing) = cx.global::<Cache>().editing.clone() else { return };
    let name = editing.name.read(cx).value().to_string();
    let text = editing.text.read(cx).value().to_string();
    let result =
        preset_prompts::update_in(&preset_prompts::store_path(), &editing.id, &name, &text);
    let cache = cx.global_mut::<Cache>();
    match result {
        Ok(_) => {
            cache.editing = None;
            cache.modified = None;
            cache.error = None;
        },
        Err(error) => cache.error = Some(error),
    }
    cx.notify();
}

fn edit_form(
    editing: &Editing,
    language: crate::i18n::UiLanguage,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let id = editing.id.clone();
    let delete = Button::new("ceteris-prompt-edit-delete")
        .small()
        .ghost()
        .label(language.text(Message::CeterisPromptsDelete))
        .on_click(cx.listener(move |_, _, _, cx| {
            let result = preset_prompts::remove_in(&preset_prompts::store_path(), &id);
            let cache = cx.global_mut::<Cache>();
            cache.editing = None;
            match result {
                Ok(_) => cache.modified = None,
                Err(error) => cache.error = Some(error),
            }
            cx.notify();
        }));
    let cancel = Button::new("ceteris-prompt-edit-cancel")
        .small()
        .ghost()
        .label(language.text(Message::CommonCancel))
        .on_click(cx.listener(|_, _, _, cx| {
            cx.global_mut::<Cache>().editing = None;
            cx.notify();
        }));
    let save = Button::new("ceteris-prompt-edit-save")
        .small()
        .primary()
        .label(language.text(Message::CeterisPromptsSave))
        .on_click(cx.listener(|_, _, _, cx| save_edit(cx)));
    // Takes a row's place in the list, so it keeps the row radius; fields and
    // buttons 8 apart.
    v_flex()
        .gap_2()
        .p_2()
        .rounded(super::look::item_radius())
        .border_1()
        .border_color(cx.theme().border)
        .child(Input::new(&editing.name))
        .child(Input::new(&editing.text))
        .child(h_flex().gap_2().justify_end().child(delete).child(cancel).child(save))
        .into_any_element()
}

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
    let editing = cache.editing.clone();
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
    let active = cx.theme().drop_target;
    let mut rows = Vec::new();
    for (index, prompt) in items.into_iter().enumerate() {
        if let Some(editing) = editing.as_ref().filter(|editing| editing.id == prompt.id) {
            rows.push(edit_form(editing, language, cx));
            continue;
        }
        let first_line = prompt.text.lines().next().unwrap_or("").to_owned();
        let text = prompt.text.clone();
        let drag = PromptDrag { id: prompt.id.clone(), name: prompt.name.clone() };
        let row = h_flex()
            .id(("ceteris-prompt", index))
            .debug_selector(move || format!("ceteris-prompt-{index}"))
            .w_full()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(super::look::item_radius())
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .drag_over::<PromptDrag>(move |row, _, _, _| row.bg(active))
            .on_drop(cx.listener(move |_, dragged: &PromptDrag, _, cx| {
                let path = preset_prompts::store_path();
                let result = preset_prompts::move_in(&path, &dragged.id, index);
                let cache = cx.global_mut::<Cache>();
                match result {
                    Ok(()) => cache.modified = None,
                    Err(error) => cache.error = Some(error),
                }
                cx.notify();
            }))
            .on_click(
                cx.listener(move |workspace, _, _, cx| type_into_active(workspace, &text, cx)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().truncate().child(prompt.name.clone()))
                    .child(div().text_xs().text_color(muted).truncate().child(first_line)),
            )
            .child(
                Button::new(("ceteris-prompt-edit", index))
                    .icon(IconName::Ellipsis)
                    .xsmall()
                    .ghost()
                    .tooltip(language.text(Message::CeterisPromptsEdit))
                    .on_click(cx.listener(move |_, _, window, cx| {
                        cx.stop_propagation();
                        start_edit(&prompt, window, cx);
                    })),
            );
        rows.push(row.into_any_element());
    }
    v_flex()
        .size_full()
        .gap_2()
        .p_2()
        .child(div().text_xs().text_color(muted).child(language.text(Message::CeterisPromptsHint)))
        .child(h_flex().gap_2().child(div().flex_1().child(Input::new(&input))).child(add_button))
        .children(error.map(|error| div().text_xs().text_color(danger).child(error)))
        .child(v_flex().id("ceteris-prompts-list").overflow_y_scroll().gap_1().children(rows))
        .into_any_element()
}
