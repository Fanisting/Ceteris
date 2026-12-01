# Feature coverage of the GPUI port

Audit of `rewrite/gpui` at fb31b8d against every feature id in `ceteris-features.md` (109 features, areas A to K). For each feature, the code was searched for each part of its "Does:" text: functions, settings keys, i18n keys and tests. The progress notes in `progress/` were treated as leads, not as evidence. Remote (w4-remote) and Link (w4-link), area E, are being worked on and were not audited.

Status:
- **done:** everything described is present.
- **partial:** some of it is missing; the missing part is named in the row.
- **missing:** nothing was found.
- **Pebrel:** Pebrel's own code covers the feature; any gap is named in the row.
- **in progress:** assigned to w4-remote or w4-link, not audited.

Paths are relative to `gpui/pebrel_app/src/` unless they start with `ceteris_mcp/`, `extensions/`, `pebrel_settings/`, `pebrel_terminal/`, `pebrel_split/` or `scripts/` (those are relative to `gpui/`).

## Counts

| Area | done | partial | Pebrel | missing | in progress | total |
| --- | --- | --- | --- | --- | --- | --- |
| A. Terminal and tabs | 5 | 7 | 5 | 0 | 0 | 17 |
| B. Sessions, folders and sidebar | 5 | 3 | 0 | 0 | 0 | 8 |
| C. Agents and AI features | 14 | 6 | 0 | 0 | 0 | 20 |
| D. File tree, file viewer and editors | 5 | 8 | 2 | 0 | 0 | 15 |
| E. Remote: SSH, SFTP, tmux, Link | 0 | 0 | 0 | 0 | 15 | 15 |
| F. Themes, look and animations | 3 | 5 | 0 | 0 | 0 | 8 |
| G. Notifications | 1 | 2 | 0 | 0 | 0 | 3 |
| H. Settings and data | 2 | 3 | 2 | 0 | 0 | 7 |
| I. Updates and release | 0 | 4 | 0 | 0 | 0 | 4 |
| J. Plugins, MCP and hooks | 4 | 2 | 0 | 0 | 0 | 6 |
| K. Misc and system integration | 1 | 2 | 2 | 1 | 0 | 6 |
| **Total** | **40** | **42** | **11** | **1** | **15** | **109** |

The one missing feature, dev-tooling, is a note-only item. The port plan says to skip it or replace it with Pebrel's own checks.

## A. Terminal and tabs

