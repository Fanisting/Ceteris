//! Window numbers, window titles and the tray menu (`multi-window`,
//! `tray-lifecycle`, `window-chrome`).
//!
//! Key design:
//! - "Window N" is a label, not a rank: windows are equal (a Ceteris red line),
//!   so Window 1 has no powers the others lack. Numbers count up from 1 in
//!   opening order and are never reused while the app runs, as in Electron's
//!   `WindowManager.nextWindowNumber`. The quick terminal gets no number.
//! - The tray menu is built and localized here on the UI thread from a plain
//!   [`TrayInput`], so it can be tested without windows; `crate::tray` only
//!   renders the finished [`crate::tray::TrayMenu`].
//! - Gathering the input and running the menu commands needs the window
//!   registry, so it lives in `workspace/windowing/ceteris_windows.rs`.
//!
//! Do not decide window ownership, hiding or quitting here.

use std::collections::HashMap;

use gpui::{App, Global};

use crate::display::UiLanguage;
use crate::gpui_shell::terminal::view::SidebarActivity;
use crate::i18n::Message;
use crate::tray::{GpuiTrayCommand, TrayItem, TrayMenu, TrayWindowCommand};

/// Electron cuts the folder in a session row to its last 47 characters.
const FOLDER_CHARS: usize = 50;

/// Number of each regular window, by runtime window id.
#[derive(Default)]
pub(crate) struct WindowNumbers {
    last: u32,
    by_window: HashMap<u64, u32>,
}

impl Global for WindowNumbers {}

impl WindowNumbers {
    /// Gives `runtime_window_id` the next number. A window keeps the number it
    /// got first.
    pub(crate) fn assign(&mut self, runtime_window_id: u64) -> u32 {
        if let Some(number) = self.by_window.get(&runtime_window_id) {
            return *number;
        }
        self.last += 1;
        self.by_window.insert(runtime_window_id, self.last);
        self.last
    }

    pub(crate) fn get(&self, runtime_window_id: u64) -> Option<u32> {
        self.by_window.get(&runtime_window_id).copied()
    }
}

/// The app name with its channel, as Electron's `getAppLabel()`:
/// "Ceteris Next", "Ceteris Next Beta" or "Ceteris Next (dev)".
pub(crate) fn app_label() -> &'static str {
    crate::ceteris::channel::current().display_name()
}

/// Native window title (taskbar, Alt+Tab): "Ceteris · Window 2". The quick
/// terminal, which has no number, is titled with the app label only.
pub(crate) fn window_title(number: Option<u32>, language: UiLanguage) -> String {
    match number {
        Some(number) => language.format(
            Message::CeterisWindowsTitle,
            &[("app", app_label()), ("number", &number.to_string())],
        ),
        None => app_label().to_owned(),
    }
}

/// The word shown after the app name in the title bar for this build's
/// channel, or nothing on stable.
pub(crate) fn channel_label(language: UiLanguage) -> Option<&'static str> {
    channel_label_of(crate::ceteris::channel::current(), language)
}

fn channel_label_of(
    channel: crate::ceteris::channel::Channel,
    language: UiLanguage,
) -> Option<&'static str> {
    use crate::ceteris::channel::Channel;
    match channel {
        Channel::Stable => None,
        Channel::Beta => Some(language.text(Message::CeterisWindowsChannelBeta)),
        Channel::Dev => Some(language.text(Message::CeterisWindowsChannelDev)),
    }
}

/// One terminal tab, as the tray lists it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TraySession {
    /// First pane of the tab; a click focuses it.
    pub pane: u64,
    pub title: String,
    pub folder: Option<String>,
    pub window: u32,
    pub activity: SidebarActivity,
}

/// Everything the tray menu shows, gathered across all regular windows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TrayInput {
    /// Regular windows, hidden (closed) ones included.
    pub windows: usize,
    /// Regular windows on screen; "Close all windows" closes these.
    pub open_windows: usize,
    pub sessions: Vec<TraySession>,
}

fn needs_you(activity: SidebarActivity) -> bool {
    crate::gpui_shell::ceteris::status_filter::status_of(activity, false)
        == Some(crate::gpui_shell::ceteris::status_filter::StatusFilter::NeedsYou)
}

fn running(activity: SidebarActivity) -> bool {
    crate::gpui_shell::ceteris::status_filter::status_of(activity, false)
        == Some(crate::gpui_shell::ceteris::status_filter::StatusFilter::Running)
}

/// Blocked on the user right now; only this lights the tray icon's dot
/// (an unseen finish is "needs you" but not urgent).
fn blocked(activity: SidebarActivity) -> bool {
    matches!(activity, SidebarActivity::Attention | SidebarActivity::WaitingInput)
}

