//! Ceteris themes inside the appearance picker: groups, live Legado controls, apply.
//!
//! Purpose: the picker shows every theme in Electron's menu order, one header per group
//! (Ceteris, Pearl, Beamer, Legado MD3, Pili, Custom files) and Pebrel's own themes last in
//! their own group. Groups fold like Electron's collapsed series; the current theme's group
//! and the single themes start open. Live Legado themes get seed, style and contrast
//! controls under the preview.
//!
//! Do not resolve themes or read theme files here; `crate::ceteris_themes` owns that.

use std::collections::HashSet;

use gpui::accesskit::Role;
use gpui_component::input::{Input, InputState};

use super::appearance_picker::{AppearanceColors, AppearancePicker, AppearanceSelection};
use super::*;
use crate::ceteris_themes::{self, Entry, Group, LiveParams, LiveSource, Reference};
use crate::i18n::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum PickerGroup {
    Ceteris(Group),
    Pebrel,
}

impl PickerGroup {
    const ORDER: [Self; 7] = [
        Self::Ceteris(Group::Ceteris),
        Self::Ceteris(Group::Pearl),
        Self::Ceteris(Group::Beamer),
        Self::Ceteris(Group::Legado),
        Self::Ceteris(Group::Pili),
        Self::Ceteris(Group::Custom),
        Self::Pebrel,
    ];

    fn key(self) -> usize {
        Self::ORDER.iter().position(|group| *group == self).expect("listed group")
    }

    fn title(self, language: crate::display::UiLanguage) -> String {
        match self {
            Self::Ceteris(Group::Custom) => language.text(Message::CeterisThemesGroupCustom).into(),
            Self::Pebrel => language.text(Message::CeterisThemesGroupPebrel).into(),
            Self::Ceteris(group) => ceteris_themes::catalog()
                .groups
                .iter()
                .find(|info| info.id == group_id(group))
                .map(|info| info.name.clone())
                .expect("catalog lists every built-in group"),
        }
    }
}

fn group_id(group: Group) -> &'static str {
    match group {
        Group::Ceteris => "ceteris",
        Group::Pearl => "pearl",
        Group::Beamer => "beamer",
        Group::Legado => "legado",
        Group::Pili => "pili",
        Group::Custom => "custom",
    }
}

/// Picker-owned Ceteris state; lives and dies with one picker session.
pub(super) struct CeterisPicker {
    /// Built-in entries first (catalog order), user files after them.
    pub(super) entries: Vec<Entry>,
    pub(super) live: LiveParams,
    pub(super) file_errors: Vec<String>,
    collapsed: HashSet<PickerGroup>,
    /// Free hex entry for the live seed, beside the preset swatches.
    seed_input: Entity<InputState>,
    /// Set while code writes the input, so its change event is not taken as typing.
    seed_syncing: bool,
    _subscriptions: Vec<Subscription>,
}