| id | status | where | missing |
| --- | --- | --- | --- |
| term-core | partial | `gpui_shell/workspace/keyboard_bindings.rs`, `gpui_shell/terminal/view.rs`, `gpui_shell/terminal/view/pointer.rs`, `gpui_shell/ceteris/shortcut_policy.rs`, `gpui_shell/ceteris/behavior.rs` | Right click menu has no Clear or Search; there is no underline cursor on an ended session |
| pty-sessions | Pebrel | `pebrel_terminal/src/tty/windows/conpty.rs`, `gpui_shell/workspace/terminal_activity.rs`, `ceteris/template_launch.rs`, `agent_env.rs` | No `activeIdleThresholdSeconds` setting; env names are `CETERIS_PANE_ID` and `CETERIS_RUNTIME_ENDPOINT`, not the Electron `CETERIS_CONTROL_*` set |
| shell-hooks-cwd | partial | Pebrel shell hooks, `pebrel_terminal/src/osc_cwd.rs`, `ceteris/tab_folders.rs`, `gpui_shell/ceteris/status_filter.rs` | No warning icon with the real cwd when a tab leaves its folder (ADR-008) |
| launch-templates | done | `ceteris/templates.rs`, `ceteris/template_edits.rs`, `ceteris/template_env.rs`, `ceteris/template_launch.rs`, `gpui_shell/ceteris/template_editor.rs` | |
| new-tab-page | done | `gpui_shell/ceteris/new_tab_page.rs`, `gpui_shell/ceteris/new_tab_extras.rs`, `ceteris/template_usage.rs` | |
| ghost-tab | partial | `gpui_shell/ceteris/folder_sidebar/rows.rs` (`ghost_strip`, `top_ghost`), `gpui_shell/workspace/top_tabs.rs` | Main agent not put first; first run tip does not wait for the extension card and is not shown with tabs on top |
| tab-bar | partial | `gpui_shell/workspace/tab_menu.rs`, `gpui_shell/workspace/ceteris_agents.rs`, `gpui_shell/workspace/tab_role.rs`, `gpui_shell/workspace/top_tabs.rs` | Tab menu lacks Copy initial path, Copy PID, Show in Explorer and the focus mode window; no active tab triangle; other windows' tabs not greyed in the top strip |
| split-panes | Pebrel | `pebrel_split/src/lib.rs`, `gpui_shell/workspace.rs` (`SplitDrag`) | No 1/2/3/4 layout picker; double click on a divider does not reset it |
| multi-window | partial | `gpui_shell/workspace/windowing.rs`, `gpui_shell/workspace/windowing/ceteris_windows.rs`, `gpui_shell/ceteris/folder_sidebar/rows.rs` | No "Window N" numbering; no ownerless sessions claimed on click (a closed window hides and keeps its tabs) |
| tray-lifecycle | partial | `tray.rs`, `gpui_shell/workspace/windowing/shutdown.rs`, `gpui_shell/ceteris/quit.rs` | Tray menu has only agents, Show and Quit: no New window, Close all windows, running sessions, Settings, "Ceteris: N sessions" tooltip |
| search-paste-drop | done | `gpui_shell/terminal/view.rs`, `gpui_shell/terminal/view/reading/chrome.rs`, `gpui_shell/terminal/view/image_paste.rs`, `gpui_shell/ceteris/drop_rules.rs` | |
| output-flow | Pebrel | `pebrel_terminal/src/event_loop.rs` | |
| conpty-speed | Pebrel | `pebrel_terminal/src/tty/windows/conpty.rs`, `gpui_shell/terminal/view.rs` (`CURSOR_BLINK_IDLE_PAUSE`) | |
| session-restore | partial | `session.rs`, `gpui_shell/workspace/session_recovery.rs`, `ceteris/session_restore.rs`, `ceteris/tab_state.rs` | Custom command, SSH and Admin Shell tabs reopen instead of waiting in the shelf (no `restore` shelf reason) |
| tab-shelf | done | `ceteris/shelf.rs`, `gpui_shell/workspace/ceteris_shelf.rs`, `gpui_shell/ceteris/shelf_box.rs` | |
| admin-wsl-shells | done | `ceteris/templates.rs` (`ADMIN_SHELL_SCRIPT`), `shell_detect.rs`, `gpui_shell/terminal/view/path_drop.rs`, `gpui_shell/terminal/view/image_paste.rs` | |
| terminal-extensions-render | Pebrel | `pebrel_terminal/src/inline_image.rs`, `gpui_shell/terminal/inline_image.rs`, `display/terminal_math.rs` | Formula plugin path (XTVERSION report, placeholder filter) replaced by Pebrel's native terminal math, by decision |

## B. Sessions, folders and sidebar

| id | status | where | missing |
| --- | --- | --- | --- |
| folder-list | partial | `ceteris/folders.rs`, `gpui_shell/ceteris/folder_store.rs`, `gpui_shell/ceteris/folder_sidebar/` | No Local / Remote segment; `ssh:` folders cannot open tabs yet (remote work) |
| folder-tags | done | `ceteris/folder_tags.rs`, `gpui_shell/ceteris/folder_sidebar/menus.rs` | |
| folder-blocks | partial | `gpui_shell/ceteris/folder_sidebar/rows.rs` (`blocks`, `open_block`) | Pebbles cannot be dragged to reorder; width capped at 160 px instead of fitting the name |
| status-filters | done | `gpui_shell/ceteris/status_filter.rs`, `gpui_shell/ceteris/folder_sidebar.rs` | |
| back-chip | done | `ceteris/recent_sessions.rs`, `gpui_shell/ceteris/folder_sidebar/render.rs` | |
| sidebar-bottom-panel | partial | `gpui_shell/ceteris/sidebar_bottom.rs`, `gpui_shell/ceteris/panels.rs` | File tree button opens Pebrel's right drawer, not a card in the bottom slot |
| session-row-behaviour | done | `gpui_shell/ceteris/folder_sidebar/rows.rs` (`tab_row`, `folder_drop_target`) | |
| folder-agent-defaults-row | done | `gpui_shell/ceteris/folder_sidebar/rows.rs` (`FOLDER_EXTRAS`), `gpui_shell/ceteris/model_effort.rs` | |

