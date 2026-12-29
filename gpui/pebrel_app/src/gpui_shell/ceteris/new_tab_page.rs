//! The new tab page: what a folder shows in the main area when it has no tab
//! selected (Electron `MainPane.tsx` empty state, ADR-034). A path bar like a
//! terminal's, then the detected shells and the installed agents as launch
//! buttons. Frequently used buttons hop in turn and the favourite wears a
//! star; the order never changes, so muscle memory holds.
//!
//! The main agent card (ADR-042) reads the profile settings that feature
//! saves. The main agent's Change button and the version dots come from
//! `new_tab_extras.rs`.
//!
//! The word "ceteris" above the buttons is `brick_word.rs`.
//!
//! Do not launch anything without a click, and never install an agent (red
//! line); a missing agent is simply not listed.

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};

use super::folder_sidebar::{launch_template, rows::template_icon};
use super::folder_store;
use crate::ceteris::template_usage::FrequentTier;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

/// One round of hops, and how much of it a button moves.
const HOP: Duration = Duration::from_millis(2400);
const HOP_SHARE: f32 = 0.3;
/// How much later in the round each next button starts.
const HOP_STAGGER: f32 = 0.18;
/// Rounds played when the page opens; then the buttons rest. They used to hop
/// for ever, which redrew the whole window as long as the page was open.
const HOP_ROUNDS: f32 = 3.0;

/// How far button `index` is raised, `t` rounds after the page opened, in
/// logical pixels. Silk: a slow 2.5 px swell and settle (sine squared, no
/// sharp start or stop).
fn hop_lift(t: f32, index: usize) -> f32 {
    let own = t - index as f32 * HOP_STAGGER;
    let phase = own.rem_euclid(1.0);
    if own < 0.0 || own >= HOP_ROUNDS || phase >= HOP_SHARE {
        return 0.0;
    }
    (phase / HOP_SHARE * std::f32::consts::PI).sin().powi(2) * 2.5
}

/// How long the page can wait for its next frame while `buttons` hop: one
/// frame while a button moves, up to the next start while all rest, `None`
/// after the last round.
fn next_hop_frame(t: f32, buttons: usize) -> Option<Duration> {
    let wait = (0..buttons)
        .filter_map(|index| {
            let own = t - index as f32 * HOP_STAGGER;
            if own < 0.0 {
                return Some(-own);
            }
            let phase = own.rem_euclid(1.0);
            let round = own.floor();
            if round < HOP_ROUNDS && phase < HOP_SHARE {
                return Some(0.0);
            }
            (round + 1.0 < HOP_ROUNDS).then_some(1.0 - phase)
        })
        .min_by(f32::total_cmp)?;
    Some(HOP.mul_f32(wait).max(crate::gpui_shell::motion::DECOR_FRAME))
}

// Layout of Electron's `.empty-path-state` (global.css, material.css): one
// column at most 720 px wide with 32 x 48 px padding, centred in the panel;
// every section lays its buttons on the same grid,
// `repeat(auto-fill, minmax(160px, 1fr))` with 8 px gaps, so Shell and Agents
// buttons share columns. Option B spacing (shape-spacing.md): 24 between
// sections like settings groups, 12 under a section title, cards with the
// card radius and 10 from icon to label.
const PAGE_MAX_W: f32 = 720.0;
const PAGE_PAD_X: f32 = 48.0;
const PAGE_PAD_Y: f32 = 32.0;
const SECTION_GAP: f32 = crate::display::ui::tokens::space::L;
const TITLE_GAP: f32 = super::look::TITLE_GAP;
const GRID_MIN_CELL: f32 = 160.0;
const GRID_GAP: f32 = 8.0;
/// Launch card height: 20 px line and 14 px padding above and below.
const BUTTON_H: f32 = 48.0;
/// Path bar height, a row on the 4 px grid.
const PATH_BAR_H: f32 = 32.0;

/// Width of the page column inside its padding.
fn column_width(panel_w: f32) -> f32 {
    panel_w.min(PAGE_MAX_W) - 2.0 * PAGE_PAD_X
}

