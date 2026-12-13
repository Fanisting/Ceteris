//! The launch template list and editor on the Ceteris settings page
//! (Electron `SettingsView.tsx` `TemplateList` and `TemplateEditor`).
//!
//! Key design:
//! - The list shows every template with Set as default, Edit, Hide / Show
//!   and (custom only) Delete; Edit or New replaces the list with the editor
//!   until Save or Back, as in Electron.
//! - Environment variables are masked until the user presses Show, so nobody
//!   nearby reads an API key (Electron removed reveal on hover for that
//!   reason). The masked view still lists the variable names.
//! - The editor's inputs live in a process global so typing survives the
//!   settings page redraws.
//! - Changes go through `folder_store::mutate_templates`, which saves
//!   `templates.json` and redraws every window's new tab page.
//!
//! Do not put template rules here (`crate::ceteris::template_edits`), and do
//! not launch anything from the settings page.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Global, InteractiveElement as _,
    IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use gpui_component::{
    ActiveTheme as _, Selectable as _, Sizable as _, WindowExt as _, h_flex, v_flex,
};

use super::folder_store;
use crate::ceteris::template_edits::{Draft, EditError};
use crate::ceteris::templates::Template;
use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;

struct Editing {
    /// `None` while creating a custom template.
    id: Option<String>,
    builtin: bool,
    title: String,
    name: Entity<InputState>,
    icon: Entity<InputState>,
    command: Entity<InputState>,
    args: Entity<InputState>,
    env: Entity<InputState>,
    shell_first: bool,
    post_exit: String,
    reveal: bool,
    error: Option<String>,
}

#[derive(Default)]
struct EditorState {
    editing: Option<Editing>,
}
impl Global for EditorState {}

fn state(cx: &mut App) -> &mut EditorState {
    if !cx.has_global::<EditorState>() {
        cx.set_global(EditorState::default());
    }
    cx.global_mut::<EditorState>()
}

/// The localized line for a refused change.
pub(crate) fn error_text(language: crate::display::UiLanguage, error: &EditError) -> String {
    match error {
        EditError::EmptyName => language.text(Message::CeterisTemplatesErrorEmptyName).to_owned(),
        EditError::EnvLine(line) => {
            language.format(Message::CeterisTemplatesErrorEnvLine, &[("line", line)])
        },
        EditError::EnvInvalid(reason) => {
            language.format(Message::CeterisTemplatesErrorEnvInvalid, &[("reason", reason)])
        },
        EditError::NotFound(id) => {
            language.format(Message::CeterisTemplatesErrorNotFound, &[("id", id)])
        },
        EditError::BuiltinDelete(_) => {
            language.text(Message::CeterisTemplatesErrorBuiltinDelete).to_owned()
        },
        EditError::HiddenDefault(name) => {
            language.format(Message::CeterisTemplatesErrorHiddenDefault, &[("name", name)])
        },
    }
}

fn warn(window: &mut Window, cx: &mut App, error: &EditError) {
    let language = crate::gpui_shell::config::ui_language(cx);
    log::warn!("ceteris templates: change refused: {error}");
    crate::gpui_shell::toast::toast(
        window,
        cx,
        crate::gpui_shell::toast::ToastKind::Warning,
        error_text(language, error),
    );
}

fn open_editor(template: Option<Template>, window: &mut Window, cx: &mut App) {
    let draft = template.as_ref().map_or_else(Draft::new_custom, Draft::from_template);
    let mut input =
        |value: &str| cx.new(|cx| InputState::new(window, cx).default_value(value.to_owned()));
    let (name, icon, command, args) =
        (input(&draft.name), input(&draft.icon), input(&draft.command), input(&draft.args));
    let env = cx.new(|cx| {
        InputState::new(window, cx)
            .multi_line(true)
            .rows(5)
            .placeholder("ANTHROPIC_API_KEY=sk-...")
            .default_value(draft.env.clone())
    });
    state(cx).editing = Some(Editing {
        id: template.as_ref().map(|t| t.id.clone()),
        builtin: template.as_ref().is_some_and(|t| t.is_builtin),
        title: draft.name.clone(),
        name,
        icon,
        command,
        args,
        env,
        shell_first: draft.shell_first,
        post_exit: draft.post_exit_action.clone(),
        reveal: false,
        error: None,
    });
    window.refresh();
}