impl CeterisPicker {
    /// Build the built-in entries. `current` is the `custom_theme` setting; a live reference
    /// seeds the live parameters so the controls start where the user left them.
    pub(super) fn open(
        current: Option<&str>,
        window: &mut Window,
        cx: &mut Context<SettingsPane>,
    ) -> Self {
        let live = current
            .and_then(|value| Reference::parse(value).ok())
            .and_then(|reference| match reference {
                Reference::Live { params, .. } => Some(params),
                _ => None,
            })
            .unwrap_or_default();
        let entries = ceteris_themes::builtin_entries(&live);
        let seed_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("#rrggbb")
                .default_value(ceteris_themes::rgb_hex(live.seed))
        });
        let subscriptions = vec![
            cx.subscribe_in(
                &seed_input,
                window,
                |this: &mut SettingsPane, input, event: &InputEvent, _, cx| {
                    if !matches!(event, InputEvent::Change) {
                        return;
                    }
                    let text = input.read(cx).value().to_string();
                    if this.appearance_picker.as_ref().is_some_and(|p| p.ceteris.seed_syncing) {
                        return;
                    }
                    if let Some(seed) = ceteris_themes::legado_live::parse_seed(&text) {
                        this.set_ceteris_live(|live| live.seed = seed, cx);
                    }
                },
            ),
            // Theme files edited while the picker is open show up without reopening it.
            cx.observe_global::<crate::gpui_shell::workspace::ceteris_theme_watch::ThemeFilesChanged>(
                |this: &mut SettingsPane, cx| this.reload_ceteris_files(None, cx),
            ),
        ];
        let mut picker = Self {
            entries,
            live,
            file_errors: Vec::new(),
            collapsed: HashSet::new(),
            seed_input,
            seed_syncing: false,
            _subscriptions: subscriptions,
        };
        picker.fold_except(None);
        picker
    }

    /// Replace the user file entries after the background folder read.
    pub(super) fn adopt_files(&mut self, files: Vec<Entry>, errors: Vec<String>) {
        self.entries.retain(|entry| entry.group != Group::Custom);
        self.entries.extend(files);
        self.file_errors = errors;
    }

    /// Entry for a `custom_theme` value. Live themes match by id whatever their parameters.
    pub(super) fn index_of(&self, value: &str) -> Option<usize> {
        let wanted = Reference::parse(value).ok()?;
        self.entries.iter().position(|entry| match (&entry.reference, &wanted) {
            (Reference::Live { id: a, .. }, Reference::Live { id: b, .. }) => a == b,
            (a, b) => a == b,
        })
    }

    /// Fold every group but the single themes and `open`.
    pub(super) fn fold_except(&mut self, open: Option<PickerGroup>) {
        self.collapsed = PickerGroup::ORDER
            .into_iter()
            .filter(|group| *group != PickerGroup::Ceteris(Group::Ceteris) && Some(*group) != open)
            .collect();
    }

    pub(super) fn is_collapsed(&self, group: PickerGroup) -> bool {
        self.collapsed.contains(&group)
    }

    fn toggle(&mut self, group: PickerGroup) {
        if !self.collapsed.remove(&group) {
            self.collapsed.insert(group);
        }
    }

    /// New live parameters: rebuild the four live entries in place, indices stay valid.
    fn set_live(&mut self, live: LiveParams) {
        for entry in &mut self.entries {
            if let Reference::Live { id, params } = &mut entry.reference {
                *params = live.clone();
                let look = ceteris_themes::live_look(id, &live)
                    .unwrap_or_else(|error| panic!("live theme {id} with {live:?}: {error}"));
                entry.definition = look
                    .definition(&entry.name)
                    .unwrap_or_else(|error| panic!("live theme {id} with {live:?}: {error}"));
                entry.look = look;
            }
        }
        self.live = live;
    }
}

pub(super) fn group_of(picker: &AppearancePicker, choice: AppearanceSelection) -> PickerGroup {
    match choice {
        AppearanceSelection::Ceteris(index) => {
            PickerGroup::Ceteris(picker.ceteris.entries[index].group)
        },
        _ => PickerGroup::Pebrel,
    }
}

/// Visible theme choices per group under the current filter, in menu order. Folded groups
/// still report their choices so the header can show a count.
pub(super) fn grouped_choices(
    picker: &AppearancePicker,
) -> Vec<(PickerGroup, Vec<AppearanceSelection>)> {
    let filter = picker.filter;
    let community = super::theme_community::COMMUNITY_FILTER;
    let mut groups: Vec<(PickerGroup, Vec<AppearanceSelection>)> =
        PickerGroup::ORDER.into_iter().map(|group| (group, Vec::new())).collect();
    for (index, entry) in picker.ceteris.entries.iter().enumerate() {
        let light = entry.definition.appearance.is_light();
        let shown = match filter {
            1 => light,
            2 => !light,
            3 => entry.group == Group::Custom,
            f if f == community => false,
            _ => true,
        };
        if shown {
            let slot = PickerGroup::Ceteris(entry.group).key();
            groups[slot].1.push(AppearanceSelection::Ceteris(index));
        }
    }
    let pebrel = PickerGroup::Pebrel.key();
    groups[pebrel].1 = picker.pebrel_choices();
    groups
}