## C. Agents and AI features

| id | status | where | missing |
| --- | --- | --- | --- |
| agent-phase | done | `ceteris/agent_phase.rs`, `ai_hook/lifecycle/hook_screen.rs`, `gpui_shell/terminal/view/ceteris_phase.rs` | |
| agent-wave | done | `ceteris/agent_wave.rs`, `gpui_shell/ceteris/agent_wave.rs` | |
| celebrations | done | `ceteris/celebration.rs`, `ceteris/pebble.rs`, `gpui_shell/ceteris/celebration.rs`, `gpui_shell/ceteris/pebble.rs` | |
| next-prompt | partial | `ceteris/next_prompt.rs` and `next_prompt/`, `gpui_shell/terminal/view/ceteris_prompting.rs`, `gpui_shell/ceteris/cost_chart.rs`, `ceteris/openrouter_connect.rs` | Model picker is Pebrel's Providers page: no recommended OpenRouter models, no prices |
| agent-titles | done | `ceteris/agent_titles.rs`, `gpui_shell/terminal/view/ceteris_titles.rs` | |
| model-effort | partial | `ceteris/agent_model*.rs`, `ceteris/folder_models.rs`, `gpui_shell/ceteris/model_effort.rs`, `gpui_shell/terminal/view/ceteris_model.rs` | SSH tabs show no model button (spec: model shown read only) |
| skills-panel | done | `ceteris/agent_skills.rs`, `gpui_shell/ceteris/skills.rs` | |
| preset-prompts | done | `preset_prompts.rs`, `gpui_shell/ceteris/prompts.rs`, `runtime_api/tab_control.rs`, `ceteris_mcp/src/tools.rs` | |
| choice-notice | done | `ceteris/choice_prompt.rs`, `gpui_shell/ceteris/choice_notice.rs`, `gpui_shell/ceteris/choice_panel.rs` | |
| name-commands | done | `ceteris/name_commands.rs`, `gpui_shell/ceteris/name_commands.rs` | |
| roles | done | `gpui_shell/workspace/tab_role.rs`, `gpui_shell/workspace/ceteris_coordinator_row.rs`, `runtime_api/tab_control.rs` | |
| coordinator-tour | partial | `ceteris/coordinator_tour.rs`, `gpui_shell/workspace/ceteris_tour.rs` | No spotlight or animated cursor; starts only on a new data dir; no 30 s clipboard fallback for the Fintuner brief |
| show-last-answer | partial | `gpui_shell/terminal/view/ceteris_phase.rs` (`show_last_answer`) | Shows only the Stop hook answer in Pebrel's reader: no transcript lookup, no `last-answer.md` in the viewer, no while-working text |
| main-agent | partial | `gpui_shell/ceteris/profile.rs`, `gpui_shell/ceteris/new_tab_extras.rs` | Card preselects by a fixed order, not the most opened agent; not put first in quick launch |
| user-name | done | `gpui_shell/ceteris/profile.rs`, `ceteris/done_notify.rs` | |
| fintuner-shortcut | partial | `gpui_shell/ceteris/profile.rs` (`set_up_fintuner`) | Reachable only from the settings row, not from the tour or the Role flow |
| legacy-ai-recheck | done | not ported on purpose; `ceteris/electron_import.rs` ignores `ai.*` | |
| agent-wait-helpers | done | `ceteris/agent_model.rs` (`agent_input_after`), `gpui_shell/terminal/view/ceteris_model.rs` (`type_when_agent_ready`) | |
| frequent-prompts | done | `ceteris/next_prompt/frequent.rs` | |
| agent-usage-snapshot | done | `ceteris/agent_usage.rs` | |

