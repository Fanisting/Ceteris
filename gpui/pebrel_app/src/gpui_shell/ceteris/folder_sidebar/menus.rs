//! Right click menus of the FOLDERS section (folder, tag, quick launch) and
//! the inline text fields they open (rename folder, add tag, rename tag).
//!
//! Key design:
//! - One menu at a time, hosted by the section itself (`render_menu`), never
//!   with `ContextMenuExt` per row: Pebrel found that every row then renders
//!   the same popup and the shadows stack (see `workspace/tab_menu.rs`).
//! - Inline fields commit on Enter and cancel on Esc or blur, like Pebrel's
//!   tab rename. No dialogs, no confirm on remove (the folder on disk is never
//!   touched, and the folder comes back when a tab opens there).
//!
//! Do not add menu accelerators (red line: no in-app shortcuts).

use gpui::{
    Anchor, AnyElement, AppContext as _, Context, DismissEvent, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Styled as _, Window,
    anchored, deferred, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, IconName};

use super::super::folder_store;
use super::{EditTarget, InlineEdit, SidebarMenu, SidebarState, open_new_tab_page, rows};
use crate::ceteris::folder_tags::TAG_COLORS;
use crate::gpui_shell::workspace::NebulaWorkspace;
use crate::i18n::Message;

pub(crate) fn render_menu(state: &SidebarState) -> Option<AnyElement> {
    let menu = state.menu.as_ref()?;
    Some(
        deferred(
            anchored()
                .position(menu.position)
                .anchor(Anchor::TopLeft)
                .snap_to_window_with_margin(px(8.0))
                .child(div().id("ceteris-folder-menu").child(menu.menu.clone())),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

fn host_menu(
    workspace: &mut NebulaWorkspace,
    menu: gpui::Entity<PopupMenu>,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    menu.focus_handle(cx).focus(window, cx);
    let subscription = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, _, cx| {
        this.ceteris_sidebar_mut().menu = None;
        cx.notify();
    });
    workspace.ceteris_sidebar_mut().menu =
        Some(SidebarMenu { menu, position, _subscription: subscription });
    cx.notify();
}

/// Runs `action` on the workspace from a menu item, closing the menu first.
fn on_workspace(
    weak: &gpui::WeakEntity<NebulaWorkspace>,
    action: impl Fn(&mut NebulaWorkspace, &mut Window, &mut Context<NebulaWorkspace>) + 'static,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
    let weak = weak.clone();
    move |_, window, cx| {
        if let Some(workspace) = weak.upgrade() {
            workspace.update(cx, |workspace, cx| {
                workspace.ceteris_sidebar_mut().menu = None;
                action(workspace, window, cx);
                cx.notify();
            });
        }
    }
}

pub(super) fn open_folder_menu(
    workspace: &mut NebulaWorkspace,
    folder: String,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let store = folder_store::get(cx);
    let bookmark = store.folders.get(&folder).cloned();
    let temporary = bookmark.is_none();
    let default_id = bookmark.as_ref().and_then(|b| b.default_template_id.clone());
    let launch_id =
        default_id.clone().unwrap_or_else(|| store.templates.default_template_id.clone());
    let launch_name = store
        .templates
        .get(&launch_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| launch_id.clone());
    let templates: Vec<(String, String)> =
        store.templates.visible().map(|t| (t.id.clone(), t.name.clone())).collect();
    let folder_tags: Vec<String> = bookmark.as_ref().map(|b| b.tags.clone()).unwrap_or_default();
    let all_tags: Vec<String> = crate::ceteris::folder_tags::count_tags(
        store.folders.bookmarks().iter().map(|b| b.tags.as_slice()),
    )
    .into_iter()
    .map(|(tag, _)| tag)
    .collect();
    let weak = cx.entity().downgrade();
    let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
        let f = folder.clone();
        let mut menu = menu.external_link_icon(false).item(
            PopupMenuItem::new(language.text(Message::CeterisSidebarMenuNewTabPage))
                .icon(IconName::Plus)
                .on_click(on_workspace(&weak, move |w, _, cx| open_new_tab_page(w, f.clone(), cx))),
        );
        let f = folder.clone();
        menu = menu.item(
            PopupMenuItem::new(
                language.format(Message::CeterisSidebarMenuOpenDefault, &[("name", &launch_name)]),
            )
            .icon(IconName::SquareTerminal)
            .on_click(on_workspace(&weak, move |w, window, cx| {
                rows::launch_default(w, &f, window, cx)
            })),
        );
        if !temporary {
            let (f, weak_sub, templates, default_id) =
                (folder.clone(), weak.clone(), templates.clone(), default_id.clone());
            menu = menu.submenu(
                language.text(Message::CeterisSidebarMenuLaunchTemplate),
                window,
                cx,
                move |sub, _, _| {
                    let set = |template: Option<String>| {
                        let f = f.clone();
                        on_workspace(&weak_sub, move |_, window, cx| {
                            let template = template.clone();
                            let f = f.clone();
                            folder_store::mutate(window, cx, move |folders| {
                                folders.set_default_template(&f, template.as_deref())
                            });
                        })
                    };
                    let mut sub = sub.item(
                        PopupMenuItem::new(language.text(Message::CeterisSidebarMenuNoTemplate))
                            .checked(default_id.is_none())
                            .on_click(set(None)),
                    );
                    for (id, name) in &templates {
                        sub = sub.item(
                            PopupMenuItem::new(name.clone())
                                .checked(default_id.as_deref() == Some(id.as_str()))
                                .on_click(set(Some(id.clone()))),
                        );
                    }
                    sub
                },
            );
            menu = menu.separator();
            let (f, name_prefill) =
                (folder.clone(), bookmark.as_ref().and_then(|b| b.display_name.clone()));
            menu = menu.item(
                PopupMenuItem::new(language.text(Message::CeterisSidebarMenuRename)).on_click(
                    on_workspace(&weak, move |w, window, cx| {
                        begin_edit(
                            w,
                            EditTarget::RenameFolder(f.clone()),
                            name_prefill.clone().unwrap_or_default(),
                            language.text(Message::CeterisSidebarRenamePlaceholder),
                            window,
                            cx,
                        )
                    }),
                ),
            );
            let (f, weak_sub, folder_tags, all_tags) =
                (folder.clone(), weak.clone(), folder_tags.clone(), all_tags.clone());
            menu = menu.submenu(
                language.text(Message::CeterisSidebarMenuTags),
                window,
                cx,
                move |sub, _, _| {
                    let mut sub = sub;
                    for tag in &all_tags {
                        let has = folder_tags.contains(tag);
                        let (f, tag, current) = (f.clone(), tag.clone(), folder_tags.clone());
                        sub = sub.item(PopupMenuItem::new(tag.clone()).checked(has).on_click(
                            on_workspace(&weak_sub, move |_, window, cx| {
                                let mut next = current.clone();
                                if has {
                                    next.retain(|t| t != &tag);
                                } else {
                                    next.push(tag.clone());
                                }
                                let f = f.clone();
                                folder_store::mutate(window, cx, move |folders| {
                                    folders.set_tags(&f, &next)
                                });
                            }),
                        ));
                    }
                    let f = f.clone();
                    sub.item(
                        PopupMenuItem::new(language.text(Message::CeterisSidebarMenuNewTag))
                            .on_click(on_workspace(&weak_sub, move |w, window, cx| {
                                begin_edit(
                                    w,
                                    EditTarget::AddTag(f.clone()),
                                    String::new(),
                                    language.text(Message::CeterisSidebarTagPlaceholder),
                                    window,
                                    cx,
                                )
                            })),
                    )
                },
            );
        }
        menu = menu.separator();
        let path = folder.clone();
        menu = menu.item(
            PopupMenuItem::new(language.text(Message::CeterisSidebarMenuCopyPath))
                .icon(IconName::Copy)
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(path.clone()))
                }),
        );
        let path = folder.clone();
        menu = menu.item(
            PopupMenuItem::new(language.text(Message::CeterisSidebarMenuShowInExplorer))
                .icon(IconName::FolderOpen)
                .on_click(move |_, _, _| {
                    if let Err(error) =
                        crate::platform::file_manager::reveal(std::path::Path::new(&path))
                    {
                        log::error!("ceteris sidebar: cannot show {path} in Explorer: {error}");
                    }
                }),
        );
        menu = menu.separator();
        let f = folder.clone();
        if temporary {
            menu.item(PopupMenuItem::new(language.text(Message::CeterisSidebarMenuKeep)).on_click(
                on_workspace(&weak, move |_, window, cx| {
                    let f = f.clone();
                    let now = crate::ceteris::folders::now_ms();
                    folder_store::mutate(window, cx, move |folders| {
                        folders.ensure_local(std::path::Path::new(&f), now).map(|_| ())
                    });
                }),
            ))
        } else {
            menu.item(
                PopupMenuItem::new(language.text(Message::CeterisSidebarMenuRemove))
                    .icon(IconName::Delete)
                    .on_click(on_workspace(&weak, move |_, window, cx| {
                        let f = f.clone();
                        folder_store::mutate(window, cx, move |folders| folders.remove(&f));
                    })),
            )
        }
    });
    host_menu(workspace, menu, position, window, cx);
}

