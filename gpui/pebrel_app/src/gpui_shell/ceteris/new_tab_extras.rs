//! The extras on the new tab page's agent buttons (Electron `MainPane.tsx`
//! `TemplateLaunchButton`): the main agent's Change button (ADR-042) and the
//! version dot of each agent (agent-updates).
//!
//! Key design:
//! - Both sit over the launch button, which stays the whole card, and
//!   occlude it, so clicking them never launches the agent.
//! - Change lists the installed agents with the main one checked; picking
//!   one saves `ceteris_main_agent`. Only shown with two or more installed.
//! - The dot shows the last version check (`agent_updates`): green up to
//!   date, yellow newer version, grey latest unknown. Yellow and grey with a
//!   known update command run it on click; an agent with tabs open asks for
//!   a full reload first, as the update notice does.
//!
//! Do not start the version check from rendering beyond the one first check
//! (`agent_updates::ensure_checked`), and never install an agent here.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use crate::gpui_shell::ceteris::silk_menu::DropdownMenu as _;
use gpui_component::menu::PopupMenuItem;
use gpui_component::{ActiveTheme as _, Sizable as _};
use pebrel_settings::ceteris::profile::ProfileSettings;

use crate::ceteris::agent_versions::{AgentVersion, Status};
use crate::display::UiLanguage;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

/// Right inset of the dot inside its button (Electron `.agent-dot` right).
const DOT_RIGHT: f32 = 10.0;
const DOT_BOX: f32 = 20.0;

/// The dot's tooltip lines (Electron `AgentVersionDot`).
pub(crate) fn dot_lines(version: &AgentVersion, language: UiLanguage) -> Vec<String> {
    let installed = version.installed.as_deref().unwrap_or("");
    let latest = version.latest.as_deref().unwrap_or("");
    let mut lines = match version.status {
        Status::Current => {
            vec![language.format(Message::CeterisAgentDotsCurrent, &[("version", installed)])]
        },
        Status::Outdated => vec![
            language
                .format(Message::CeterisAgentDotsOutdated, &[("from", installed), ("to", latest)]),
        ],
        Status::Installed => vec![
            language.format(Message::CeterisAgentDotsInstalled, &[("version", installed)]),
            language.text(Message::CeterisAgentDotsLatestUnknown).to_owned(),
        ],
        Status::Missing => vec![language.text(Message::CeterisAgentDotsMissing).to_owned()],
    };
    if let Some(path) = &version.path {
        let path = path.display().to_string();
        lines.push(match version.plan.as_ref().map(|plan| plan.method) {
            Some(method) if method != "self" => language
                .format(Message::CeterisAgentDotsMethod, &[("method", method), ("path", &path)]),
            _ => path,
        });
    }
    for other in &version.other_copies {
        let other = other.display().to_string();
        lines.push(language.format(Message::CeterisAgentDotsOtherCopy, &[("path", &other)]));
    }
    if matches!(version.status, Status::Outdated | Status::Installed) {
        match &version.plan {
            Some(plan) => {
                lines.push(
                    language.format(Message::CeterisAgentDotsClick, &[("command", &plan.line())]),
                );
                // System package managers often lag npm and PyPI by days.
                if version.status == Status::Outdated
                    && ["brew", "winget", "scoop"].contains(&plan.method)
                {
                    lines.push(language.format(
                        Message::CeterisAgentDotsLagging,
                        &[("method", plan.method), ("version", latest)],
                    ));
                }
            },
            None => lines.push(language.text(Message::CeterisAgentDotsUnknownMethod).to_owned()),
        }
    }
    lines
}

/// Whether a click on the dot runs the update command.
pub(crate) fn dot_runs_update(version: &AgentVersion) -> bool {
    matches!(version.status, Status::Outdated | Status::Installed) && version.plan.is_some()
}

/// The version dot for template `id`, or `None` before the first check or
/// for templates the check does not know.
pub(crate) fn version_dot(id: &str, cx: &mut Context<NebulaWorkspace>) -> Option<AnyElement> {
    super::agent_updates::ensure_checked(cx);
    let version = super::agent_updates::version_of(id, cx)?;
    let language = crate::gpui_shell::config::ui_language(cx);
    let theme = cx.theme();
    let (fill, ring) = match version.status {
        Status::Current => (Some(theme.success), None),
        Status::Outdated => (Some(theme.warning), None),
        Status::Installed => (Some(theme.muted_foreground), None),
        Status::Missing => (None, Some(theme.muted_foreground)),
    };
    let hover = theme.list_hover;
    let tip: SharedString = dot_lines(&version, language).join("\n").into();
    let mut dot = div().size(px(8.0)).rounded_full();
    if let Some(fill) = fill {
        dot = dot.bg(fill);
    }
    if let Some(ring) = ring {
        dot = dot.border_1().border_color(ring);
    }
    let runs = dot_runs_update(&version);
    let agent = version.id;
    let element = div()
        .id(SharedString::from(format!("ceteris-ntp-dot-{id}")))
        .debug_selector(move || format!("ceteris-ntp-dot-{agent}"))
        .absolute()
        .top(px(14.0)) // centred on the 48 px launch button
        .right(px(DOT_RIGHT))
        .size(px(DOT_BOX))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .occlude()
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
        })
        .child(dot);
    let element = if runs {
        element.cursor_pointer().hover(move |s| s.bg(hover)).on_click(cx.listener(
            move |_, _, _, cx| {
                cx.stop_propagation();
                let busy = crate::ceteris::agent_versions::find_spec(agent)
                    .is_some_and(|spec| !super::agent_updates::agent_panes(spec, cx).is_empty());
                log::info!("ceteris new tab page: update {agent} from its dot busy={busy}");
                if busy {
                    super::agent_reload::ask(agent, cx);
                } else {
                    super::agent_updates::run_update(agent, cx);
                }
            },
        ))
    } else {
        element
    };
    Some(element.into_any_element())
}