## D. File tree, file viewer and editors

| id | status | where | missing |
| --- | --- | --- | --- |
| file-tree | partial | `gpui_shell/workspace/file_tree.rs`, `gpui_shell/workspace/file_tree/ceteris.rs`, `gpui_shell/workspace/details_panel.rs` | No shape loader while folders load; SSH folders use Pebrel's SFTP browser, which is not read only |
| file-tree-new-file | partial | `ceteris/file_tree_ops.rs`, `gpui_shell/workspace/file_tree/ceteris.rs` | No right click New file on empty space (the + header button works) |
| file-tree-pins | partial | `ceteris/file_tree_pins.rs`, `gpui_shell/workspace/file_tree/ceteris.rs` | No Pin to top from the tree header; no remote pins; no import of Electron pins |
| file-tree-explorer | partial | `gpui_shell/workspace/file_tree/ceteris.rs` | Open in File Explorer only on folder rows, not on the header, pin blocks or empty space |
| viewer-shell | partial | `gpui_shell/ceteris/viewer.rs`, `gpui_shell/ceteris/viewer/header.rs`, `ceteris/file_viewer.rs`, `gpui_shell/workspace/ceteris_viewer.rs` | No "use an empty pane" placement; with no terminal the file opens as a Pebrel doc tab, not over the new tab page |
| pdf-viewer | partial | `ceteris_mupdf/`, `gpui_shell/ceteris/pdf/`, `ceteris/pdf/` | Remote PDFs over SFTP not supported (remote work) |
| pdf-slides | done | `gpui_shell/ceteris/pdf/view.rs`, `ceteris/pdf/slides.rs` | Mode remembered per file and pane instead of per window (minor) |
| image-viewer | done | `gpui_shell/doc_tabs.rs`, `gpui_shell/doc_tabs/viewer_zoom.rs`, `gpui_shell/doc_tabs/svg_image.rs` | |
| markdown-view | partial | `gpui_shell/file_editor/preview.rs`, `gpui_shell/ceteris/onepage.rs` | OnePage bold and italic colours, inline code pills, grid tables and the floating quote bar not ported |
| text-editing | done | `gpui_shell/file_editor/`, `gpui_shell/code_tab.rs`, `ceteris/text_drafts.rs` | |
| code-files | partial | `ceteris/file_viewer.rs`, `gpui_shell/ceteris/grammars.rs`, `ceteris/code_lint.rs`, `gpui_shell/ceteris/viewer/lint.rs` | Julia, Fortran and GAMS open as plain text, no highlighting |
| large-text-files | done | `ceteris/large_text.rs`, `gpui_shell/ceteris/large_text.rs` | |
| formula-claude | Pebrel | `gpui_shell/terminal/math_overlay.rs`, `display/terminal_math.rs` | latex-math plugin path not ported, by decision |
| formula-codex | Pebrel | `gpui_shell/terminal/math_overlay.rs` | No off switch and no "add instruction to AGENTS.md" button |
| auto-open-written | done | `ceteris_mcp/src/open_written.rs`, `extensions/ceteris-next-tabs/hooks/hooks.json`, `gpui_shell/workspace/runtime_tabs.rs` | |

## E. Remote: SSH, SFTP, tmux, Ceteris Link

| id | status | where | missing |
| --- | --- | --- | --- |
| ssh-profiles | in progress | w4-remote | |
| ssh-remote-folders | in progress | w4-remote | |
| ssh-tmux | in progress | w4-remote | |
| sftp-tree | in progress | w4-remote | |
| ssh-askpass | in progress | w4-remote | |
| link-core | in progress | w4-link | |
| link-views | in progress | w4-link | |
| link-resume | in progress | w4-link | |
| type-ahead | in progress | w4-link | |
| link-local-ui | in progress | w4-link | |
| link-test | in progress | w4-link | |
| image-paste | in progress | w4-link | |
| remote-setup-guide | in progress | w4-remote, w4-link | |
| link-notify-local | in progress | w4-link | |
| link-host-prereqs | in progress | w4-link | |