fn save(window: &mut Window, cx: &mut App) {
    let Some(editing) = cx.try_global::<EditorState>().and_then(|s| s.editing.as_ref()) else {
        return;
    };
    let draft = Draft {
        name: editing.name.read(cx).value().to_string(),
        icon: editing.icon.read(cx).value().to_string(),
        command: editing.command.read(cx).value().to_string(),
        args: editing.args.read(cx).value().to_string(),
        env: editing.env.read(cx).value().to_string(),
        shell_first: editing.shell_first,
        post_exit_action: editing.post_exit.clone(),
    };
    let id = editing.id.clone();
    let saved = folder_store::mutate_templates(window, cx, |templates| match &id {
        Some(id) => templates.edit(id, &draft),
        None => templates.add_custom(&draft).map(|_| ()),
    });
    let language = crate::gpui_shell::config::ui_language(cx);
    match saved {
        Ok(()) => {
            log::info!("ceteris templates: saved {}", id.as_deref().unwrap_or("a new template"));
            state(cx).editing = None;
        },
        Err(error) => {
            log::warn!("ceteris templates: save refused: {error}");
            if let Some(editing) = state(cx).editing.as_mut() {
                editing.error = Some(error_text(language, &error));
            }
        },
    }
    window.refresh();
}

fn confirm_delete(id: String, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, window, cx| {
        let language = crate::gpui_shell::config::ui_language(cx);
        let id = id.clone();
        crate::gpui_shell::prelude::confirm_dialog(
            dialog,
            window,
            language.text(Message::CeterisTemplatesDeleteTitle),
            language.text(Message::CeterisTemplatesDeleteBody),
            language.text(Message::CeterisTemplatesDelete),
            language.text(Message::CeterisTemplatesCancel),
            ButtonVariant::Danger,
        )
        .on_ok(move |_, window, cx| {
            if let Err(error) = folder_store::mutate_templates(window, cx, |t| t.delete(&id)) {
                warn(window, cx, &error);
            }
            true
        })
    });
}

