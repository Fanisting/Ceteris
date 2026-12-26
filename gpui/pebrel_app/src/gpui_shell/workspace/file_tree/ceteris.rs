//! Ceteris additions to Pebrel's file tree: a new empty file (the + button
//! and the context menu), pinned folders under the header, Open in File
//! Explorer for folders, and delete straight to the Recycle Bin.
//!
//! Key design:
//! - New file: an input row under the header, not a dialog (Electron
//!   `FileTreePanel`). Enter creates, Esc or an empty name cancels. A taken
//!   name is refused and never truncated (`ceteris::file_tree_ops`). New
//!   .txt, .json and .md files open beside the terminal at once.
//! - Pins: one list for all windows (`ceteris::file_tree_pins`), loaded once
//!   into a global. A pin click shows that folder through Pebrel's custom
//!   root; a second click, or switching tab, returns to the session folder.
//! - Delete moves to the Recycle Bin without asking: nothing is erased for
//!   good, so there is nothing to confirm (Ceteris 14.6).
//!
//! Do not add keyboard shortcuts here beyond Enter and Esc in the name field.

use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Focusable as _, Global,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use gpui_component::menu::PopupMenuItem;

use super::super::NebulaWorkspace;
use super::DRAWER_TEXT_INSET;
use crate::ceteris::file_tree_ops::{self, CreateFileError};
use crate::ceteris::file_tree_pins::{self, Pins};
use crate::display::side_panel::PanelNotice;
use crate::gpui_shell::prelude::*;
use crate::i18n::{Message, UiLanguage};

/// Per window state of the Ceteris file tree additions.
#[derive(Default)]
pub(in crate::gpui_shell::workspace) struct TreeState {
    new_file: Option<NewFile>,
    /// Last single click on a row, for the slow double click rename.
    last_click: Option<(PathBuf, std::time::Instant)>,
    /// Folding rows and the sliding highlight.
    pub(super) motion: super::motion::TreeMotion,
}

/// A second click on the selected row within this window renames it (like
/// File Explorer): faster is a double click, slower is a new click.
const SLOW_CLICK: std::ops::RangeInclusive<std::time::Duration> =
    std::time::Duration::from_millis(500)..=std::time::Duration::from_millis(1500);

/// Whether a click is the slow second click that starts a rename.
pub(super) fn is_slow_second_click(
    previous: Option<&(PathBuf, std::time::Instant)>,
    path: &Path,
    was_selected: bool,
    click_count: usize,
    now: std::time::Instant,
) -> bool {
    was_selected
        && click_count == 1
        && previous.is_some_and(|(last, at)| {
            last == path && SLOW_CLICK.contains(&now.saturating_duration_since(*at))
        })
}

struct NewFile {
    folder: PathBuf,
    /// Set when the row renames this entry instead of creating a file.
    rename_from: Option<PathBuf>,
    input: Entity<InputState>,
    /// Why the last Enter did not create the file, already localized.
    error: Option<String>,
    _subscription: Subscription,
}

/// The pins of every window, loaded on first use.
struct PinsStore {
    pins: Pins,
    /// Why the stored list could not be read; shown once in the tree.
    load_error: Option<String>,
}

impl Global for PinsStore {}

fn pins_path() -> PathBuf {
    crate::platform::dirs::data_entry(file_tree_pins::FILE_NAME)
}

fn pins(cx: &mut App) -> &mut PinsStore {
    if cx.try_global::<PinsStore>().is_none() {
        let store = match Pins::load(&pins_path()) {
            Ok(pins) => PinsStore { pins, load_error: None },
            Err(error) => {
                log::warn!("ceteris file tree: {error}");
                PinsStore { pins: Pins::default(), load_error: Some(error) }
            },
        };
        cx.set_global(store);
    }
    cx.global_mut::<PinsStore>()
}