/// Columns of the launch grid in a panel `panel_w` wide (CSS auto-fill:
/// as many 160 px cells as fit, at least one).
fn grid_columns(panel_w: f32) -> u16 {
    (((column_width(panel_w) + GRID_GAP) / (GRID_MIN_CELL + GRID_GAP)).floor() as u16).max(1)
}

/// The main agent the page leads with (Electron `resolveMainAgent`): the
/// saved one when it is installed, else the first installed agent.
fn resolve_main_agent<'a>(
    saved: &str,
    agents: &'a [crate::ceteris::templates::Template],
) -> Option<&'a str> {
    let ids: Vec<&str> = agents
        .iter()
        .map(|t| t.id.as_str())
        .filter(|id| crate::ceteris::main_agent::is_agent(id))
        .collect();
    ids.iter().copied().find(|id| *id == saved).or(ids.first().copied())
}

/// Built-in templates that go in the Shell section (Electron
/// `SHELL_TEMPLATE_IDS`); every other template, custom ones included, is
/// listed under Agents.
const SHELL_SECTION: &[&str] =
    &[crate::ceteris::templates::SHELL_ID, crate::ceteris::templates::ADMIN_SHELL_ID];

/// Agents a server's page always offers. The others are listed when this
/// computer has them; what the server has is not checked, since that could
/// ask for a login just to draw the page.
const REMOTE_AGENTS: &[&str] = &["claude-code", "codex"];

/// Whether the page of a local or remote folder lists agent `id`.
fn lists_agent(id: &str, remote: bool, installed: Option<&std::collections::HashSet<String>>) -> bool {
    installed.is_some_and(|ids| ids.contains(id)) || (remote && REMOTE_AGENTS.contains(&id))
}

/// What the path bar shows: a server folder as `server:path`, not its id.
fn folder_label(folder: &str, bookmark: Option<&crate::ceteris::folders::Bookmark>) -> String {
    match bookmark.and_then(|b| b.ssh_profile_id.as_ref().map(|server| (server, &b.path))) {
        Some((server, path)) => format!("{server}:{path}"),
        None => folder.to_owned(),
    }
}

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
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A section: its title, then its content [`TITLE_GAP`] below.
fn section(title: gpui::Div, body: impl IntoElement) -> gpui::Div {
    v_flex().w_full().gap(px(TITLE_GAP)).child(title).child(body)
}

fn launch_grid(columns: u16) -> gpui::Div {
    div().w_full().grid().grid_cols(columns).gap(px(GRID_GAP))
}

fn launch_button(
    id: SharedString,
    icon: AnyElement,
    label: SharedString,
    tier: Option<FrequentTier>,
    cx: &Context<NebulaWorkspace>,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    // Electron `.template-button` (material.css): a filled block, no outline.
    let (fill, hover, fg, star) =
        (theme.secondary, theme.list_hover, theme.foreground, theme.warning);
    h_flex()
        .id(id)
        .w_full()
        .min_w_0()
        .h(px(BUTTON_H))
        .px(px(16.0))
        .gap(px(10.0))
        .items_center()
        .relative()
        .rounded_full()
        .bg(fill)
        .text_size(px(13.0))
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(fill.blend(hover)))
        .child(icon)
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when(tier == Some(FrequentTier::Favorite), |b| {
            b.child(Icon::new(IconName::StarFill).xsmall().text_color(star))
        })
}

/// Frequent buttons rise softly once per cycle, staggered by position, like a
/// row of small animals peeking up in turn. Others stay still. `hops` is the
/// time since the page opened in rounds, `None` while nothing moves.
fn with_hop(
    button: gpui::Stateful<gpui::Div>,
    tier: Option<FrequentTier>,
    hop_index: usize,
    hops: Option<f32>,
) -> gpui::Stateful<gpui::Div> {
    match hops.filter(|_| tier.is_some()) {
        Some(t) => button.top(px(-hop_lift(t, hop_index))),
        None => button,
    }
}