fn tag(text: &'static str, cx: &App) -> AnyElement {
    div()
        .px_1()
        .rounded(px(crate::display::ui::tokens::radius::CHIP))
        .border_1()
        .border_color(cx.theme().border)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

fn list_row(
    template: &Template,
    is_default: bool,
    language: crate::display::UiLanguage,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let command: SharedString = if template.command.is_empty() {
        language.text(Message::CeterisTemplatesPlainShell).into()
    } else {
        template.command.clone().into()
    };
    let id = template.id.clone();
    let mut actions = h_flex().gap_1().flex_shrink_0();
    if !is_default {
        let id = id.clone();
        actions = actions.child(
            Button::new(SharedString::from(format!("ceteris-tpl-default-{id}")))
                .xsmall()
                .ghost()
                .label(language.text(Message::CeterisTemplatesSetDefault))
                .on_click(move |_, window, cx| {
                    if let Err(error) =
                        folder_store::mutate_templates(window, cx, |t| t.set_default(&id))
                    {
                        warn(window, cx, &error);
                    }
                }),
        );
    }
    let edit_id = id.clone();
    actions = actions.child(
        Button::new(SharedString::from(format!("ceteris-tpl-edit-{id}")))
            .xsmall()
            .ghost()
            .label(language.text(Message::CeterisTemplatesEdit))
            .on_click(move |_, window, cx| {
                let template = folder_store::get(cx).templates.get(&edit_id).cloned();
                match template {
                    Some(template) => open_editor(Some(template), window, cx),
                    None => warn(window, cx, &EditError::NotFound(edit_id.clone())),
                }
            }),
    );
    if !is_default {
        let (hid, hidden) = (id.clone(), template.hidden);
        actions = actions.child(
            Button::new(SharedString::from(format!("ceteris-tpl-hide-{id}")))
                .xsmall()
                .ghost()
                .label(language.text(if hidden {
                    Message::CeterisTemplatesShow
                } else {
                    Message::CeterisTemplatesHide
                }))
                .tooltip(language.text(Message::CeterisTemplatesHideTip))
                .on_click(move |_, window, cx| {
                    if let Err(error) =
                        folder_store::mutate_templates(window, cx, |t| t.set_hidden(&hid, !hidden))
                    {
                        warn(window, cx, &error);
                    }
                }),
        );
    }
    if !template.is_builtin {
        let del = id.clone();
        actions = actions.child(
            Button::new(SharedString::from(format!("ceteris-tpl-delete-{id}")))
                .xsmall()
                .ghost()
                .label(language.text(Message::CeterisTemplatesDelete))
                .on_click(move |_, window, cx| confirm_delete(del.clone(), window, cx)),
        );
    }
    let row_id = id.clone();
    h_flex()
        .debug_selector(move || format!("ceteris-tpl-row-{row_id}"))
        .w_full()
        .px_4()
        .py_1p5()
        .gap_2()
        .items_center()
        .when(template.hidden, |row| row.opacity(0.55))
        .child(div().w(px(22.0)).flex_shrink_0().child(template.icon.clone()))
        .child(div().flex_shrink_0().child(template.name.clone()))
        .when(template.is_builtin, |row| {
            row.child(tag(language.text(Message::CeterisTemplatesBuiltin), cx))
        })
        .when(is_default, |row| row.child(tag(language.text(Message::CeterisTemplatesDefault), cx)))
        .when(template.hidden, |row| {
            row.child(tag(language.text(Message::CeterisTemplatesHidden), cx))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .text_color(theme.muted_foreground)
                .font_family(theme.mono_font_family.clone())
                .child(command),
        )
        .child(actions)
        .into_any_element()
}

fn field(
    pane: &SettingsPane,
    label: Message,
    help: Option<Message>,
    input: &Entity<InputState>,
    language: crate::display::UiLanguage,
    cx: &Context<SettingsPane>,
) -> AnyElement {
    let help = help.map_or("", |help| language.text(help));
    pane.row(language.text(label), help, Input::new(input).small(), cx).into_any_element()
}

/// A row of option buttons; `pick` stores the clicked one in the editor.
fn options<T: Clone + PartialEq + 'static>(
    id: &'static str,
    current: &T,
    choices: Vec<(T, &'static str)>,
    pick: fn(&mut Editing, T),
) -> AnyElement {
    let mut row = h_flex().gap_1().flex_wrap().justify_end();
    for (ix, (value, label)) in choices.into_iter().enumerate() {
        let selected = &value == current;
        row = row.child(div().debug_selector(move || format!("{id}-{ix}")).child(
            Button::new((id, ix)).xsmall().outline().selected(selected).label(label).on_click(
                move |_, window, cx| {
                    if let Some(editing) = state(cx).editing.as_mut() {
                        pick(editing, value.clone());
                    }
                    window.refresh();
                },
            ),
        ));
    }
    row.into_any_element()
}

/// Launch mode and what happens after the command exits
/// (`crate::ceteris::template_launch`).
fn launch_rows(
    pane: &SettingsPane,
    editing: &Editing,
    language: crate::display::UiLanguage,
    cx: &Context<SettingsPane>,
) -> [AnyElement; 2] {
    use crate::ceteris::template_launch::{CLOSE_SESSION, HOLD, KEEP_SHELL};
    let mode = options(
        "ceteris-tpl-mode",
        &editing.shell_first,
        vec![
            (true, language.text(Message::CeterisTemplatesShellFirst)),
            (false, language.text(Message::CeterisTemplatesDirect)),
        ],
        |editing, value| editing.shell_first = value,
    );
    let after = options(
        "ceteris-tpl-after",
        &editing.post_exit,
        vec![
            (KEEP_SHELL.to_owned(), language.text(Message::CeterisTemplatesKeepShell)),
            (CLOSE_SESSION.to_owned(), language.text(Message::CeterisTemplatesCloseSession)),
            (HOLD.to_owned(), language.text(Message::CeterisTemplatesHold)),
        ],
        |editing, value| editing.post_exit = value,
    );
    [
        pane.row(
            language.text(Message::CeterisTemplatesLaunchMode),
            language.text(Message::CeterisTemplatesLaunchModeHelp),
            mode,
            cx,
        )
        .into_any_element(),
        pane.row(
            language.text(Message::CeterisTemplatesAfterExit),
            language.text(Message::CeterisTemplatesAfterExitHelp),
            after,
            cx,
        )
        .into_any_element(),
    ]
}

/// The env block: masked names until Show, then the editable text.
fn env_block(editing: &Editing, language: crate::display::UiLanguage, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let reveal = editing.reveal;
    let toggle = Button::new("ceteris-tpl-env-reveal")
        .xsmall()
        .outline()
        .label(language.text(if reveal {
            Message::CeterisTemplatesHide
        } else {
            Message::CeterisTemplatesShow
        }))
        .on_click(|_, window, cx| {
            if let Some(editing) = state(cx).editing.as_mut() {
                editing.reveal = !editing.reveal;
            }
            window.refresh();
        });
    let body = if reveal {
        Input::new(&editing.env).into_any_element()
    } else {
        let text = editing.env.read(cx).value().to_string();
        let masked: Vec<String> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| match line.split_once('=') {
                Some((key, _)) => format!("{}=••••••", key.trim()),
                None => "••••••".to_owned(),
            })
            .collect();
        let shown = if masked.is_empty() {
            language.text(Message::CeterisTemplatesEnvNone).to_owned()
        } else {
            masked.join("\n")
        };
        div()
            .id("ceteris-tpl-env-masked")
            .debug_selector(|| "ceteris-tpl-env-masked".into())
            .w_full()
            .min_h(px(64.0))
            .p_2()
            .rounded(crate::gpui_shell::ceteris::look::block_radius())
            .border_1()
            .border_color(theme.border)
            .font_family(theme.mono_font_family.clone())
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(shown)
            .into_any_element()
    };
    v_flex()
        .w_full()
        .px_4()
        .py_3()
        .gap_2()
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(div().flex_1().child(language.text(Message::CeterisTemplatesEnv)))
                .child(div().debug_selector(|| "ceteris-tpl-env-reveal".into()).child(toggle)),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(language.text(Message::CeterisTemplatesEnvHelp)),
        )
        .child(body)
        .into_any_element()
}