fn save_pins(cx: &mut App) {
    let store = pins(cx);
    if let Err(error) = store.pins.save(&pins_path()) {
        log::error!("ceteris file tree: {error}");
        store.load_error = Some(error);
    }
    cx.refresh_windows();
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

impl NebulaWorkspace {
    /// The + button in the tree header: a new file in the tree root.
    pub(super) fn ceteris_new_file_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        let root = self.side_panel.root().map(Path::to_path_buf);
        let local = self.side_panel.file_wsl_root().is_none();
        Button::new("ceteris-file-tree-new-file")
            .icon(Icon::new(IconName::Plus).size(cx.theme().font_size))
            .ghost()
            .size(px(crate::display::ui::tokens::control::MIN_HIT_TARGET))
            .disabled(root.is_none() || !local)
            .tooltip(language.text(Message::CeterisFilesNewFile))
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(root) = root.clone() {
                    this.ceteris_start_new_file(root, window, cx);
                }
            }))
            .into_any_element()
    }

    /// Show the name row for a new file in `folder`.
    pub(super) fn ceteris_start_new_file(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language = crate::gpui_shell::config::ui_language(cx);
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(language.text(Message::CeterisFilesNewFileName))
        });
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.ceteris_commit_new_file(window, cx),
                InputEvent::Blur => {
                    let empty =
                        this.ceteris_tree.new_file.as_ref().is_some_and(|new_file| {
                            new_file.input.read(cx).value().trim().is_empty()
                        });
                    if empty {
                        this.ceteris_tree.new_file = None;
                        cx.notify();
                    }
                },
                _ => {},
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.ceteris_tree.new_file = Some(NewFile {
            folder,
            rename_from: None,
            input,
            error: None,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Track single clicks on rows; returns true (and starts the rename) for a
    /// slow second click on the selected row.
    pub(super) fn ceteris_slow_click(
        &mut self,
        path: &Path,
        was_selected: bool,
        click_count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let now = std::time::Instant::now();
        let slow = is_slow_second_click(
            self.ceteris_tree.last_click.as_ref(),
            path,
            was_selected,
            click_count,
            now,
        );
        self.ceteris_tree.last_click =
            (click_count == 1 && !slow).then(|| (path.to_path_buf(), now));
        if slow {
            self.ceteris_start_rename(path.to_path_buf(), window, cx);
        }
        slow
    }

    /// Show the name row to rename `path`, the stem selected.
    pub(super) fn ceteris_start_rename(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = path.parent().map(Path::to_path_buf) else { return };
        self.ceteris_start_new_file(folder, window, cx);
        let name = folder_name(&path);
        let stem = name.rfind('.').filter(|at| *at > 0).unwrap_or(name.len());
        if let Some(row) = self.ceteris_tree.new_file.as_mut() {
            row.input.update(cx, |input, cx| {
                input.set_value(name.clone(), window, cx);
                input.set_selected_range(0..stem, cx);
            });
            row.rename_from = Some(path);
        }
    }

    fn ceteris_commit_new_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let language = crate::gpui_shell::config::ui_language(cx);
        let Some(new_file) = self.ceteris_tree.new_file.as_mut() else { return };
        let name = new_file.input.read(cx).value().to_string();
        if name.trim().is_empty() {
            self.ceteris_tree.new_file = None;
            cx.notify();
            return;
        }
        let result = match &new_file.rename_from {
            Some(from) => file_tree_ops::rename_entry(from, &name),
            None => file_tree_ops::create_empty_file(&new_file.folder, &name),
        };
        let renamed = new_file.rename_from.clone();
        match result {
            Ok(path) if renamed.is_some() => {
                let from = renamed.expect("checked by the guard");
                log::info!(
                    "ceteris file tree renamed from={} to={}",
                    from.display(),
                    path.display()
                );
                self.ceteris_tree.new_file = None;
                crate::gpui_shell::ceteris::viewer::follow_rename(&from, &path, window, cx);
                if pins(cx).pins.rename(&from, &path) {
                    save_pins(cx);
                }
                self.side_panel.request_refresh();
                self.sync_side_panel_to_active(false, cx);
                self.side_panel.selected = Some(path);
            },
            Ok(path) => {
                log::info!("ceteris file tree created path={}", path.display());
                self.ceteris_tree.new_file = None;
                self.side_panel.request_refresh();
                self.sync_side_panel_to_active(false, cx);
                self.side_panel.selected = Some(path.clone());
                if file_tree_ops::opens_after_create(&path) {
                    self.ceteris_open_beside(&path, window, cx);
                }
            },
            Err(CreateFileError::InvalidName) => {
                new_file.error = Some(language.text(Message::CeterisFilesNameInvalid).to_owned());
            },
            Err(CreateFileError::Exists) => {
                new_file.error = Some(language.text(Message::CeterisFilesNameTaken).to_owned());
            },
            Err(CreateFileError::Io(error)) => {
                log::error!("ceteris file tree: {error}");
                new_file.error =
                    Some(language.format(Message::CeterisFilesCreateFailed, &[("error", &error)]));
            },
        }
        cx.notify();
    }

    /// The name row, shown under the header while a new file is named.
    pub(super) fn render_ceteris_new_file(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let new_file = self.ceteris_tree.new_file.as_ref()?;
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        Some(
            v_flex()
                .id("ceteris-file-tree-new-file-row")
                .debug_selector(|| "ceteris-file-tree-new-file-row".to_owned())
                .px(px(DRAWER_TEXT_INSET))
                .gap_1()
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.ceteris_tree.new_file = None;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(match &new_file.rename_from {
                            Some(from) => language.format(
                                Message::CeterisFilesRenameEntry,
                                &[("name", &folder_name(from))],
                            ),
                            None => language.format(
                                Message::CeterisFilesNewFileIn,
                                &[("folder", &folder_name(&new_file.folder))],
                            ),
                        }),
                )
                .child(Input::new(&new_file.input).small())
                .when_some(new_file.error.clone(), |row, error| {
                    row.child(div().text_xs().text_color(theme.danger).child(error))
                })
                .into_any_element(),
        )
    }

    /// Pinned folder blocks under the tree header.
    pub(super) fn render_ceteris_pins(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (folders, load_error) = {
            let store = pins(cx);
            (store.pins.folders().to_vec(), store.load_error.clone())
        };
        if folders.is_empty() && load_error.is_none() {
            return None;
        }
        let shown_root =
            self.side_panel.custom_root_active().then(|| self.side_panel.root()).flatten();
        let theme = cx.theme();
        let mut row = h_flex().flex_wrap().gap_1().px(px(DRAWER_TEXT_INSET));
        for (index, folder) in folders.into_iter().enumerate() {
            let current = shown_root == Some(folder.as_path());
            let group = SharedString::from(format!("ceteris-pin-{index}"));
            let click_folder = folder.clone();
            let unpin_folder = folder.clone();
            let menu_folder = folder.clone();
            let tip = folder.display().to_string();
            row = row.child(
                h_flex()
                    .id(group.clone())
                    .group(group.clone())
                    .debug_selector(move || format!("ceteris-file-tree-pin-{index}"))
                    .h(px(24.0))
                    .max_w(px(160.0))
                    .pl_2()
                    .pr(px(2.0))
                    .gap(px(2.0))
                    .items_center()
                    .rounded(crate::gpui_shell::ceteris::look::small_radius())
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .cursor_pointer()
                    .when(current, |pin| pin.bg(theme.tab_active))
                    .hover(|pin| pin.bg(theme.list_hover))
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                    })
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(folder_name(&folder)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("ceteris-pin-remove-{index}")))
                            .size(px(16.0))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .invisible()
                            .group_hover(group, |x| x.visible())
                            .hover(|x| x.bg(theme.list_active))
                            .child(Icon::new(IconName::Close).size(px(10.0)))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                if pins(cx).pins.unpin(&unpin_folder) {
                                    save_pins(cx);
                                }
                            })),
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            let pin = Some(menu_folder.clone());
                            this.ceteris_open_spot_menu(
                                MenuSpot::Pin,
                                pin,
                                event.position,
                                window,
                                cx,
                            );
                        }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if current {
                            this.side_panel.clear_custom_root();
                        } else {
                            this.side_panel.set_custom_root(click_folder.clone());
                        }
                        cx.notify();
                    })),
            );
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        Some(
            v_flex()
                .gap_1()
                .child(row)
                .when_some(load_error, |pins, _| {
                    pins.child(
                        div()
                            .px(px(DRAWER_TEXT_INSET))
                            .text_xs()
                            .text_color(cx.theme().warning)
                            .child(language.text(Message::CeterisFilesPinsUnreadable)),
                    )
                })
                .into_any_element(),
        )
    }

    /// Move `path` to the Recycle Bin at once (no confirm: nothing is erased).
    pub(super) fn ceteris_delete_to_recycle_bin(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !path.exists() {
            self.side_panel.set_notice(PanelNotice::PathUnavailable);
            cx.notify();
            return;
        }
        log::info!("ceteris file tree recycle path={}", path.display());
        let task = cx.background_executor().spawn({
            let path = path.clone();
            async move { crate::display::send_to_recycle_bin(&path) }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.side_panel.request_refresh();
                        this.sync_side_panel_to_active(false, cx);
                    },
                    Err(error) => {
                        log::error!(
                            "ceteris file tree recycle failed path={} error={error}",
                            path.display()
                        );
                        this.side_panel.set_notice(PanelNotice::DeleteFailed(error));
                    },
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Where a Ceteris tree menu was opened that is not a row (Electron
/// `FileTreePanel`: the header, a pin block, the blank area below the rows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuSpot {
    /// The header: the folder the tree shows.
    Header,
    /// Empty space under the rows: the folder the tree shows.
    Blank,
    /// A pinned folder block: that folder.
    Pin,
}

/// One item of a [`MenuSpot`] menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpotItem {
    NewFile,
    Pin,
    Unpin,
    OpenInExplorer,
}

/// The items of the menu at `spot` for `folder`. `local` is false for a WSL
/// guest tree, where files are not created from Windows (the + button is off
/// there too); `pinned` says whether `folder` is in the pin list.
/// Every spot ends with Open in File Explorer, which opens the folder itself.
pub(super) fn spot_items(spot: MenuSpot, local: bool, pinned: bool) -> Vec<SpotItem> {
    let mut items = match spot {
        MenuSpot::Header if !local => Vec::new(),
        MenuSpot::Header | MenuSpot::Pin if pinned => vec![SpotItem::Unpin],
        MenuSpot::Header | MenuSpot::Pin => vec![SpotItem::Pin],
        MenuSpot::Blank if local => vec![SpotItem::NewFile],
        MenuSpot::Blank => Vec::new(),
    };
    items.push(SpotItem::OpenInExplorer);
    items
}

impl NebulaWorkspace {
    /// Right click on the header or the blank area of the tree (the folder the
    /// tree shows) or on a pin block (`pin`, that folder).
    pub(super) fn ceteris_open_spot_menu(
        &mut self,
        spot: MenuSpot,
        pin: Option<PathBuf>,
        position: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wsl = self.side_panel.file_wsl_root().filter(|_| pin.is_none()).cloned();
        let Some(folder) = pin.or_else(|| self.side_panel.root().map(Path::to_path_buf)) else {
            return;
        };
        // A WSL guest tree's root is only a key for expanding rows; Explorer
        // needs the UNC spelling, like the WSL row menu.
        let explorer = match &wsl {
            Some(root) => crate::shell_detect::wsl_unc_path(&root.distro, &root.guest),
            None => folder.clone(),
        };
        let items = spot_items(spot, wsl.is_none(), pins(cx).pins.contains(&folder));
        let workspace = cx.entity().downgrade();
        let language = crate::gpui_shell::config::ui_language(cx);
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for item in &items {
                let target = if *item == SpotItem::OpenInExplorer { &explorer } else { &folder };
                menu = spot_menu_item(menu, *item, target, workspace.clone(), language);
            }
            menu
        });
        self.ceteris_show_tree_menu(menu, position, window, cx);
    }

    /// Show `menu` in the tree's single context menu slot.
    fn ceteris_show_tree_menu(
        &mut self,
        menu: Entity<PopupMenu>,
        position: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        menu.focus_handle(cx).focus(window, cx);
        let subscription =
            cx.subscribe_in(&menu, window, |this, _, _: &gpui::DismissEvent, _, cx| {
                this.file_tree_menu = None;
                cx.notify();
            });
        self.file_tree_menu =
            Some(super::FileTreeContextMenu { menu, position, _subscription: subscription });
        cx.notify();
    }
}

