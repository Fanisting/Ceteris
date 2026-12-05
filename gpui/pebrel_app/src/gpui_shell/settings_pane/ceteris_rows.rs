//! Row builders the Ceteris settings page (`gpui_shell/ceteris/settings.rs`)
//! may use. They wrap the pane's own builders so Ceteris rows look and
//! persist exactly like Pebrel rows; add a wrapper here instead of making the
//! private builders public.

use super::*;

impl SettingsPane {
    /// The Ceteris preferences of the snapshot the page renders.
    pub(crate) fn ceteris_settings(&self) -> &pebrel_settings::ceteris::CeterisSettings {
        &self.runtime.ceteris
    }

    /// On/off row that writes `key=1|0`.
    pub(crate) fn ceteris_switch_row(
        &self,
        key: &'static str,
        label: &'static str,
        description: &'static str,
        checked: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        self.switch_row(key, label, description, checked, cx).into_any_element()
    }

    /// Short fixed choice row that writes `key=<value>`. `choices` pairs the
    /// stored value with its label.
    pub(crate) fn ceteris_choice_row(
        &self,
        key: &'static str,
        label: &'static str,
        description: &'static str,
        choices: &[(&'static str, &'static str)],
        selected: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let buttons = choices.iter().map(|(value, text)| {
            let value = *value;
            Button::new(SharedString::from(format!("settings-choice-{key}-{value}")))
                .debug_selector(move || format!("settings-choice-{key}-{value}"))
                .label(*text)
                .small()
                .selected(value == selected)
                .when(value != selected, |button| button.ghost())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.persist(&[(key, value.to_owned())], cx);
                }))
        });
        self.row(label, description, h_flex().gap_1().children(buttons), cx).into_any_element()
    }

    /// Row with one action button; `on_click` runs with the pane.
    pub(crate) fn ceteris_button_row(
        &self,
        id: &'static str,
        label: &'static str,
        description: &'static str,
        button_label: &'static str,
        on_click: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let button = Button::new(id)
            .debug_selector(move || id.to_owned())
            .label(button_label)
            .small()
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)));
        self.row(label, description, button, cx).into_any_element()
    }

    /// Persist Ceteris preference updates and refresh every window, exactly
    /// like a Pebrel row does.
    /// A switch of the settings page set from Ceteris code (the import
    /// turning on start at sign in), with the switch's own side effects.
    pub(crate) fn ceteris_toggle(
        &mut self,
        key: &'static str,
        value: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle(key, value, window, cx);
    }

    pub(crate) fn ceteris_persist(&mut self, updates: &[(&str, String)], cx: &mut Context<Self>) {
        self.persist(updates, cx);
    }

    /// Persist next prompt suggestion keys (`prompt_suggestions_*`) from a
    /// Ceteris row, and drop the Providers page draft so it shows the saved
    /// provider and model instead of overwriting them on its next save.
    pub(crate) fn ceteris_persist_predictions(
        &mut self,
        updates: &[(&str, String)],
        cx: &mut Context<Self>,
    ) -> std::io::Result<()> {
        self.try_persist(updates, cx)?;
        self.forget_prediction_draft();
        Ok(())
    }
}