fn colour_label(id: &str) -> Message {
    match id {
        "red" => Message::CeterisSidebarColourRed,
        "orange" => Message::CeterisSidebarColourOrange,
        "yellow" => Message::CeterisSidebarColourYellow,
        "green" => Message::CeterisSidebarColourGreen,
        "cyan" => Message::CeterisSidebarColourCyan,
        "blue" => Message::CeterisSidebarColourBlue,
        "purple" => Message::CeterisSidebarColourPurple,
        _ => Message::CeterisSidebarColourPink,
    }
}

pub(super) fn open_tag_menu(
    workspace: &mut NebulaWorkspace,
    tag: String,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let picked = folder_store::get(cx).folders.tag_colors().get(&tag).cloned();
    let weak = cx.entity().downgrade();
    let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
        let (t, weak_sub, picked) = (tag.clone(), weak.clone(), picked.clone());
        let menu = menu.external_link_icon(false).submenu(
            language.text(Message::CeterisSidebarTagColour),
            window,
            cx,
            move |mut sub, _, _| {
                for (id, rgb) in TAG_COLORS {
                    let t = t.clone();
                    sub = sub.item(
                        PopupMenuItem::element(move |_, _| {
                            gpui_component::h_flex()
                                .gap_2()
                                .items_center()
                                .child(div().size(px(10.0)).rounded_full().bg(gpui::rgb(rgb)))
                                .child(language.text(colour_label(id)))
                        })
                        .checked(picked.as_deref() == Some(id))
                        .on_click(on_workspace(
                            &weak_sub,
                            move |_, window, cx| {
                                let t = t.clone();
                                folder_store::mutate(window, cx, move |folders| {
                                    folders.set_tag_color(&t, id)
                                });
                            },
                        )),
                    );
                }
                sub
            },
        );
        let t = tag.clone();
        let menu = menu.item(
            PopupMenuItem::new(language.text(Message::CeterisSidebarTagRename)).on_click(
                on_workspace(&weak, move |w, window, cx| {
                    begin_edit(w, EditTarget::RenameTag(t.clone()), t.clone(), "", window, cx)
                }),
            ),
        );
        let t = tag.clone();
        menu.item(
            PopupMenuItem::new(language.text(Message::CeterisSidebarTagDelete))
                .icon(Icon::new(IconName::Delete))
                .on_click(on_workspace(&weak, move |w, window, cx| {
                    let t = t.clone();
                    w.ceteris_sidebar_mut().tag_filter.retain(|x| x != &t);
                    folder_store::mutate(window, cx, move |folders| {
                        folders.delete_tag(&t);
                        Ok(())
                    });
                })),
        )
    });
    host_menu(workspace, menu, position, window, cx);
}

