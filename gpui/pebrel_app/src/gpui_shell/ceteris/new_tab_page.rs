//! The new tab page: what a folder shows in the main area when it has no tab
//! selected (Electron `MainPane.tsx` empty state, ADR-034). A path bar like a
//! terminal's, then the detected shells and the installed agents as launch
//! buttons. Frequently used buttons hop in turn and the favourite wears a
//! star; the order never changes, so muscle memory holds.
//!
//! The greeting (user name, ADR-052) and the main agent card (ADR-042) read
//! the profile settings those features save. The main agent's Change button
//! and the version dots come from `new_tab_extras.rs`.
//!
//! Do not launch anything without a click, and never install an agent (red
//! line); a missing agent is simply not listed.

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};

use super::folder_sidebar::{launch_template, rows::template_icon};
use super::folder_store;
use crate::ceteris::template_usage::FrequentTier;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

const HOP: Duration = Duration::from_millis(2400);

/// Built-in templates that go in the Shell section (Electron
/// `SHELL_TEMPLATE_IDS`); every other template, custom ones included, is
/// listed under Agents.
const SHELL_SECTION: &[&str] =
    &[crate::ceteris::templates::SHELL_ID, crate::ceteris::templates::ADMIN_SHELL_ID];

/// The page for this window's open launch page, replacing the tab content,
/// with the file opened over it, if any (`viewer/page.rs`).
pub(crate) fn content_override(
    workspace: &NebulaWorkspace,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> Option<AnyElement> {
    let key = super::viewer::page::page_key(cx.entity_id());
    super::viewer::page::sync(workspace, key, cx);
    let folder = workspace.ceteris_sidebar().launch_page.as_ref()?.folder.clone();
    let page = render(workspace, &folder, window, cx);
    Some(super::viewer::place(key, crate::ceteris::file_viewer::Placement::Full, page, cx))
}

fn section_title(text: impl Into<SharedString>, cx: &Context<NebulaWorkspace>) -> gpui::Div {
    h_flex()
        .gap_2()
        .items_center()
        .text_size(px(12.0))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

fn launch_button(
    id: SharedString,
    icon: AnyElement,
    label: SharedString,
    tier: Option<FrequentTier>,
    cx: &Context<NebulaWorkspace>,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let (border, hover, fg, star) =
        (theme.border, theme.list_hover, theme.foreground, theme.warning);
    h_flex()
        .id(id)
        .w(px(176.0))
        .h(px(44.0))
        .px_3()
        .gap_2()
        .items_center()
        .relative()
        .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL))
        .border_1()
        .border_color(border)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(icon)
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when(tier == Some(FrequentTier::Favorite), |b| {
            b.child(Icon::new(IconName::StarFill).xsmall().text_color(star))
        })
}

/// Frequent buttons hop once per cycle, staggered by position, like a row of
/// small animals peeking up in turn. Others stay still.
fn with_hop(
    button: gpui::Stateful<gpui::Div>,
    tier: Option<FrequentTier>,
    hop_index: usize,
    cx: &Context<NebulaWorkspace>,
) -> AnyElement {
    if tier.is_none() || crate::gpui_shell::config::tab_reveal_instant(cx) {
        return button.into_any_element();
    }
    let offset = hop_index as f32 * 0.18;
    button
        .with_animation(
            SharedString::from(format!("ceteris-hop-{hop_index}")),
            Animation::new(HOP).repeat(),
            move |b, t| {
                let phase = (t - offset).rem_euclid(1.0);
                let lift = if phase < 0.12 {
                    (phase / 0.12 * std::f32::consts::PI).sin() * 3.0
                } else {
                    0.0
                };
                b.top(px(-lift))
            },
        )
        .into_any_element()
}

