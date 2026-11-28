//! Settings rows of `name-commands` (ADR-020) on the Ceteris page: the switch
//! and the list editor. The list is edited as its stored text
//! (`name=command;name=command`), checked by `format_commands` before it is
//! saved, so a bad entry is named instead of silently dropped.
//!
//! The typing itself happens in `terminal/view/ceteris_prompting.rs`.
//! Do not write the settings file directly; save through
//! `SettingsPane::persist`.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, Global, IntoElement, ParentElement as _, Render,
    Styled as _, WeakEntity, Window, div,
};
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::h_flex;
use gpui_component::input::{Input, InputState};
use pebrel_settings::ceteris::name_commands::{
    NameCommandSettings, format_commands, parse_commands,
};

use crate::gpui_shell::settings_pane::SettingsPane;
use crate::i18n::Message;

pub(crate) struct ListEditor {
    pane: WeakEntity<SettingsPane>,
    list: Entity<InputState>,
    status: Option<Result<(), String>>,
}

#[derive(Default)]
struct Slot(Option<Entity<ListEditor>>);
impl Global for Slot {}

/// Checks the edited text: every entry must parse, so nothing is dropped
/// without the user seeing why.
///
/// # Errors
/// Names the first entry that is not `name=command` with a valid name and
/// command, or a repeated name.
pub(crate) fn checked_list(text: &str) -> Result<String, String> {
    let entries: Vec<&str> = text.split(';').filter(|e| !e.trim().is_empty()).collect();
    let parsed = parse_commands(text);
    if parsed.len() != entries.len() {
        let bad = entries
            .iter()
            .find(|entry| parse_commands(entry).is_empty())
            .map_or_else(|| "a repeated name".to_owned(), |entry| format!("{:?}", entry.trim()));
        return Err(format!("{bad} is not name=command (name: letters, digits, _ . -)"));
    }
    format_commands(&parsed)
}

impl ListEditor {
    fn save(&mut self, cx: &mut Context<Self>) {
        let result = checked_list(&self.list.read(cx).value()).and_then(|stored| {
            let updates = [(NameCommandSettings::COMMANDS_KEY, stored)];
            self.pane
                .update(cx, |pane, cx| pane.persist(&updates, cx))
                .map_err(|_| "the settings page was closed; open it again".to_owned())
        });
        self.status = Some(result);
        cx.notify();
    }
}

impl Render for ListEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        let status = match &self.status {
            None => String::new(),
            Some(Ok(())) => language.text(Message::CeterisNameCommandsSaved).to_owned(),
            Some(Err(error)) => {
                language.format(Message::CeterisNameCommandsSaveFailed, &[("error", error)])
            },
        };
        h_flex()
            .w_full()
            .gap_2()
            .child(div().flex_1().child(Input::new(&self.list)))
            .child(
                Button::new("ceteris-name-commands-save")
                    .label(language.text(Message::CeterisNameCommandsSave))
                    .small()
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            )
            .child(div().text_sm().child(status))
    }
}

fn editor(window: &mut Window, cx: &mut Context<SettingsPane>) -> Entity<ListEditor> {
    if let Some(editor) = cx.try_global::<Slot>().and_then(|slot| slot.0.clone())
        && editor.read(cx).pane.upgrade().is_some_and(|pane| pane == cx.entity())
    {
        return editor;
    }
    let commands = crate::gpui_shell::config::ceteris(cx)
        .map(|ceteris| ceteris.name_commands.commands.clone())
        .unwrap_or_default();
    let text = format_commands(&commands).unwrap_or_default();
    let text = if text == "-" { String::new() } else { text };
    let pane = cx.entity().downgrade();
    let editor = cx.new(|cx| ListEditor {
        pane,
        list: cx.new(|cx| InputState::new(window, cx).default_value(text)),
        status: None,
    });
    cx.set_global(Slot(Some(editor.clone())));
    editor
}

pub(crate) fn rows(
    pane: &mut SettingsPane,
    window: &mut Window,
    cx: &mut Context<SettingsPane>,
) -> Vec<AnyElement> {
    let language = crate::gpui_shell::config::ui_language(cx);
    let editor = editor(window, cx);
    let enabled = pane
        .switch_row(
            NameCommandSettings::ENABLED_KEY,
            language.text(Message::CeterisNameCommandsEnabledLabel),
            language.text(Message::CeterisNameCommandsEnabledDescription),
            pane.runtime.ceteris.name_commands.enabled,
            cx,
        )
        .into_any_element();
    let list = pane
        .row(
            language.text(Message::CeterisNameCommandsListLabel),
            language.text(Message::CeterisNameCommandsListDescription),
            editor,
            cx,
        )
        .into_any_element();
    vec![
        pane.group(language.text(Message::CeterisNameCommandsRowsTitle), cx)
            .child(enabled)
            .child(list)
            .into_any_element(),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn checked_list_names_the_bad_entry_and_keeps_good_ones() {
        assert_eq!(
            super::checked_list("plan=/omc:plan; init=/init").unwrap(),
            "plan=/omc:plan;init=/init"
        );
        assert!(super::checked_list("plan=/a;bad name=/b").unwrap_err().contains("bad name"));
        assert!(super::checked_list("a=/x;A=/y").unwrap_err().contains("repeated"));
        assert_eq!(super::checked_list("").unwrap(), "-");
    }
}
