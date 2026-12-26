//! Model and effort pickers (`model-effort`, `folder-agent-defaults-row`,
//! ADR-038): the folder row `CC [Opus] [high]` for the sidebar and the
//! shared bracket buttons the per tab controls use.
//!
//! Entry points for other features:
//! - [`folder_row`]: the row under an opened folder, one line per agent with
//!   tabs there. The sidebar owns where it goes.
//! - [`folder_pick`]: the folder's pick, read when a new agent tab starts
//!   (`terminal/view/ceteris_model.rs`).
//! - [`pick_buttons`]: a model button with a menu and an effort button with a
//!   line of levels (`effort_bar.rs`); the tab controls use them with a
//!   callback that relaunches the agent.
//!
//! Grey values show the agent's own settings (Claude `settings.json`, Codex
//! `config.toml`), read on the background executor and cached
//! ([`OPTIONS_TTL`]). Picking the value that is already chosen again, or the
//! "Agent setting" row, returns to following the agent.
//!
//! Do not write the agents' files here; folder picks go to
//! `crate::ceteris::folder_models` only.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Global, IntoElement as _, ParentElement as _, SharedString, Styled as _,
    Window, div, px,
};
use gpui_component::button::Button;
use crate::gpui_shell::ceteris::silk_menu::DropdownMenu as _;
use gpui_component::menu::PopupMenuItem;
use gpui_component::{ActiveTheme as _, h_flex};

use crate::ceteris::agent_model::ModelAgent;
use crate::ceteris::agent_model_options::{self, ModelEffort, Options, model_label};
use crate::ceteris::agent_skills::Dirs;
use crate::ceteris::folder_models::{self, FolderModel};
use crate::i18n::Message;

/// How long the agents' own settings are trusted before they are read again.
pub(crate) const OPTIONS_TTL: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Model,
    Effort,
}

#[derive(Default)]
struct OptionsCache {
    claude: Options,
    codex: Options,
    read_at: Option<Instant>,
    loading: bool,
}
impl Global for OptionsCache {}

/// Menu contents for `agent`; starts a background refresh when stale. The
/// first call returns empty own values until the read lands.
pub(crate) fn options(agent: ModelAgent, cx: &mut App) -> Options {
    if !cx.has_global::<OptionsCache>() {
        cx.set_global(OptionsCache::default());
    }
    let cache = cx.global::<OptionsCache>();
    let stale = cache.read_at.is_none_or(|at| at.elapsed() >= OPTIONS_TTL);
    let out = match agent {
        ModelAgent::Claude => cache.claude.clone(),
        ModelAgent::Codex => cache.codex.clone(),
    };
    if stale && !cache.loading {
        cx.global_mut::<OptionsCache>().loading = true;
        let read = cx.background_executor().spawn(async {
            let dirs = Dirs::from_env();
            let read = |agent: ModelAgent| {
                let (options, errors) = agent_model_options::options(agent, &dirs);
                for error in errors {
                    log::warn!("model_effort: {} settings: {error}", agent.command());
                }
                options
            };
            (read(ModelAgent::Claude), read(ModelAgent::Codex))
        });
        cx.spawn(async move |cx| {
            let (claude, codex) = read.await;
            cx.update(|cx| {
                let cache = cx.global_mut::<OptionsCache>();
                let changed = cache.claude != claude || cache.codex != codex;
                *cache =
                    OptionsCache { claude, codex, read_at: Some(Instant::now()), loading: false };
                if changed {
                    cx.refresh_windows();
                }
            });
        })
        .detach();
    }
    out
}

/// Fills the menus from the built in model list with no agent settings and
/// no background read, so tests never read the real agent folders.
#[cfg(test)]
pub(crate) fn seed_options_for_tests(cx: &mut App) {
    let missing = std::env::temp_dir().join("ceteris-model-effort-test-missing");
    let dirs = Dirs { home: missing.clone(), claude: missing.clone(), codex: missing };
    let (claude, _) = agent_model_options::options(ModelAgent::Claude, &dirs);
    let (codex, _) = agent_model_options::options(ModelAgent::Codex, &dirs);
    cx.set_global(OptionsCache { claude, codex, read_at: Some(Instant::now()), loading: false });
}

#[derive(Default)]
struct FolderCache {
    items: Option<Vec<FolderModel>>,
}
impl Global for FolderCache {}

fn folder_items(cx: &mut App) -> &[FolderModel] {
    if !cx.has_global::<FolderCache>() {
        cx.set_global(FolderCache::default());
    }
    if cx.global::<FolderCache>().items.is_none() {
        // One small file, read once per process; later changes go through set_folder_pick.
        let path = folder_models::store_path();
        let items = folder_models::load_from(&path).unwrap_or_else(|error| {
            log::warn!("model_effort: folder picks not loaded: {error}");
            Vec::new()
        });
        cx.global_mut::<FolderCache>().items = Some(items);
    }
    cx.global::<FolderCache>().items.as_deref().expect("loaded above")
}