## F. Themes, look and animations

| id | status | where | missing |
| --- | --- | --- | --- |
| theme-engine | done | `ceteris_themes/`, `gpui_shell/settings_pane/ceteris_picker.rs` | Picker is a grouped list, not the MD3 dropdown with variant chips (minor) |
| legado-live | partial | `ceteris_themes/legado_live.rs`, `platform/accent_color.rs` | Windows Accent theme does not follow a live accent colour change |
| pili-themes | done | `ceteris_themes/catalog.json`, `ceteris_themes/tests.rs` | |
| custom-themes | done | `ceteris_themes/custom_css.rs`, `gpui_shell/workspace/ceteris_theme_watch.rs` | |
| md3-look | partial | `gpui_shell/ceteris/look.rs`, `gpui_shell/motion.rs` | About 50 hard coded 6 px radii, 12 px dialogs and Pebrel motion kept; no MD3 dialog and menu motion, no settings page fade |
| shape-loader | partial | `ceteris/shape_loader.rs`, `gpui_shell/ceteris/shape_loader.rs` | Not used for file tree loading (remote parts: SSH picker, SFTP, Link banner, long paste and image upload pills) |
| window-chrome | partial | `gpui_shell/workspace/window_titlebar.rs`, `gpui_shell/ceteris/titlebar.rs` | No channel label or "Window N" in the title; app name only in sidebar layout; Local/Link badge is Link work |
| fonts-zoom | partial | `gpui_shell/settings_pane/font_picker.rs`, `gpui_shell/workspace/ceteris_font_sync.rs` | No recommended font group (Cascadia Mono, JetBrains Mono, Consolas, LXGW WenKai Mono); UI zoom replaced by Pebrel's UI font size |

## G. Notifications

| id | status | where | missing |
| --- | --- | --- | --- |
| toasts | done | `gpui_shell/toast.rs`, `gpui_shell/ceteris/update_notice.rs`, `gpui_shell/ceteris/choice_notice.rs` | |
| done-notify | partial | `ceteris/done_notify.rs`, `gpui_shell/workspace/ceteris_agents.rs` | Bell is a tab menu item, not a button beside the model buttons; no "Send a test notification" |
| cute-notify | partial | `ceteris/push_voice.rs`, `ceteris/push_voice_client.rs` | No row to change the model; voices are A to E buttons without cards or examples; no "send a sample in this voice" |

## H. Settings and data

| id | status | where | missing |
| --- | --- | --- | --- |
| settings-model | Pebrel | `gpui_shell/settings_pane.rs`, `gpui_shell/ceteris/settings.rs` | Ceteris rows sit on one Ceteris page instead of Electron's categories (by design) |
| persistence | done | `atomic_file.rs`, `ceteris/folders.rs`, `ceteris/stores.rs` | |
| settings-archive | partial | `ceteris/archive.rs`, `gpui_shell/ceteris/archive.rs` | SSH profiles neither exported nor imported (waits on remote) |
| data-bundle | partial | `ceteris/data_bundle.rs`, `gpui_shell/ceteris/data_bundle.rs` | Bundled tabs are counted on import but never reopened |
| secrets | Pebrel | platform credentials (service `CeterisNext`), `ceteris/electron_secrets.rs` | |
| logs | done | `ceteris/logs.rs`, `gpui_shell/ceteris/about.rs` | |
| data-folder-info | partial | `gpui_shell/ceteris/about.rs` | About shows no update status or Download link |

## I. Updates and release