/// Settings written when a Ceteris theme is applied; mirrors
/// `theme_library::preferences::custom_theme_updates` for a library theme.
pub(super) fn updates(
    entry: &Entry,
    foreground: Option<pebrel_settings::Rgb8>,
) -> Vec<(&'static str, String)> {
    let definition = &entry.definition;
    let card = definition.layout.card;
    vec![
        ("custom_theme", entry.reference.format()),
        ("theme", definition.base.prompt_name().to_owned()),
        ("follow_system_theme", "0".to_owned()),
        ("background", format_hex_rgb(definition.terminal.background)),
        ("theme_foreground", foreground.map(format_hex_rgb).unwrap_or_default()),
        ("pane_card_radius", card.radius.to_string()),
        ("pane_card_gutter", card.gutter.to_string()),
        ("pane_card_shadow", if card.shadow { "1" } else { "0" }.to_owned()),
        ("pane_card_divider", card.divider.to_string()),
    ]
}

impl SettingsPane {
    pub(super) fn theme_group_header(
        &self,
        group: PickerGroup,
        count: usize,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let picker = self.appearance_picker.as_ref().expect("picker is open");
        let collapsed = picker.ceteris.is_collapsed(group);
        let language = crate::gpui_shell::config::ui_language(cx);
        let colors = AppearanceColors::current(cx);
        let title = group.title(language);
        let hint = language.format(
            if collapsed { Message::CeterisThemesExpand } else { Message::CeterisThemesCollapse },
            &[("group", &title)],
        );
        div()
            .id(("theme-group-header", group.key()))
            .debug_selector(move || format!("theme-group-header-{}", group.key()))
            .role(Role::Button)
            .aria_label(hint)
            .w_full()
            .h(px(28.0))
            .px(px(6.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(crate::gpui_shell::ceteris::look::block_radius())
            .cursor_pointer()
            .hover(move |row| row.bg(colors.subtle))
            .child(
                Icon::new(if collapsed { IconName::ChevronRight } else { IconName::ChevronDown })
                    .size(px(14.0))
                    .text_color(colors.secondary),
            )
            .child(div().text_size(px(12.0)).font_semibold().text_color(colors.ink).child(title))
            .child(div().text_size(px(10.5)).text_color(colors.muted).child(count.to_string()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(picker) = this.appearance_picker.as_mut() {
                    picker.ceteris.toggle(group);
                    picker.refresh_options(cx);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// Seed, style and contrast controls for a live Legado draft, else `None`.
    pub(super) fn ceteris_live_controls(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let picker = self.appearance_picker.as_ref()?;
        let AppearanceSelection::Ceteris(index) = picker.draft else { return None };
        let entry = picker.ceteris.entries.get(index)?;
        let source = entry.live()?;
        let live = picker.ceteris.live.clone();
        let language = crate::gpui_shell::config::ui_language(cx);
        let colors = AppearanceColors::current(cx);
        let label = |text: &'static str| {
            div().w_full().text_size(px(10.5)).text_color(colors.secondary).child(text)
        };
        let chip = |id: (&'static str, usize), text: String, selected: bool| {
            div()
                .id(id)
                .px(px(8.0))
                .h(px(24.0))
                .flex()
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(if selected { colors.primary } else { colors.control })
                .when(selected, |chip| chip.bg(colors.selected))
                .text_size(px(10.5))
                .text_color(colors.ink)
                .cursor_pointer()
                .role(Role::RadioButton)
                .aria_label(text.clone())
                .child(text)
        };
        let mut panel = v_flex()
            .debug_selector(|| "ceteris-live-controls".to_owned())
            .w_full()
            .mt(px(14.0))
            .pt(px(12.0))
            .gap(px(7.0))
            .border_t_1()
            .border_color(colors.line);
        match source {
            LiveSource::Seed => {
                panel = panel.child(label(language.text(Message::CeterisThemesSeed))).child(
                    h_flex().w_full().flex_wrap().gap(px(5.0)).children(
                        seed_presets().into_iter().enumerate().map(|(i, seed)| {
                            let selected = live.seed == seed;
                            let hex = ceteris_themes::rgb_hex(seed);
                            div()
                                .id(("ceteris-seed", i))
                                .debug_selector(move || format!("ceteris-seed-{i}"))
                                .size(px(20.0))
                                .rounded_full()
                                .border_2()
                                .border_color(if selected { colors.ink } else { colors.control })
                                .bg(rgb_hsla(seed[0], seed[1], seed[2]))
                                .cursor_pointer()
                                .role(Role::RadioButton)
                                .aria_label(hex.clone())
                                .tooltip(move |window, cx| {
                                    gpui_component::tooltip::Tooltip::new(hex.clone())
                                        .build(window, cx)
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_ceteris_live(|live| live.seed = seed, cx);
                                    this.sync_seed_input(window, cx);
                                }))
                        }),
                    ),
                );
                let input = picker.ceteris.seed_input.clone();
                let valid =
                    ceteris_themes::legado_live::parse_seed(&input.read(cx).value()).is_some();
                panel = panel.child(
                    h_flex()
                        .debug_selector(|| "ceteris-seed-hex".to_owned())
                        .w_full()
                        .gap(px(6.0))
                        .child(div().text_size(px(10.5)).text_color(colors.secondary).child("HEX"))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h(px(26.0))
                                .px(px(6.0))
                                .rounded(crate::gpui_shell::ceteris::look::block_radius())
                                .border_1()
                                .border_color(if valid {
                                    colors.control
                                } else {
                                    cx.theme().danger
                                })
                                .child(
                                    Input::new(&input)
                                        .h(px(24.0))
                                        .appearance(false)
                                        .bordered(false)
                                        .focus_bordered(false),
                                ),
                        ),
                );
            },
            LiveSource::Accent => {
                let accent = crate::platform::accent_color::system_accent().ok().flatten();
                panel = panel.child(label(language.text(Message::CeterisThemesAccent))).child(
                    match accent {
                        Some(rgb) => h_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .size(px(14.0))
                                    .rounded_full()
                                    .bg(rgb_hsla(rgb[0], rgb[1], rgb[2])),
                            )
                            .child(div().text_size(px(10.5)).child(ceteris_themes::rgb_hex(rgb))),
                        None => h_flex().child(
                            div()
                                .text_size(px(10.5))
                                .text_color(colors.secondary)
                                .child(language.text(Message::CeterisThemesNoAccent)),
                        ),
                    },
                );
            },
        }
        panel = panel.child(label(language.text(Message::CeterisThemesStyle))).child(
            h_flex().w_full().flex_wrap().gap(px(4.0)).children(
                ceteris_themes::legado_live::STYLES.into_iter().enumerate().map(|(i, style)| {
                    chip(("ceteris-style", i), style_label(style).to_owned(), live.style == style)
                        .debug_selector(move || format!("ceteris-style-{i}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_ceteris_live(|live| live.style = style, cx);
                        }))
                }),
            ),
        );
        panel = panel.child(label(language.text(Message::CeterisThemesContrast))).child(
            h_flex().gap(px(4.0)).children(
                ceteris_themes::legado_live::CONTRASTS.into_iter().enumerate().map(
                    |(i, (contrast, _))| {
                        let text = language.text(match contrast {
                            "medium" => Message::CeterisThemesContrastMedium,
                            "high" => Message::CeterisThemesContrastHigh,
                            _ => Message::CeterisThemesContrastStandard,
                        });
                        chip(("ceteris-contrast", i), text.to_owned(), live.contrast == contrast)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_ceteris_live(|live| live.contrast = contrast, cx);
                            }))
                    },
                ),
            ),
        );
        Some(panel)
    }

    /// Show the current seed in the hex field after a swatch click.
    fn sync_seed_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.appearance_picker.as_mut() else { return };
        let text = ceteris_themes::rgb_hex(picker.ceteris.live.seed);
        let input = picker.ceteris.seed_input.clone();
        picker.ceteris.seed_syncing = true;
        input.update(cx, |state, cx| state.set_value(text, window, cx));
        if let Some(picker) = self.appearance_picker.as_mut() {
            picker.ceteris.seed_syncing = false;
        }
    }

    fn set_ceteris_live(&mut self, change: impl FnOnce(&mut LiveParams), cx: &mut Context<Self>) {
        let Some(picker) = self.appearance_picker.as_mut() else { return };
        if picker.apply_busy {
            return;
        }
        let mut live = picker.ceteris.live.clone();
        change(&mut live);
        if live != picker.ceteris.live {
            picker.ceteris.set_live(live);
            picker.foreground_override = None;
            picker.mark_touched();
        }
        cx.notify();
    }

    /// Warnings and folder errors to show under the preview for the current draft.
    pub(super) fn ceteris_notes(&self, cx: &App) -> Option<gpui::Div> {
        let picker = self.appearance_picker.as_ref()?;
        let mut notes: Vec<String> = match picker.draft {
            AppearanceSelection::Ceteris(index) => picker.ceteris.entries[index].warnings.clone(),
            _ => Vec::new(),
        };
        let language = crate::gpui_shell::config::ui_language(cx);
        notes.extend(
            picker
                .ceteris
                .file_errors
                .iter()
                .map(|error| language.format(Message::CeterisThemesFileError, &[("error", error)])),
        );
        if notes.is_empty() {
            return None;
        }
        let colors = AppearanceColors::current(cx);
        Some(
            v_flex()
                .w_full()
                .mt(px(10.0))
                .gap(px(4.0))
                .text_size(px(10.0))
                .text_color(colors.secondary)
                .children(notes.into_iter().map(|note| div().w_full().child(note))),
        )
    }
}