fn spot_menu_item(
    menu: PopupMenu,
    item: SpotItem,
    folder: &Path,
    workspace: gpui::WeakEntity<NebulaWorkspace>,
    language: UiLanguage,
) -> PopupMenu {
    let folder = folder.to_path_buf();
    match item {
        SpotItem::NewFile => menu.item(
            PopupMenuItem::new(language.text(Message::CeterisFilesNewFile))
                .icon(IconName::Plus)
                .on_click(move |_, window, cx| {
                    let _ = workspace.update(cx, |this, cx| {
                        this.ceteris_start_new_file(folder.clone(), window, cx);
                    });
                }),
        ),
        SpotItem::Pin => menu.item(
            PopupMenuItem::new(language.text(Message::CeterisFilesPin))
                .icon(IconName::Star)
                .on_click(move |_, _, cx| {
                    if pins(cx).pins.pin(folder.clone()) {
                        save_pins(cx);
                    }
                }),
        ),
        SpotItem::Unpin => menu.item(
            PopupMenuItem::new(language.text(Message::CeterisFilesUnpin))
                .icon(IconName::StarOff)
                .on_click(move |_, _, cx| {
                    if pins(cx).pins.unpin(&folder) {
                        save_pins(cx);
                    }
                }),
        ),
        SpotItem::OpenInExplorer => menu.item(
            PopupMenuItem::new(language.text(Message::CeterisFilesOpenInExplorer))
                .icon(IconName::FolderOpen)
                .on_click(move |_, _, _| super::super::open_in_file_manager(&folder)),
        ),
    }
}