/// Pick which agents the ghost row shows (Electron: quick launch settings).
pub(super) fn open_quick_launch_menu(
    workspace: &mut NebulaWorkspace,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let language = crate::gpui_shell::config::ui_language(cx);
    let store = folder_store::get(cx);
    let chosen = store.settings.quick_launch.clone();
    let installed = store.installed.clone();
    let templates: Vec<(String, String)> = store
        .templates
        .visible()
        .filter(|t| installed.as_ref().is_none_or(|ids| ids.contains(&t.id)))
        .map(|t| (t.id.clone(), t.name.clone()))
        .collect();
    let weak = cx.entity().downgrade();
    let menu = PopupMenu::build(window, cx, move |menu, _, _| {
        let mut menu = menu
            .external_link_icon(false)
            .label(language.text(Message::CeterisSidebarQuickLaunchMenu));
        for (id, name) in &templates {
            let on = chosen.contains(id);
            let (id, chosen) = (id.clone(), chosen.clone());
            menu = menu.item(PopupMenuItem::new(name.clone()).checked(on).on_click(on_workspace(
                &weak,
                move |_, window, cx| {
                    let mut next = chosen.clone();
                    if on {
                        next.retain(|x| x != &id);
                    } else if next.len() < pebrel_settings::ceteris::sidebar::QUICK_LAUNCH_MAX {
                        next.push(id.clone());
                    }
                    let value =
                        pebrel_settings::ceteris::sidebar::SidebarSettings::quick_launch_value(
                            &next,
                        );
                    folder_store::set_setting(
                        window,
                        cx,
                        pebrel_settings::ceteris::sidebar::QUICK_LAUNCH_KEY,
                        value,
                        move |settings| settings.quick_launch = next.clone(),
                    );
                },
            )));
        }
        menu
    });
    host_menu(workspace, menu, position, window, cx);
}