/// Seed swatches: the Legado default and the 19 PiliPlus seed colours, so the seed picker
/// offers the palettes Ceteris already ships.
fn seed_presets() -> Vec<[u8; 3]> {
    let catalog = ceteris_themes::catalog();
    let mut seeds = vec![LiveParams::default().seed];
    for theme in &catalog.themes {
        if let Some(seed) = theme.seed.as_deref().and_then(ceteris_themes::legado_live::parse_seed)
        {
            if !seeds.contains(&seed) {
                seeds.push(seed);
            }
        }
    }
    seeds
}

/// Style names as the Electron controls show them (English in every language).
fn style_label(style: &str) -> &'static str {
    match style {
        "tonalSpot" => "Tonal Spot",
        "neutral" => "Neutral",
        "vibrant" => "Vibrant",
        "expressive" => "Expressive",
        "rainbow" => "Rainbow",
        "fruitSalad" => "Fruit Salad",
        "monochrome" => "Monochrome",
        "fidelity" => "Fidelity",
        "content" => "Content",
        other => unreachable!("legado_live::STYLES has no style {other}"),
    }
}

impl SettingsPane {
    /// Re-read the theme files in the background. With `select`, the file at that path
    /// becomes the draft and is applied, as Electron switches to a theme it just created.
    fn reload_ceteris_files(&mut self, select: Option<std::path::PathBuf>, cx: &mut Context<Self>) {
        let Some(picker) = self.appearance_picker.as_ref() else { return };
        let session = picker.custom_load_seq;
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let (files, errors) = executor.spawn(async { ceteris_themes::file_entries() }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(picker) = this.appearance_picker.as_mut() else { return };
                if picker.custom_load_seq != session {
                    return;
                }
                // Indices of user files shift on reload; keep the draft on the same file.
                let draft_file = match picker.draft {
                    AppearanceSelection::Ceteris(index) => {
                        picker.ceteris.entries[index].file.clone()
                    },
                    _ => None,
                };
                picker.ceteris.adopt_files(files, errors);
                if let Some(path) = select.clone().or(draft_file.clone()) {
                    let found =
                        picker.ceteris.entries.iter().position(|e| e.file.as_ref() == Some(&path));
                    match found {
                        Some(index) => picker.draft = AppearanceSelection::Ceteris(index),
                        // The draft's file was deleted or renamed: fall back to the default.
                        None if draft_file.is_some() => {
                            picker.draft = AppearanceSelection::Ceteris(0);
                        },
                        None => {},
                    }
                }
                if select.is_some() {
                    picker.ceteris.collapsed.remove(&PickerGroup::Ceteris(Group::Custom));
                }
                picker.refresh_options(cx);
                if select.is_some() {
                    this.apply_appearance_selection(window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// "New theme from current", "Edit theme file" and "Open themes folder" (Electron
    /// ThemePicker custom actions), under the preview.
    pub(super) fn ceteris_file_actions(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let picker = self.appearance_picker.as_ref()?;
        if !picker.draft.is_theme() {
            return None;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let colors = AppearanceColors::current(cx);
        let busy = picker.apply_busy || picker.custom_loading;
        let file = match picker.draft {
            AppearanceSelection::Ceteris(index) => picker.ceteris.entries[index].file.clone(),
            _ => None,
        };
        let action = |id: &'static str, text: &'static str| {
            Button::new(id)
                .debug_selector(move || id.to_owned())
                .label(text)
                .ghost()
                .h(px(26.0))
                .px(px(8.0))
                .text_size(px(10.5))
                .rounded_full()
                .text_color(colors.primary)
                .disabled(busy)
        };
        let new_button =
            action("ceteris-theme-new", language.text(Message::CeterisThemesNewFromCurrent))
                .tooltip(language.text(Message::CeterisThemesNewHint))
                .on_click(cx.listener(|this, _, _, cx| this.new_theme_from_draft(cx)));
        let folder_button =
            action("ceteris-theme-folder", language.text(Message::CeterisThemesOpenFolder))
                .tooltip(language.text(Message::CeterisThemesFolderHint))
                .on_click(cx.listener(|this, _, _, cx| {
                    let dir = ceteris_themes::custom_css::themes_dir();
                    let result = ceteris_themes::ensure_theme_folder(&dir).and_then(|()| {
                        crate::platform::file_manager::open(&dir)
                            .map_err(|error| format!("open {}: {error}", dir.display()))
                    });
                    this.ceteris_file_result(result, cx);
                }));
        let edit_button = file.map(|file| {
            action("ceteris-theme-edit", language.text(Message::CeterisThemesEditFile)).on_click(
                cx.listener(move |this, _, _, cx| {
                    let result = crate::platform::file_manager::open(&file)
                        .map_err(|error| format!("open {}: {error}", file.display()));
                    this.ceteris_file_result(result, cx);
                }),
            )
        });
        Some(
            h_flex()
                .w_full()
                .mt(px(12.0))
                .flex_wrap()
                .justify_center()
                .gap(px(4.0))
                .child(new_button)
                .children(edit_button)
                .child(folder_button),
        )
    }

    fn ceteris_file_result(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        let Err(error) = result else { return };
        let language = crate::gpui_shell::config::ui_language(cx);
        if let Some(picker) = self.appearance_picker.as_mut() {
            picker.error =
                Some(language.format(Message::CeterisThemesFileActionError, &[("error", &error)]));
        }
        cx.notify();
    }

    /// Write the draft's colours into a new theme file, open it in the default editor, then
    /// select and apply it.
    fn new_theme_from_draft(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.appearance_picker.as_ref() else { return };
        let from_definition = |definition: &pebrel_settings::ThemeDefinition| {
            ceteris_themes::template::TemplateValues::from_definition(
                &format!("My {}", definition.name),
                definition,
            )
        };
        let values = match picker.draft {
            AppearanceSelection::Ceteris(index) => {
                let entry = &picker.ceteris.entries[index];
                ceteris_themes::template::TemplateValues::from_look(
                    &format!("My {}", entry.name),
                    &entry.look,
                )
            },
            AppearanceSelection::Custom(index) => match picker.custom_definitions.get(index) {
                Some(definition) => from_definition(definition),
                None => return,
            },
            AppearanceSelection::Theme(name) => {
                from_definition(&pebrel_settings::ThemeDefinition::from_builtin(name))
            },
            AppearanceSelection::Icon(_) => return,
        };
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let created = executor
                .spawn(async move {
                    let path = ceteris_themes::create_theme_file(&values)?;
                    crate::platform::file_manager::open(&path)
                        .map_err(|error| format!("open {}: {error}", path.display()))?;
                    Ok::<_, String>(path)
                })
                .await;
            let _ = this.update(cx, |this, cx| match created {
                Ok(path) => this.reload_ceteris_files(Some(path), cx),
                Err(error) => this.ceteris_file_result(Err(error), cx),
            });
        })
        .detach();
    }
}