/// The folder's pick for new `agent` tabs; empty values follow the agent.
pub(crate) fn folder_pick(folder: &str, agent: ModelAgent, cx: &mut App) -> ModelEffort {
    folder_models::pick_for(folder_items(cx), folder, agent)
}

/// The shell line for a new agent tab with the folder's flags, if any.
pub(crate) fn folder_launch_line(line: &str, folder: &str, cx: &mut App) -> Option<String> {
    folder_models::launch_line(line, folder_items(cx), folder)
}

/// Saves the folder's pick and redraws every window.
fn set_folder_pick(
    folder: &str,
    agent: ModelAgent,
    pick: ModelEffort,
    window: &mut Window,
    cx: &mut App,
) {
    match folder_models::set_in(&folder_models::store_path(), folder, agent, &pick) {
        Ok(items) => {
            cx.global_mut::<FolderCache>().items = Some(items);
            cx.refresh_windows();
        },
        Err(error) => {
            log::warn!("model_effort: folder={folder} {}: {error}", agent.command());
            crate::gpui_shell::toast::toast(
                window,
                cx,
                crate::gpui_shell::toast::ToastKind::Warning,
                error.to_string(),
            );
        },
    }
}

/// Called with the field and the new value (`""` follows the agent).
pub(crate) type OnPick = Rc<dyn Fn(Field, String, &mut Window, &mut App)>;

/// How [`pick_buttons`] draws its two buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PickLook {
    /// Outlined buttons as tall as the sidebar's chips, for the folder row.
    Compact,
    /// The tab's bottom row: as tall as the split layout buttons beside them,
    /// outlined with the block radius like the bell (user, 2026-12-25).
    Bar,
}

fn shown(
    value: &str,
    reported: &str,
    own: &str,
    label: impl Fn(&str) -> String,
    language: crate::i18n::UiLanguage,
) -> (String, bool) {
    if !value.is_empty() {
        (label(value), false)
    } else if !reported.is_empty() {
        (label(reported), false)
    } else if !own.is_empty() {
        (label(own), true)
    } else {
        (language.text(Message::CeterisModelDefault).to_owned(), true)
    }
}

/// Two bracket buttons `[model] [effort]` with menus. `pick` is what
/// Ceteris sets; where it is empty the button shows what the agent reported
/// it runs (`reported`, from its transcript), else the agent's own setting
/// in grey. `id` keeps element ids unique per place.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pick_buttons(
    id: SharedString,
    agent: ModelAgent,
    pick: &ModelEffort,
    reported: &ModelEffort,
    options: &Options,
    look: PickLook,
    on_pick: OnPick,
    cx: &App,
) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let muted = cx.theme().muted_foreground;
    let (model_text, model_grey) = shown(
        &pick.model,
        &reported.model,
        &options.own.model,
        |v| model_label(agent, v),
        language,
    );
    let (effort_text, effort_grey) =
        shown(&pick.effort, &reported.effort, &options.own.effort, str::to_owned, language);
    let follow = |own: &str| {
        let own = if own.is_empty() {
            language.text(Message::CeterisModelDefault).to_owned()
        } else {
            own.to_owned()
        };
        language.format(Message::CeterisModelFollow, &[("value", &own)])
    };

    let models: Vec<(String, String)> =
        options.models.iter().map(|choice| (choice.id.clone(), choice.label.clone())).collect();
    let efforts = options.efforts_for(&pick.model);
    let menu_for =
        |field: Field, items: Vec<(String, String)>, current: String, own_label: String| {
            let on_pick = on_pick.clone();
            move |menu: gpui_component::menu::PopupMenu,
                  _: &mut Window,
                  _: &mut gpui::Context<gpui_component::menu::PopupMenu>| {
                let follow_pick = on_pick.clone();
                let mut menu = menu.item(
                    PopupMenuItem::new(own_label.clone()).checked(current.is_empty()).on_click(
                        move |_, window, cx| follow_pick(field, String::new(), window, cx),
                    ),
                );
                menu = menu.separator();
                for (value, label) in &items {
                    let on_pick = on_pick.clone();
                    let chosen = current.eq_ignore_ascii_case(value);
                    // Picking the chosen value again follows the agent again.
                    let next = if chosen { String::new() } else { value.clone() };
                    menu =
                        menu.item(PopupMenuItem::new(label.clone()).checked(chosen).on_click(
                            move |_, window, cx| on_pick(field, next.clone(), window, cx),
                        ));
                }
                menu
            }
        };
    let button = |suffix: &str, text: String, grey: bool| {
        let button = Button::new(SharedString::from(format!("{id}-{suffix}"))).child(
            div()
                    .when_grey(grey, muted)
                    .child(text),
        );
        match look {
            PickLook::Compact => button
                .outline()
                .h(px(super::look::CHIP))
                .px_2()
                .text_size(px(super::look::BLOCK_TEXT))
                .rounded(super::look::block_radius()),
            PickLook::Bar => button
                .outline()
                .h(px(crate::gpui_shell::ceteris::look::BAR_BUTTON))
                .px_2()
                .text_size(px(crate::gpui_shell::ceteris::look::BLOCK_TEXT))
                .rounded(crate::gpui_shell::ceteris::look::block_radius()),
        }
    };
    let model_menu = menu_for(
        Field::Model,
        models,
        pick.model.clone(),
        follow(&model_label(agent, &options.own.model)),
    );
    let levels = super::effort_bar::Levels {
        all: efforts,
        chosen: pick.effort.clone(),
        shown: [&pick.effort, &reported.effort, &options.own.effort]
            .into_iter()
            .find(|effort| !effort.is_empty())
            .cloned()
            .unwrap_or_default(),
        follow: follow(&options.own.effort),
    };
    let on_level: super::effort_bar::OnLevel = {
        let on_pick = on_pick.clone();
        Rc::new(move |level, window, cx| on_pick(Field::Effort, level, window, cx))
    };
    // The menus open upwards: in the tab's bottom row a menu below the
    // button would start under the window's edge.
    let anchor = match look {
        PickLook::Compact => gpui::Anchor::TopLeft,
        PickLook::Bar => gpui::Anchor::BottomLeft,
    };
    // Buttons side by side 8 apart (option B).
    h_flex()
        .gap_2()
        .child(
            button("model", model_text, model_grey).dropdown_menu_with_anchor(anchor, model_menu),
        )
        .child(super::effort_bar::popover(
            id.clone(),
            button("effort", effort_text, effort_grey),
            anchor,
            levels,
            on_level,
        ))
        .into_any_element()
}