/// Electron's session row: `● title   …tail of the folder`, with the window
/// when there is more than one. ● running, ◐ alive, ○ ended.
fn session_label(session: &TraySession, windows: usize, language: UiLanguage) -> String {
    let symbol = match session.activity {
        SidebarActivity::Failed => '○',
        activity if running(activity) => '●',
        _ => '◐',
    };
    let mut label = format!("{symbol} {}", session.title);
    if needs_you(session.activity) {
        label.push_str(" · ");
        label.push_str(language.text(Message::CeterisWindowsTrayNeedsYou));
    }
    if let Some(folder) = &session.folder {
        let count = folder.chars().count();
        let shown: String = if count > FOLDER_CHARS {
            let tail: String = folder.chars().skip(count - (FOLDER_CHARS - 3)).collect();
            format!("…{tail}")
        } else {
            folder.clone()
        };
        label.push_str("   ");
        label.push_str(&shown);
    }
    if windows > 1 {
        label.push_str("   ");
        label.push_str(
            &language.format(
                Message::CeterisWindowsTrayWindow,
                &[("number", &session.window.to_string())],
            ),
        );
    }
    label
}

/// The tray menu, as Electron's `TrayManager.rebuildContextMenu` (spec 6.5.3):
/// New window, Show all and Close all windows, the running sessions, Settings
/// and Quit. A left click goes to a tab that is blocked on the user, else to
/// the most recent window.
pub(crate) fn tray_menu(input: &TrayInput, language: UiLanguage) -> TrayMenu {
    let app = app_label();
    let command = |label: String, command| TrayItem::Command { label, command };
    let window = |label: Message, action| {
        command(language.text(label).to_owned(), GpuiTrayCommand::Window(action))
    };
    let mut items =
        vec![window(Message::CeterisWindowsTrayNewWindow, TrayWindowCommand::NewWindow)];
    if input.windows > 0 {
        items.push(window(Message::CeterisWindowsTrayShowAll, TrayWindowCommand::ShowAllWindows));
    }
    if input.open_windows > 0 {
        items.push(command(
            language.format(
                Message::CeterisWindowsTrayCloseAll,
                &[("count", &input.open_windows.to_string())],
            ),
            GpuiTrayCommand::Window(TrayWindowCommand::CloseAllWindows),
        ));
    }
    items.push(TrayItem::Separator);
    let count = input.sessions.len();
    if count > 0 {
        items.push(TrayItem::Submenu {
            label: language
                .format(Message::CeterisWindowsTraySessions, &[("count", &count.to_string())]),
            items: input
                .sessions
                .iter()
                .map(|session| {
                    command(
                        session_label(session, input.windows, language),
                        GpuiTrayCommand::Focus(Some(session.pane)),
                    )
                })
                .collect(),
        });
        items.push(TrayItem::Separator);
    }
    items.push(window(Message::CeterisWindowsTraySettings, TrayWindowCommand::OpenSettings));
    items.push(TrayItem::Separator);
    let live = input.sessions.iter().filter(|s| s.activity != SidebarActivity::Failed).count();
    let quit = if live > 0 {
        language.format(
            Message::CeterisWindowsTrayQuitRunning,
            &[("app", app), ("count", &live.to_string())],
        )
    } else {
        language.format(Message::CeterisWindowsTrayQuit, &[("app", app)])
    };
    items.push(command(quit, GpuiTrayCommand::Quit));

    let running_count = input.sessions.iter().filter(|s| running(s.activity)).count();
    let needs_count = input.sessions.iter().filter(|s| needs_you(s.activity)).count();
    let tooltip = if count == 0 {
        language.format(Message::CeterisWindowsTrayTooltipEmpty, &[("app", app)])
    } else {
        language.format(
            Message::CeterisWindowsTrayTooltip,
            &[
                ("app", app),
                ("count", &count.to_string()),
                ("running", &running_count.to_string()),
                ("needs", &needs_count.to_string()),
            ],
        )
    };
    let blocked_pane = input.sessions.iter().find(|s| blocked(s.activity)).map(|s| s.pane);
    TrayMenu {
        items,
        tooltip,
        attention: blocked_pane.is_some(),
        click: GpuiTrayCommand::Focus(blocked_pane),
    }
}

/// Retitles the windows when the UI language changes.
pub(crate) fn init(cx: &mut App) {
    let mut language = crate::gpui_shell::config::ui_language(cx);
    cx.observe_global::<crate::gpui_shell::config::Settings>(move |cx| {
        let current = crate::gpui_shell::config::ui_language(cx);
        if current != language {
            language = current;
            crate::gpui_shell::workspace::windowing::ceteris_windows::retitle_all(cx);
        }
    })
    .detach();
}