/// The main agent's Change button: a menu of the installed agents.
pub(crate) fn main_change(
    installed: Vec<(String, String)>,
    main: &str,
    with_dot: bool,
    cx: &mut Context<NebulaWorkspace>,
) -> Option<AnyElement> {
    if installed.len() < 2 {
        return None;
    }
    let language = crate::gpui_shell::config::ui_language(cx);
    let main = main.to_owned();
    let button = Button::new("ceteris-ntp-main-change")
        .xsmall()
        .ghost()
        .label(language.text(Message::CeterisAgentDotsChange))
        .tooltip(language.text(Message::CeterisAgentDotsChangeTip))
        .dropdown_menu(move |mut menu, _, _| {
            for (id, name) in &installed {
                let id = id.clone();
                menu = menu.item(PopupMenuItem::new(name.clone()).checked(id == main).on_click(
                    move |_, window, cx| {
                        let saved = super::profile::persist(
                            &[(ProfileSettings::MAIN_AGENT_KEY, id.clone())],
                            cx,
                        )
                        .map_err(|error| error.to_string())
                        .and_then(|()| super::folder_store::main_agent_first(cx, &id));
                        if let Err(error) = saved {
                            log::error!("ceteris new tab page: main agent {id} not saved: {error}");
                            crate::gpui_shell::toast::toast(
                                window,
                                cx,
                                crate::gpui_shell::toast::ToastKind::Warning,
                                format!(
                                    "Cannot save the main agent: {error}; check that the data \
                                     folder is writable"
                                ),
                            );
                        }
                    },
                ));
            }
            menu
        });
    let right = if with_dot { DOT_RIGHT + DOT_BOX + 4.0 } else { DOT_RIGHT };
    Some(
        div()
            .id("ceteris-ntp-main-change-slot")
            .absolute()
            // As high as the launch button, so the row centres the text
            // whatever height the small button has.
            .top_0()
            .bottom_0()
            .right(px(right))
            .flex()
            .items_center()
            .child(div().occlude().child(button))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ceteris::agent_versions::UpgradePlan;

    fn version(status: Status, method: Option<&'static str>) -> AgentVersion {
        AgentVersion {
            id: "codex",
            status,
            installed: Some("1.0.0".into()),
            latest: Some("1.1.0".into()),
            path: Some("C:/bin/codex.cmd".into()),
            other_copies: vec!["D:/old/codex.cmd".into()],
            plan: method.map(|method| UpgradePlan {
                method,
                words: vec!["npm".into(), "i".into(), "-g".into(), "@openai/codex".into()],
            }),
        }
    }

    #[test]
    fn outdated_dot_says_what_runs_and_where_it_is() {
        let lines = dot_lines(&version(Status::Outdated, Some("npm")), UiLanguage::EnUs);
        assert!(lines[0].contains("1.0.0") && lines[0].contains("1.1.0"), "{lines:?}");
        assert!(lines[1].contains("npm") && lines[1].contains("C:/bin/codex.cmd"), "{lines:?}");
        assert!(lines[2].contains("D:/old/codex.cmd"), "{lines:?}");
        assert!(lines[3].contains("npm i -g @openai/codex"), "{lines:?}");
        assert_eq!(lines.len(), 4);
        let winget = dot_lines(&version(Status::Outdated, Some("winget")), UiLanguage::EnUs);
        assert_eq!(winget.len(), 5, "a system package manager may lag: {winget:?}");
    }

    #[test]
    fn only_outdated_or_unknown_versions_with_a_command_are_clickable() {
        assert!(dot_runs_update(&version(Status::Outdated, Some("npm"))));
        assert!(dot_runs_update(&version(Status::Installed, Some("npm"))));
        assert!(!dot_runs_update(&version(Status::Current, Some("npm"))));
        assert!(!dot_runs_update(&version(Status::Outdated, None)));
        let unknown = dot_lines(&version(Status::Installed, None), UiLanguage::EnUs);
        assert!(unknown.last().unwrap().contains("installed"), "{unknown:?}");
    }
}