| id | status | where | missing |
| --- | --- | --- | --- |
| ceteris-update-check | partial | `ceteris/update_check.rs`, `gpui_shell/ceteris/update_notice.rs` | Not limited to stable; no settings dot, no Download or Details buttons, no Check now; shows while Settings is open |
| release-channels | partial | `pebrel_settings/src/channel.rs`, `ceteris/channel.rs`, `brand.rs` | No per channel Link port, tmux socket, exe and installer names; beta and dev still check for updates |
| agent-updates | partial | `ceteris/agent_versions.rs`, `gpui_shell/ceteris/agent_updates.rs` | Checks run on every channel, not stable only |
| agent-full-reload | partial | `ceteris/agent_reload.rs`, `gpui_shell/ceteris/agent_reload.rs` | No warning about shell tabs running the agent by hand; roles not restored; final notice has no button to the first continued tab |

## J. Plugins, MCP and hooks

| id | status | where | missing |
| --- | --- | --- | --- |
| tab-control-pipe | done | `runtime_api/tab_control.rs`, `tab_control.rs` | Runtime API instead of the Electron named pipe; 0.4.x plugin wire compatibility dropped by design |
| ceteris-tabs-mcp | done | `ceteris_mcp/src/`, `extensions/ceteris-next-tabs/` | |
| plugin-hooks | done | `extensions/ceteris-next-tabs/hooks/hooks.json`, `ceteris_mcp/src/open_written.rs`, `ai_hook.rs` | |
| codex-mcp-config | done | `ceteris/extensions.rs`, `gpui_shell/ceteris/extensions.rs` | |
| extension-setup-card | partial | `ceteris/extensions.rs`, `gpui_shell/ceteris/extensions.rs` | Not shown again after an update; other first run hints do not wait for it; no formula items (by decision) |
| local-marketplace | partial | `extensions/`, `scripts/installer.iss`, `ceteris/extensions.rs` | No `guides` folder shipped (needed by remote-setup-guide); no latex-math plugin (by decision) |

## K. Misc and system integration