fn render(
    workspace: &NebulaWorkspace,
    folder: &str,
    _window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let store = folder_store::get(cx);
    let remote = store.folders.get(folder).is_some_and(|b| b.is_remote());
    let installed = store.installed.clone();
    let agents: Vec<crate::ceteris::templates::Template> = store
        .templates
        .visible()
        .filter(|t| !SHELL_SECTION.contains(&t.id.as_str()))
        .filter(|t| installed.as_ref().is_some_and(|ids| ids.contains(&t.id)))
        .cloned()
        .collect();
    let admin_shell = store
        .templates
        .visible()
        .find(|t| t.id == crate::ceteris::templates::ADMIN_SHELL_ID)
        .filter(|t| installed.as_ref().is_some_and(|ids| ids.contains(&t.id)))
        .cloned();
    let shell_template = store.templates.get(crate::ceteris::templates::SHELL_ID).cloned();
    let usage = store.usage.clone();
    let shells = crate::shell_detect::detect_shells();
    let visible_keys: Vec<String> = shells
        .iter()
        .map(|s| format!("shell:{}", s.id))
        .chain(admin_shell.iter().map(|t| t.id.clone()))
        .chain(agents.iter().map(|t| t.id.clone()))
        .collect();
    let tiers = usage.frequent(&visible_keys, crate::ceteris::folders::now_ms());
    let hop_order: Vec<&String> = visible_keys.iter().filter(|k| tiers.contains_key(*k)).collect();
    let tier_of = |key: &str| {
        let tier = tiers.get(key).copied();
        let hop = hop_order.iter().position(|k| k.as_str() == key).unwrap_or(0);
        (tier, hop)
    };
    let theme = cx.theme();
    // No fill of its own: the page shows the panel's colour, the same as the
    // tab row above it, so the panel stays one plain block.
    let (muted, hover) = (theme.muted_foreground, theme.list_hover);

    let path_bar = h_flex()
        .w_full()
        .h(px(28.0))
        .px_3()
        .gap_3()
        .items_center()
        .text_size(px(12.0))
        .text_color(muted)
        .child(language.text(Message::CeterisNewTabPageTitle))
        .child(div().min_w_0().truncate().child(folder.to_owned()));

    let mut column = v_flex().w_full().max_w(px(600.0)).gap_4().p_6();
    if let Some(line) = greeting(language, cx) {
        column = column.child(div().text_size(px(20.0)).child(line));
    }
    if remote {
        column = column
            .child(div().text_color(muted).child(language.text(Message::CeterisNewTabPageRemote)));
        return v_flex().size_full().child(path_bar).child(column).into_any_element();
    }

    let mut shell_grid = h_flex().flex_wrap().gap_2();
    for shell in shells {
        let key = format!("shell:{}", shell.id);
        let (tier, hop) = tier_of(&key);
        let glyph = crate::shell_detect::icon_for_id(&shell.id);
        let icon = div()
            .w(px(18.0))
            .font_family(SharedString::from(crate::font_install::SYMBOL_FONT_FAMILY))
            .child(glyph)
            .into_any_element();
        let folder_id = folder.to_owned();
        shell_grid = shell_grid.child(with_hop(
            launch_button(
                format!("ceteris-ntp-{key}").into(),
                icon,
                shell.name.clone().into(),
                tier,
                cx,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                folder_store::record_usage(cx, &key);
                this.ceteris_open_shell(&folder_id, shell.clone(), window, cx);
            })),
            tier,
            hop,
            cx,
        ));
    }
    if let Some(template) = shell_template.filter(|_| shell_grid_is_empty_hint()) {
        let folder_id = folder.to_owned();
        let icon = template_icon(workspace, &template, 18.0, cx);
        shell_grid = shell_grid.child(
            launch_button("ceteris-ntp-shell".into(), icon, template.name.clone().into(), None, cx)
                .on_click(cx.listener(move |this, _, window, cx| {
                    launch_template(
                        this,
                        &folder_id,
                        crate::ceteris::templates::SHELL_ID,
                        window,
                        cx,
                    );
                })),
        );
    }
    if let Some(template) = admin_shell {
        let (tier, hop) = tier_of(&template.id);
        let icon = template_icon(workspace, &template, 18.0, cx);
        let folder_id = folder.to_owned();
        shell_grid = shell_grid.child(with_hop(
            launch_button(
                "ceteris-ntp-admin-shell".into(),
                icon,
                template.name.clone().into(),
                tier,
                cx,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                launch_template(
                    this,
                    &folder_id,
                    crate::ceteris::templates::ADMIN_SHELL_ID,
                    window,
                    cx,
                );
            })),
            tier,
            hop,
            cx,
        ));
    }
    column = column
        .child(section_title(language.text(Message::CeterisNewTabPageShells), cx))
        .child(shell_grid);

    let refresh = h_flex()
        .id("ceteris-ntp-refresh")
        .size(px(20.0))
        .items_center()
        .justify_center()
        .rounded(crate::gpui_shell::ceteris::look::block_radius())
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(language.text(Message::CeterisNewTabPageRefresh))
                .build(window, cx)
        })
        .on_click(cx.listener(|_, _, _, cx| folder_store::rescan(cx)))
        .child(Icon::new(IconName::Redo).xsmall());
    column = column
        .child(section_title(language.text(Message::CeterisNewTabPageAgents), cx).child(refresh));
    if installed.is_none() {
        column = column.child(
            div().text_color(muted).child(language.text(Message::CeterisNewTabPageChecking)),
        );
    } else if agents.is_empty() {
        column = column.child(
            div().text_color(muted).child(language.text(Message::CeterisNewTabPageNoneInstalled)),
        );
    } else {
        let mut grid = h_flex().flex_wrap().gap_2();
        let main_agent = crate::gpui_shell::config::ceteris(cx)
            .map(|settings| settings.profile.main_agent.clone())
            .unwrap_or_default();
        let mut agents = agents;
        // The main agent (ADR-042) leads as a full width card.
        if let Some(at) = agents.iter().position(|t| t.id == main_agent) {
            let main = agents.remove(at);
            agents.insert(0, main);
        }
        let installed_names: Vec<(String, String)> =
            agents.iter().map(|t| (t.id.clone(), t.name.clone())).collect();
        for template in agents {
            let is_main = template.id == main_agent;
            let dot = super::new_tab_extras::version_dot(&template.id, cx);
            let change = is_main
                .then(|| {
                    super::new_tab_extras::main_change(
                        installed_names.clone(),
                        &main_agent,
                        dot.is_some(),
                        cx,
                    )
                })
                .flatten();
            let (tier, hop) = tier_of(&template.id);
            let icon = template_icon(workspace, &template, 18.0, cx);
            let (folder_id, id) = (folder.to_owned(), template.id.clone());
            let selector = format!("ceteris-ntp-{id}");
            let button = launch_button(
                selector.clone().into(),
                icon,
                template.name.clone().into(),
                tier,
                cx,
            )
            .debug_selector(move || selector.clone())
            .when(dot.is_some(), |button| button.pr(px(34.0)))
            .when(change.is_some(), |button| button.pr(px(110.0)))
            .when(is_main, |button| {
                button.w_full().child(
                    div()
                        .text_size(px(12.0))
                        .text_color(muted)
                        .child(language.text(Message::CeterisNewTabPageMainAgentNote)),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                launch_template(this, &folder_id, &id, window, cx);
            }));
            let button = with_hop(button, tier, hop, cx);
            if dot.is_none() && change.is_none() {
                grid = grid.child(button);
            } else {
                // Extras sit over the button and occlude it (new_tab_extras.rs).
                grid = grid.child(
                    div()
                        .relative()
                        .when(is_main, |wrap| wrap.w_full())
                        .child(button)
                        .children(change)
                        .children(dot),
                );
            }
        }
        column = column.child(grid);
    }
    v_flex()
        .id("ceteris-new-tab-page")
        .debug_selector(|| "ceteris-new-tab-page".into())
        .size_full()
        .overflow_y_scroll()
        .child(path_bar)
        .child(h_flex().w_full().justify_center().child(column))
        .into_any_element()
}

/// The Shell template button only shows when shell detection found nothing,
/// so a plain default shell is always one click away.
fn shell_grid_is_empty_hint() -> bool {
    crate::shell_detect::detect_shells().is_empty()
}

/// "Hi Ada · good morning" (ADR-052), only when the user gave a name.
/// Morning 5 to 11, afternoon 12 to 17, evening otherwise.
fn greeting(language: crate::display::UiLanguage, cx: &Context<NebulaWorkspace>) -> Option<String> {
    use chrono::Timelike as _;
    let name = crate::gpui_shell::config::ceteris(cx)?.profile.user_name.clone();
    if name.is_empty() {
        return None;
    }
    let hour = chrono::Local::now().hour();
    let message = match hour {
        5..=11 => Message::CeterisNewTabPageGreetingMorning,
        12..=17 => Message::CeterisNewTabPageGreetingAfternoon,
        _ => Message::CeterisNewTabPageGreetingEvening,
    };
    Some(language.format(message, &[("name", &name)]))
}