fn editor(
    pane: &SettingsPane,
    language: crate::display::UiLanguage,
    cx: &mut Context<SettingsPane>,
) -> AnyElement {
    let editing = cx.global::<EditorState>().editing.as_ref().expect("editor is open");
    let title = match &editing.id {
        None => language.text(Message::CeterisTemplatesNewTitle).to_owned(),
        Some(_) => language.format(Message::CeterisTemplatesEditTitle, &[("name", &editing.title)]),
    };
    let back = Button::new("ceteris-tpl-back")
        .xsmall()
        .ghost()
        .label(language.text(Message::CeterisTemplatesBack))
        .on_click(|_, window, cx| {
            state(cx).editing = None;
            window.refresh();
        });
    let header = h_flex()
        .w_full()
        .px_4()
        .py_2()
        .gap_2()
        .items_center()
        .child(back)
        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
        .when(editing.builtin, |row| {
            row.child(tag(language.text(Message::CeterisTemplatesBuiltinNote), cx))
        });
    let save_button = Button::new("ceteris-tpl-save")
        .small()
        .primary()
        .label(language.text(Message::CeterisTemplatesSave))
        .on_click(|_, window, cx| save(window, cx));
    let footer = h_flex()
        .w_full()
        .px_4()
        .py_2()
        .gap_2()
        .items_center()
        .child(
            div().flex_1().text_sm().text_color(cx.theme().danger).children(editing.error.clone()),
        )
        .child(div().debug_selector(|| "ceteris-tpl-save".into()).child(save_button));
    let group = pane
        .group(language.text(Message::CeterisTemplatesRowsTitle), cx)
        .child(header.into_any_element())
        .child(field(pane, Message::CeterisTemplatesName, None, &editing.name, language, cx))
        .child(field(pane, Message::CeterisTemplatesIcon, None, &editing.icon, language, cx))
        .child(field(
            pane,
            Message::CeterisTemplatesCommand,
            Some(Message::CeterisTemplatesCommandHelp),
            &editing.command,
            language,
            cx,
        ))
        .child(field(
            pane,
            Message::CeterisTemplatesArgs,
            Some(Message::CeterisTemplatesArgsHelp),
            &editing.args,
            language,
            cx,
        ))
        .child(env_block(editing, language, cx))
        .children(launch_rows(pane, editing, language, cx))
        .child(footer.into_any_element());
    group.into_any_element()
}

/// Rows on the Ceteris settings page: the template list, or the editor.
pub(crate) fn rows(
    pane: &mut SettingsPane,
    _window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    state(cx);
    if cx.global::<EditorState>().editing.is_some() {
        return vec![editor(pane, language, cx)];
    }
    let store = folder_store::get(cx);
    let templates = store.templates.templates.clone();
    let default_id = store.templates.default_template_id.clone();
    let new_button = Button::new("ceteris-tpl-new")
        .small()
        .outline()
        .label(language.text(Message::CeterisTemplatesNew))
        .on_click(|_, window, cx| open_editor(None, window, cx));
    let mut group = pane.group(language.text(Message::CeterisTemplatesRowsTitle), cx).child(
        div()
            .px_4()
            .py_2()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(language.text(Message::CeterisTemplatesRowsHelp))
            .into_any_element(),
    );
    for template in &templates {
        group = group.child(list_row(template, template.id == default_id, language, cx));
    }
    group = group.child(
        h_flex()
            .px_4()
            .py_2()
            .child(div().debug_selector(|| "ceteris-tpl-new".into()).child(new_button))
            .into_any_element(),
    );
    vec![group.into_any_element()]
}

/// The open editor's inputs (name, icon, command, args, env), for GPUI tests.
#[cfg(test)]
pub(crate) fn editor_inputs(cx: &App) -> Option<[Entity<InputState>; 5]> {
    let editing = cx.try_global::<EditorState>()?.editing.as_ref()?;
    Some([
        editing.name.clone(),
        editing.icon.clone(),
        editing.command.clone(),
        editing.args.clone(),
        editing.env.clone(),
    ])
}