/// Ceteris items of the file tree context menu for a local row.
pub(super) fn menu_items(
    menu: PopupMenu,
    workspace: gpui::WeakEntity<NebulaWorkspace>,
    path: PathBuf,
    is_dir: bool,
    language: UiLanguage,
) -> PopupMenu {
    let new_in = workspace.clone();
    let new_target = path.clone();
    let menu = menu.item(
        PopupMenuItem::new(language.text(Message::CeterisFilesNewFile))
            .icon(IconName::Plus)
            .on_click(move |_, window, cx| {
                let _ = new_in.update(cx, |this, cx| {
                    let Some(root) = this.side_panel.root().map(Path::to_path_buf) else { return };
                    let folder = file_tree_ops::new_file_folder(Some((&new_target, is_dir)), &root);
                    this.ceteris_start_new_file(folder, window, cx);
                });
            }),
    );
    let rename_in = workspace.clone();
    let rename_path = path.clone();
    let menu = menu.item(PopupMenuItem::new(language.text(Message::CeterisFilesRename)).on_click(
        move |_, window, cx| {
            let _ = rename_in.update(cx, |this, cx| {
                this.ceteris_start_rename(rename_path.clone(), window, cx);
            });
        },
    ));
    if !is_dir {
        return menu;
    }
    let open_path = path.clone();
    let pin_path = path.clone();
    menu.item(
        PopupMenuItem::new(language.text(Message::CeterisFilesOpenInExplorer))
            .icon(IconName::FolderOpen)
            .on_click(move |_, _, _| super::super::open_in_file_manager(&open_path)),
    )
    .item(
        PopupMenuItem::new(language.text(Message::CeterisFilesPin)).icon(IconName::Star).on_click(
            move |_, _, cx| {
                if pins(cx).pins.pin(pin_path.clone()) {
                    save_pins(cx);
                }
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use super::{MenuSpot, SpotItem, is_slow_second_click, spot_items};

    const EXPLORER: SpotItem = SpotItem::OpenInExplorer;

    #[test]
    fn header_menu_toggles_the_pin_of_the_shown_folder() {
        assert_eq!(spot_items(MenuSpot::Header, true, false), vec![SpotItem::Pin, EXPLORER]);
        assert_eq!(spot_items(MenuSpot::Header, true, true), vec![SpotItem::Unpin, EXPLORER]);
        assert_eq!(spot_items(MenuSpot::Header, false, false), vec![EXPLORER], "WSL guest tree");
    }

    #[test]
    fn blank_space_menu_creates_a_file_in_local_trees_only() {
        assert_eq!(spot_items(MenuSpot::Blank, true, false), vec![SpotItem::NewFile, EXPLORER]);
        assert_eq!(spot_items(MenuSpot::Blank, true, true), vec![SpotItem::NewFile, EXPLORER]);
        assert_eq!(spot_items(MenuSpot::Blank, false, false), vec![EXPLORER], "WSL guest tree");
    }

    #[test]
    fn pin_block_menu_unpins_and_opens_the_pinned_folder() {
        assert_eq!(spot_items(MenuSpot::Pin, true, true), vec![SpotItem::Unpin, EXPLORER]);
    }

    #[test]
    fn only_a_slow_single_click_on_the_selected_row_renames() {
        let start = Instant::now();
        let last = (PathBuf::from("a.md"), start);
        let at = |ms| start + Duration::from_millis(ms);
        let a = Path::new("a.md");
        assert!(is_slow_second_click(Some(&last), a, true, 1, at(800)));
        assert!(!is_slow_second_click(Some(&last), a, true, 1, at(200)), "double click speed");
        assert!(!is_slow_second_click(Some(&last), a, true, 1, at(3000)), "a new click");
        assert!(!is_slow_second_click(Some(&last), a, false, 1, at(800)), "not selected");
        assert!(!is_slow_second_click(Some(&last), a, true, 2, at(800)), "double click");
        assert!(!is_slow_second_click(Some(&last), Path::new("b.md"), true, 1, at(800)));
        assert!(!is_slow_second_click(None, a, true, 1, at(800)));
    }
}