fn render(
    workspace: &NebulaWorkspace,
    folder: &str,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    let store = folder_store::get(cx);
    let remote = folder.starts_with("ssh:");
    let label = folder_label(folder, store.folders.get(folder));
    let installed = store.installed.clone();
    let agents: Vec<crate::ceteris::templates::Template> = store
        .templates
        .visible()
        .filter(|t| !SHELL_SECTION.contains(&t.id.as_str()))
        .filter(|t| lists_agent(&t.id, remote, installed.as_ref()))
        .cloned()
        .collect();
    let admin_shell = store
        .templates
        .visible()
        .find(|t| t.id == crate::ceteris::templates::ADMIN_SHELL_ID)
        .filter(|t| !remote && installed.as_ref().is_some_and(|ids| ids.contains(&t.id)))
        .cloned();
    let shell_template = store.templates.get(crate::ceteris::templates::SHELL_ID).cloned();
    let usage = store.usage.clone();
    // This computer's shells do not run on the server; its login shell does.
    let shells = if remote { Vec::new() } else { crate::shell_detect::detect_shells() };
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
    let still = cx.reduce_motion() || crate::gpui_shell::config::tab_reveal_instant(cx);
    let hops = (!still && !hop_order.is_empty()).then(|| {
        let now = cx.background_executor().now();
        let opened = *window
            .use_keyed_state(format!("ceteris-hop-{folder}"), cx, |_, _| now)
            .read(cx);
        now.saturating_duration_since(opened).as_secs_f32() / HOP.as_secs_f32()
    });
    if let Some(wait) = hops.and_then(|t| next_hop_frame(t, hop_order.len())) {
        crate::gpui_shell::motion::frame_after(window, cx, "ceteris-hop-frame", wait);
    }
    let theme = cx.theme();
    // No fill of its own: the page shows the panel's colour, the same as the
    // tab row above it, so the panel stays one plain block.
    let (muted, hover) = (theme.muted_foreground, theme.list_hover);

    let path_bar = h_flex()
        .w_full()
        .h(px(PATH_BAR_H))
        .px_3()
        .gap_3()
        .items_center()
        .text_size(px(12.0))
        .text_color(muted)
        .child(language.text(Message::CeterisNewTabPageTitle))
        .child(div().min_w_0().truncate().child(label));

    let panel_w = workspace.ceteris_top_strip_span(window, cx).1;
    let columns = grid_columns(panel_w);
    let word = super::brick_word::word(column_width(panel_w), window, cx);
    let mut column = v_flex()
        .w_full()
        .max_w(px(PAGE_MAX_W))
        .gap(px(SECTION_GAP))
        .px(px(PAGE_PAD_X))
        .py(px(PAGE_PAD_Y))
        .children(word);

    let mut shell_grid = launch_grid(columns);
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
            hops,
        ));
    }
    if let Some(template) = shell_template.filter(|_| remote || shell_grid_is_empty_hint()) {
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
            hops,
        ));
    }
    column = column.child(section(
        section_title(language.text(Message::CeterisNewTabPageShells), cx),
        shell_grid,
    ));

    let refresh = h_flex()
        .id("ceteris-ntp-refresh")
        .size(px(20.0))
        .items_center()
        .justify_center()
        .rounded(crate::gpui_shell::ceteris::look::small_radius())
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(language.text(Message::CeterisNewTabPageRefresh))
                .build(window, cx)
        })
        .on_click(cx.listener(|_, _, _, cx| folder_store::rescan(cx)))
        .child(Icon::new(IconName::Redo).xsmall());
    let agents_title = section_title(language.text(Message::CeterisNewTabPageAgents), cx)
        .map(|title| match remote {
            true => title.child(language.pick("（需已安装在服务器上）", "(must be installed on the server)")),
            false => title.child(refresh),
        });
    if installed.is_none() && !remote {
        column = column.child(section(
            agents_title,
            div().text_color(muted).child(language.text(Message::CeterisNewTabPageChecking)),
        ));
    } else if agents.is_empty() {
        column = column.child(section(
            agents_title,
            div().text_color(muted).child(language.text(Message::CeterisNewTabPageNoneInstalled)),
        ));
    } else {
        let mut grid = launch_grid(columns);
        let saved_main = crate::gpui_shell::config::ceteris(cx)
            .map(|settings| settings.profile.main_agent.clone())
            .unwrap_or_default();
        let main_agent = resolve_main_agent(&saved_main, &agents).unwrap_or_default().to_owned();
        let mut agents = agents;
        // The main agent (ADR-042) leads as a card across the whole row,
        // outlined in the primary colour.
        if let Some(at) = agents.iter().position(|t| t.id == main_agent) {
            let main = agents.remove(at);
            agents.insert(0, main);
        }
        let installed_names: Vec<(String, String)> =
            agents.iter().map(|t| (t.id.clone(), t.name.clone())).collect();
        for template in agents {
            let is_main = template.id == main_agent;
            // Versions and the main agent describe this computer.
            let dot =
                (!remote).then(|| super::new_tab_extras::version_dot(&template.id, cx)).flatten();
            let change = (is_main && !remote)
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
                button.bg(cx.theme().sidebar_accent).child(
                    div()
                        .text_size(px(12.0))
                        .text_color(muted)
                        .child(language.text(Message::CeterisNewTabPageMainAgentNote)),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                launch_template(this, &folder_id, &id, window, cx);
            }));
            let button = with_hop(button, tier, hop, hops);
            // One grid cell (the main agent: the whole row). Extras sit over
            // the button and occlude it (new_tab_extras.rs).
            grid = grid.child(
                div()
                    .relative()
                    .min_w_0()
                    .when(is_main, |cell| cell.col_span_full())
                    .child(button)
                    .children(change)
                    .children(dot),
            );
        }
        column = column.child(section(agents_title, grid));
    }
    page(path_bar, column)
}