trait GreyText {
    fn when_grey(self, grey: bool, color: gpui::Hsla) -> Self;
}
impl GreyText for gpui::Div {
    fn when_grey(self, grey: bool, color: gpui::Hsla) -> Self {
        if grey { self.text_color(color) } else { self }
    }
}

/// Where the folder row puts its parts, measured from the row's left edge:
/// the agent tag is centred on `tag_center` and the buttons start at
/// `buttons_start`. The opened folder passes its tab rows' dot centre and
/// title start, so `CC` sits in the dot column and the buttons line up with
/// the tab names.
pub(crate) struct RowColumns {
    pub tag_center: f32,
    pub buttons_start: f32,
}

/// Width of the box the agent tag (`CC`, `CX`) is centred in.
const TAG_WIDTH: f32 = 20.0;

/// The folder row: one line `CC [model] [effort]` per agent in `agents`
/// (the agents with tabs in this folder). Picks apply to new tabs only.
pub(crate) fn folder_row(
    folder: &str,
    agents: &[ModelAgent],
    columns: &RowColumns,
    cx: &mut App,
) -> AnyElement {
    let tag_left = (columns.tag_center - TAG_WIDTH / 2.0).max(0.0);
    let gap = (columns.buttons_start - tag_left - TAG_WIDTH).max(0.0);
    let muted = cx.theme().muted_foreground;
    let mut rows = Vec::new();
    for &agent in agents {
        let options = options(agent, cx);
        let pick = folder_pick(folder, agent, cx);
        let folder_key = folder.to_owned();
        let current = pick.clone();
        let on_pick: OnPick = Rc::new(move |field, value, window, cx| {
            let mut next = current.clone();
            match field {
                Field::Model => next.model = value,
                Field::Effort => next.effort = value,
            }
            set_folder_pick(&folder_key, agent, next, window, cx);
        });
        let tag = match agent {
            ModelAgent::Claude => "CC",
            ModelAgent::Codex => "CX",
        };
        let id = SharedString::from(format!(
            "ceteris-folder-model-{}-{}",
            agent.command(),
            hash(folder)
        ));
        rows.push(
            h_flex()
                .pl(px(tag_left))
                .gap(px(gap))
                .items_center()
                .child(
                    h_flex()
                        .w(px(TAG_WIDTH))
                        .flex_shrink_0()
                        .justify_center()
                        .text_size(px(super::look::BLOCK_TEXT))
                        .text_color(muted)
                        .child(tag),
                )
                .child(pick_buttons(
                    id,
                    agent,
                    &pick,
                    &ModelEffort::default(),
                    &options,
                    PickLook::Compact,
                    on_pick,
                    cx,
                ))
                .into_any_element(),
        );
    }
    gpui_component::v_flex().gap_1().children(rows).into_any_element()
}

fn hash(text: &str) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.to_lowercase().hash(&mut hasher);
    hasher.finish()
}