/// The number of a regular window, if it has one.
pub(crate) fn window_number(runtime_window_id: u64, cx: &App) -> Option<u32> {
    cx.try_global::<WindowNumbers>()?.get(runtime_window_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(pane: u64, title: &str, window: u32, activity: SidebarActivity) -> TraySession {
        TraySession {
            pane,
            title: title.into(),
            folder: Some(r"C:\work\app".into()),
            window,
            activity,
        }
    }

    fn labels(items: &[TrayItem]) -> Vec<String> {
        items
            .iter()
            .map(|item| match item {
                TrayItem::Command { label, .. } | TrayItem::Submenu { label, .. } => label.clone(),
                TrayItem::Separator => "-".into(),
            })
            .collect()
    }

    #[test]
    fn numbers_count_up_and_are_never_reused() {
        let mut numbers = WindowNumbers::default();
        assert_eq!(numbers.assign(10), 1);
        assert_eq!(numbers.assign(11), 2);
        // Asking again keeps the first number.
        assert_eq!(numbers.assign(10), 1);
        // A window that opens after others closed still gets a new number.
        assert_eq!(numbers.assign(14), 3);
        assert_eq!(numbers.get(11), Some(2));
        assert_eq!(numbers.get(99), None);
    }

    #[test]
    fn titles_name_the_window_in_both_languages() {
        let app = app_label();
        assert_eq!(window_title(Some(2), UiLanguage::EnUs), format!("{app} · Window 2"));
        assert_eq!(window_title(Some(3), UiLanguage::ZhCn), format!("{app} · 窗口 3"));
        assert_eq!(window_title(None, UiLanguage::EnUs), app);
    }

    #[test]
    fn only_beta_and_dev_builds_label_their_channel() {
        use crate::ceteris::channel::Channel;
        assert_eq!(channel_label_of(Channel::Stable, UiLanguage::EnUs), None);
        assert_eq!(channel_label_of(Channel::Beta, UiLanguage::EnUs), Some("Beta"));
        assert_eq!(channel_label_of(Channel::Dev, UiLanguage::ZhCn), Some("开发版"));
    }

    #[test]
    fn empty_tray_has_new_window_settings_and_quit_only() {
        let menu = tray_menu(&TrayInput::default(), UiLanguage::EnUs);
        let app = app_label();
        assert_eq!(
            labels(&menu.items),
            vec![
                "New window".to_owned(),
                "-".into(),
                "Settings…".into(),
                "-".into(),
                format!("Quit {app}")
            ]
        );
        assert_eq!(menu.tooltip, format!("{app}: no sessions"));
        assert!(!menu.attention);
        assert_eq!(menu.click, GpuiTrayCommand::Focus(None));
    }

    #[test]
    fn tray_lists_sessions_and_counts_open_windows() {
        let input = TrayInput {
            windows: 2,
            open_windows: 1,
            sessions: vec![
                session(7, "claude", 1, SidebarActivity::Running),
                session(9, "pwsh", 2, SidebarActivity::Idle),
                session(11, "codex", 2, SidebarActivity::Attention),
                session(13, "old", 1, SidebarActivity::Failed),
            ],
        };
        let menu = tray_menu(&input, UiLanguage::EnUs);
        let app = app_label();
        assert_eq!(
            labels(&menu.items),
            vec![
                "New window".to_owned(),
                "Show all windows".into(),
                "Close all windows (1)".into(),
                "-".into(),
                "Running sessions (4)".into(),
                "-".into(),
                "Settings…".into(),
                "-".into(),
                format!("Quit {app} (3 sessions running)"),
            ]
        );
        let TrayItem::Submenu { items, .. } = &menu.items[4] else { panic!("sessions submenu") };
        assert_eq!(
            labels(items),
            vec![
                r"● claude   C:\work\app   Window 1",
                r"◐ pwsh   C:\work\app   Window 2",
                r"◐ codex · needs you   C:\work\app   Window 2",
                r"○ old   C:\work\app   Window 1",
            ]
        );
        let TrayItem::Command { command, .. } = &items[1] else { panic!("session row") };
        assert_eq!(*command, GpuiTrayCommand::Focus(Some(9)));
        assert_eq!(menu.tooltip, format!("{app}: 4 sessions (1 running, 1 need you)"));
        // The blocked agent lights the icon and takes the left click.
        assert!(menu.attention);
        assert_eq!(menu.click, GpuiTrayCommand::Focus(Some(11)));
    }

    #[test]
    fn one_window_rows_skip_the_window_and_long_folders_keep_their_tail() {
        let mut row = session(7, "claude", 1, SidebarActivity::Done);
        row.folder = Some(format!(r"C:\{}\project", "a".repeat(60)));
        let input = TrayInput { windows: 1, open_windows: 1, sessions: vec![row] };
        let menu = tray_menu(&input, UiLanguage::ZhCn);
        let TrayItem::Submenu { label, items } = &menu.items[4] else { panic!("sessions submenu") };
        assert_eq!(label, "正在运行的会话 (1)");
        let row = labels(items).remove(0);
        assert!(row.starts_with("◐ claude · 等你处理   …"), "{row}");
        assert!(row.ends_with(r"aaa\project"), "{row}");
        assert_eq!(row.split("   ").nth(1).unwrap().chars().count(), FOLDER_CHARS - 2);
        // An unseen finish needs the user but does not light the icon.
        assert!(!menu.attention);
    }
}