/// The path bar on top, the column centred in the rest of the panel
/// (Electron `justify-content: center`); the page scrolls when it is taller.
fn page(path_bar: gpui::Div, column: gpui::Div) -> AnyElement {
    v_flex()
        .id("ceteris-new-tab-page")
        .debug_selector(|| "ceteris-new-tab-page".into())
        .size_full()
        .overflow_y_scroll()
        .child(path_bar)
        .child(v_flex().flex_1().w_full().justify_center().items_center().child(column))
        .into_any_element()
}

/// The Shell template button only shows when shell detection found nothing,
/// so a plain default shell is always one click away.
fn shell_grid_is_empty_hint() -> bool {
    crate::shell_detect::detect_shells().is_empty()
}

#[cfg(test)]
mod tests {
    use super::{HOP_ROUNDS, folder_label, grid_columns, hop_lift, lists_agent, next_hop_frame};

    #[test]
    fn a_server_page_offers_agents_without_knowing_what_is_installed_there() {
        let installed = ["aider".to_owned()].into_iter().collect();
        assert!(lists_agent("claude-code", true, None));
        assert!(lists_agent("aider", true, Some(&installed)));
        assert!(!lists_agent("goose", true, Some(&installed)));
        assert!(!lists_agent("claude-code", false, Some(&installed)));
    }

    #[test]
    fn a_server_folder_is_named_by_server_and_path() {
        let mut folders = crate::ceteris::folders::Folders::default();
        let (id, _) = folders.ensure_remote("box", "/srv/app", 1).unwrap();
        assert_eq!(folder_label(&id, folders.get(&id)), "box:/srv/app");
        assert_eq!(folder_label("/home/me", None), "/home/me");
    }

    #[test]
    fn launch_buttons_hop_in_turn_and_then_ask_for_no_more_frames() {
        assert!(hop_lift(0.15, 0) > 2.4 && hop_lift(0.15, 1) == 0.0);
        assert!(hop_lift(0.33, 1) > 2.4);
        // Between two rounds the page sleeps until the next one starts.
        assert!(next_hop_frame(0.5, 1).unwrap() > super::HOP.mul_f32(0.49));
        assert_eq!(next_hop_frame(0.1, 2), Some(crate::gpui_shell::motion::DECOR_FRAME));
        assert_eq!(next_hop_frame(HOP_ROUNDS + 0.2, 2), None);
        assert_eq!(hop_lift(HOP_ROUNDS + 0.1, 0), 0.0);
        assert_eq!(next_hop_frame(0.0, 0), None);
    }

    #[test]
    fn grid_fits_160_px_cells_like_css_auto_fill() {
        // 720 px column less 2 x 48 px padding = 624 px: three 160 px cells
        // and their 8 px gaps fit (496), four do not (664).
        assert_eq!(grid_columns(1400.0), 3);
        assert_eq!(grid_columns(500.0), 2);
        assert_eq!(grid_columns(200.0), 1);
    }
}
