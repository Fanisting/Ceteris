//! Skills card (Ceteris feature `skills-panel`, ADR-053): the skills of the
//! selected tab's Claude Code or Codex, grouped Project, Personal, Plugin and
//! Built in. A row shows the name and the first description line (hover for
//! the whole description); a click opens its `SKILL.md` in the viewer; group
//! headers fold. Read only. SSH tabs are not listed.
//!
//! Entry points: the right drawer panel [`PANEL`], and [`render`] for the
//! sidebar bottom panel switch (w2-sidebar), which can call it with the
//! workspace directly.
//!
//! The folders are read on the background executor (`crate::ceteris::
//! agent_skills::list`) when the tab's agent or folder changes, or after
//! [`REFRESH_AFTER`]; render never touches the disk.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Global, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};

use crate::ceteris::PanelId;
use crate::ceteris::agent_model::ModelAgent;
use crate::ceteris::agent_skills::{self, Dirs, Group, GroupKind};
use crate::gpui_shell::ceteris::panels::PanelSpec;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

pub(crate) const ID: PanelId = PanelId("skills");

pub(crate) const PANEL: PanelSpec =
    PanelSpec { id: ID, render, icon: IconName::BookOpen, title: Message::CeterisSkillsTitle };

/// Skill folders change rarely; a re-read this often picks up new ones.
pub(crate) const REFRESH_AFTER: Duration = Duration::from_secs(15);

type Key = (ModelAgent, PathBuf);

#[derive(Default)]
struct Cache {
    key: Option<Key>,
    groups: Vec<Group>,
    read_at: Option<Instant>,
    loading: Option<Key>,
    /// Folded group headers, by kind and label.
    folded: HashSet<String>,
}
impl Global for Cache {}

fn fold_key(group: &Group) -> String {
    format!("{:?}:{}", group.kind, group.label)
}

fn refresh(key: Key, cx: &mut Context<NebulaWorkspace>) {
    let cache = cx.global::<Cache>();
    let fresh = cache.key.as_ref() == Some(&key)
        && cache.read_at.is_some_and(|at| at.elapsed() < REFRESH_AFTER);
    if fresh || cache.loading.as_ref() == Some(&key) {
        return;
    }
    cx.global_mut::<Cache>().loading = Some(key.clone());
    let (agent, cwd) = key.clone();
    let read = cx
        .background_executor()
        .spawn(async move { agent_skills::list(agent, &cwd, &Dirs::from_env()) });
    cx.spawn(async move |_, cx| {
        let groups = read.await;
        cx.update(|cx| {
            let cache = cx.global_mut::<Cache>();
            // A newer request (another tab) wins; this answer is dropped.
            if cache.loading.as_ref() != Some(&key) {
                return;
            }
            cache.loading = None;
            cache.key = Some(key);
            cache.groups = groups;
            cache.read_at = Some(Instant::now());
            cx.refresh_windows();
        });
    })
    .detach();
}

fn group_title(kind: GroupKind, label: &str, language: crate::i18n::UiLanguage) -> String {
    let name = language.text(match kind {
        GroupKind::Project => Message::CeterisSkillsProject,
        GroupKind::Personal => Message::CeterisSkillsPersonal,
        GroupKind::Plugin => Message::CeterisSkillsPlugin,
        GroupKind::System => Message::CeterisSkillsBuiltIn,
    });
    if label.is_empty() || kind == GroupKind::System {
        name.to_owned()
    } else {
        format!("{name} · {label}")
    }
}

/// The skills card for the active tab.
pub(crate) fn render(
    workspace: &mut NebulaWorkspace,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> AnyElement {
    let language = crate::gpui_shell::config::ui_language(cx);
    if !cx.has_global::<Cache>() {
        cx.set_global(Cache::default());
    }
    let key = workspace.active_terminal_view().and_then(|view| {
        let view = view.read(cx);
        Some((view.ceteris_model_agent()?, view.local_cwd()?))
    });
    let muted = cx.theme().muted_foreground;
    let Some(key) = key else {
        return div()
            .p_3()
            .text_xs()
            .text_color(muted)
            .child(language.text(Message::CeterisSkillsNoAgent))
            .into_any_element();
    };
    refresh(key.clone(), cx);
    let cache = cx.global::<Cache>();
    if cache.key.as_ref() != Some(&key) {
        return div()
            .p_3()
            .text_xs()
            .text_color(muted)
            .child(language.text(Message::CeterisSkillsLoading))
            .into_any_element();
    }
    let hover = cx.theme().list_hover;
    let folded = cache.folded.clone();
    let groups = cache.groups.clone();
    let mut list = v_flex().id("ceteris-skills-list").overflow_y_scroll().gap_1();
    if groups.iter().all(|group| group.skills.is_empty()) {
        list = list.child(
            div()
                .p_2()
                .text_xs()
                .text_color(muted)
                .child(language.text(Message::CeterisSkillsNone)),
        );
    }
    for (index, group) in groups.into_iter().enumerate() {
        let fold = fold_key(&group);
        let is_folded = folded.contains(&fold);
        let header = h_flex()
            .id(("ceteris-skills-group", index))
            .debug_selector(move || format!("ceteris-skills-group-{index}"))
            .gap_1()
            .px_1()
            .py_1()
            .rounded(crate::gpui_shell::ceteris::look::item_radius())
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .text_xs()
            .text_color(muted)
            .on_click(cx.listener(move |_, _, _, cx| {
                let cache = cx.global_mut::<Cache>();
                if !cache.folded.remove(&fold) {
                    cache.folded.insert(fold.clone());
                }
                cx.notify();
            }))
            .child(
                super::switch_motion::fold_arrow("skills-arrow", !is_folded, |icon| icon.xsmall()),
            )
            .child(div().truncate().child(group_title(group.kind, &group.label, language)))
            .child(div().child(format!("({})", group.skills.len())));
        let motion = super::switch_motion::Fold::new(
            format!("ceteris-skills-{index}"),
            !is_folded,
            window,
            cx,
        );
        if !motion.visible() {
            list = list.child(header);
            continue;
        }
        let mut rows = v_flex().w_full().pt_1().gap_1();
        for (row, skill) in group.skills.into_iter().enumerate() {
            let first_line = skill.description.lines().next().unwrap_or("").to_owned();
            let tip: SharedString = skill.description.clone().into();
            let path = skill.path.clone();
            rows = rows.child(
                v_flex()
                    .id(SharedString::from(format!("ceteris-skill-{index}-{row}")))
                    .debug_selector(move || format!("ceteris-skill-{index}-{row}"))
                    // 20: the group header's 4 px padding, 12 px chevron and
                    // 4 px gap, so names start under the group title.
                    .pl(px(20.0))
                    .pr_1()
                    .py_1()
                    .rounded(crate::gpui_shell::ceteris::look::item_radius())
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .when(!tip.is_empty(), |row| {
                        row.tooltip(move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                        })
                    })
                    .on_click(cx.listener(move |workspace, _, window, cx| {
                        workspace.ceteris_open_file(path.clone(), window, cx);
                    }))
                    .child(div().text_sm().truncate().child(skill.name))
                    .child(div().text_xs().text_color(muted).truncate().child(first_line)),
            );
        }
        list = list.child(v_flex().w_full().child(header).child(motion.wrap(rows)));
    }
    v_flex().size_full().gap_2().p_2().child(list).into_any_element()
}