fn begin_edit(
    workspace: &mut NebulaWorkspace,
    target: EditTarget,
    prefill: String,
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    let subscription = cx.subscribe_in(
        &input,
        window,
        |this: &mut NebulaWorkspace,
         input: &gpui::Entity<InputState>,
         event: &InputEvent,
         window,
         cx| {
            if this.ceteris_sidebar().edit.as_ref().is_none_or(|edit| edit.input != *input) {
                return;
            }
            match event {
                InputEvent::PressEnter { .. } => commit_edit(this, window, cx),
                InputEvent::Blur => {
                    this.ceteris_sidebar_mut().edit = None;
                    cx.notify();
                },
                _ => {},
            }
        },
    );
    input.update(cx, |state, cx| {
        state.set_value(prefill, window, cx);
        state.focus(window, cx);
    });
    workspace.ceteris_sidebar_mut().edit =
        Some(InlineEdit { target, input, _subscription: subscription });
    // Select the prefill so typing replaces it, as Pebrel's tab rename does
    // (`InputState::select_all` is private; the action is public).
    cx.on_next_frame(window, |this, window, cx| {
        let Some(edit) = this.ceteris_sidebar().edit.as_ref() else { return };
        if edit.input.read(cx).focus_handle(cx).is_focused(window) {
            window.dispatch_action(Box::new(gpui_component::input::SelectAll), cx);
        }
    });
    cx.notify();
}

fn commit_edit(
    workspace: &mut NebulaWorkspace,
    window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) {
    let Some(edit) = workspace.ceteris_sidebar_mut().edit.take() else { return };
    let text = edit.input.read(cx).value().to_string();
    match edit.target {
        EditTarget::RenameFolder(folder) => {
            folder_store::mutate(window, cx, move |folders| folders.rename(&folder, &text));
        },
        EditTarget::AddTag(folder) => {
            folder_store::mutate(window, cx, move |folders| {
                let mut tags = folders.get(&folder).map(|b| b.tags.clone()).unwrap_or_default();
                tags.push(text.clone());
                folders.set_tags(&folder, &tags)
            });
        },
        EditTarget::RenameTag(tag) => {
            let typed = text.trim().to_owned();
            let state = workspace.ceteris_sidebar_mut();
            if let Some(selected) = state.tag_filter.iter_mut().find(|t| **t == tag) {
                *selected = typed.clone();
            }
            folder_store::mutate(window, cx, move |folders| folders.rename_tag(&tag, &typed));
        },
    }
    cx.notify();
}