| id | status | where | missing |
| --- | --- | --- | --- |
| explorer-menu | partial | `scripts/installer.iss` (HKCU `Directory\shell\CeterisNext`) | No Settings row with live status; no Windows 11 modern menu entry; no choice of where the folder opens |
| autostart-startup | Pebrel | `platform/startup.rs`, `gpui_shell/workspace/windowing/startup.rs` | Electron `autoStart` not imported |
| i18n | done | `pebrel_app/i18n/en-US.json`, `zh-CN.json` (444 `ceteris.*` keys each) | |
| clipboard | Pebrel | `clipboard.rs` | |
| security-shell | partial | `file_uri.rs` (`is_web_or_protocol_uri`), `gpui_shell/terminal/answer_reader.rs` | Terminal and answer reader links open any scheme (mailto, vscode:// and so on), not only http(s) |
| dev-tooling | missing | none | Note only: CDP port, smoke harness, devq and dev sweeper are not ported; Pebrel's own checks replace them |

## Other findings

- **Electron import:** `ceteris/electron_import.rs` does not carry `behavior.mainAgent`, `behavior.userName`, `agents.folderDefaults`, `ai.tabTitles`, `ai.nextPrompt`, `extensions.colonCommands` or `autoStart` into GPUI settings.
- **Stale notes:**
  - `progress/sessions.md` says the shelf grey box, the Coordinator exemption and greyed tabs of other windows are missing; all three are done.
  - `progress/sidebar.md` says folder drop and tabs of other windows are missing; both are done.
  - `progress/agents-c.md` says the folder defaults row is not placed and `Role::Fintuner` is missing; both exist.
  - `progress/tabsmcp.md` says Elicitation events are missing; they are in `CLAUDE_EVENTS`.
  - `progress/settings.md` and pebrel-map 7.1 call the update check removed; Ceteris has its own (`update_check.rs`).
- **Stale strings:**
  - The reading search tooltip says Ctrl+Shift+H, but Ctrl+F is the bound key.
  - `gpui_shell/workspace/ceteris_viewer.rs` still says PDFs open in the system viewer.
  - `gpui_shell/settings_pane/about.rs` line 76 says there is no update feed.

## Packages of missing work (about a day each)

Items marked "remote" depend on w4-remote or w4-link and should wait for them.

1. **Tab strip and tab menu:**
   - Tab menu: Copy initial path, Copy PID, Show in Explorer, focus mode window.
   - Active tab triangle.
   - Greyed tabs of other windows in the top strip.
   - Right click Clear and Search in the terminal, and an underline cursor on ended sessions.
   - Split layout picker 1/2/3/4, and double click on a divider to reset it.
   - (tab-bar, term-core, split-panes)
2. **Windows and tray:**
   - "Window N" numbering, also in the title.
   - Tray menu: New window, Close all windows, running sessions, Settings, and the session count tooltip.
   - App name and channel label in the title with tabs on top.
   - cwd drift warning icon (ADR-008).
   - (multi-window, tray-lifecycle, window-chrome, shell-hooks-cwd)
3. **Restore and reload:**
   - A `restore` shelf reason, so custom command, SSH and Admin Shell tabs wait in the shelf.
   - Reopen bundled tabs after a data bundle import.
   - Full reload: warn about agents run by hand in shell tabs, restore roles, add a button to the first continued tab.
   - (session-restore, data-bundle, agent-full-reload)
4. **First run and quick launch:**
   - Main agent first in quick launch; the card preselects the most opened agent.
   - Quick launch tip waits for the extension card and also shows with tabs on top; show the extension card again after an update.
   - Fintuner setup from the tour and the Role flow.
   - Tour spotlight, animated cursor and clipboard fallback.
   - Import the missing Electron keys listed under Other findings.
   - (ghost-tab, main-agent, extension-setup-card, fintuner-shortcut, coordinator-tour, electron import)
5. **File tree polish:**
   - Shape loader while folders load.
   - New file on empty space; Pin to top from the header.
   - Open in File Explorer on the header, pin blocks and empty space.
   - File tree as a bottom card like Electron.
   - Pebbles: drag to reorder, width fits the name.
   - (file-tree, file-tree-new-file, file-tree-pins, file-tree-explorer, sidebar-bottom-panel, folder-blocks)
6. **Viewer:**
   - "Use an empty pane" placement; a file opened with no terminal shows over the new tab page.
   - OnePage bold and italic colours, inline code pills, grid tables, quote bar.
   - Julia, Fortran and GAMS highlighting.
   - Fix the stale PDF error text.
   - (viewer-shell, markdown-view, code-files)
7. **Agent answers and AI notices:**
   - Show last answer from the transcript, as `last-answer.md` in the viewer, with while-working text.
   - Recommended OpenRouter models with prices.
   - Voice cards with examples and a sample send, plus a model row.
   - Bell button beside the model buttons, and a test notification.
   - (show-last-answer, next-prompt, cute-notify, done-notify)
8. **Updates and channels:**
   - Update and agent checks only on stable.
   - Settings dot, Download and Details buttons, Check now; hide the notice while Settings is open.
   - About: update status and Download link.
   - Per channel exe and installer names.
   - Remote: per channel Link port and tmux socket.
   - (ceteris-update-check, agent-updates, release-channels, data-folder-info)
9. **Look and fonts:**
   - Replace the remaining 6 px radii and 12 px dialogs.
   - MD3 dialog and menu motion, settings page fade.
   - Recommended font group with missing fonts marked.
   - Live Windows accent for the Accent theme.
   - Shape loader in the file tree, if package 5 has not done it.
   - (md3-look, fonts-zoom, legado-live, shape-loader)
10. **System integration and safety:**
    - Settings row for the Explorer menu with live status, and where the folder opens.
    - Restrict link opening to http(s) in the terminal and answer reader.
    - The Windows 11 modern menu entry needs a COM DLL and is larger than a day; it can be its own package.
    - (explorer-menu, security-shell)

**Waiting on remote:**
- Local / Remote segment (folder-list).
- Remote PDFs (pdf-viewer).
- SSH model button (model-effort).
- SSH profiles in the settings archive.
- `guides` folder shipped for remote-setup-guide (local-marketplace).
- Remaining shape loader uses.

**Decisions already made:**
- Formula plugins replaced by Pebrel math.
- dev-tooling skipped.
- Tab control through the runtime API instead of the named pipe.
- UI zoom replaced by UI font size.
- Ceteris settings on one page.
