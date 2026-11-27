# Pebrel code map for the Ceteris GPUI port

Source: Pebrel at commit cda74a8, copied to `gpui/` (all paths below are relative to `gpui/` unless they start with `docs/`). Pebrel was called Nebula until version 1.6, so `nebula` survives in many identifiers, comments, actions, CSS-like selectors and legacy aliases. The Cargo package of the app is `pebrel` (bin `pebrel`, console bin `pebrel-cli`); the hook helper is package `pebrel_hook`, bin `pebrel-hook`.

Size: about 410k lines of Rust. `pebrel_app` alone is 958 files and 372k lines. Do not read it end to end; use this map plus `grep`.

Comments are mostly Simplified Chinese. Module doc comments (`//!`) at the top of each file are reliable one-line summaries; `grep -m3 "^//!" <file>` is the fastest way to learn what a file owns.

---

## 1. Feature list

W = relevant on Windows. L/M = Linux or macOS only. "Legacy" means the old winit/glutin renderer behind the `legacy-shell` feature, which the product does not build.

### Workspace, tabs, panes

| Feature | Module | W |
|---|---|---|
| Vertical sidebar tabs or top tabs (setting `tabs_position`) | `pebrel_app/src/gpui_shell/workspace/sidebar.rs`, `workspace/top_tabs.rs`, shared data in `workspace/tab_presentation.rs` | W |
| Tab rename inline, tab colour, tab context menu (duplicate, export as workspace, AI fork, retry, copy cwd, move, split) | `workspace/rename.rs`, `workspace/tab_menu.rs`, `workspace/tab_duplication.rs` | W |
| Tab drag reorder, drag a tab to another window, dock a tab into a split | `workspace/tab_drag.rs`, `workspace/windowing.rs` (cross window transfer) | W |
| Split panes (right/down), drag dividers, zoom pane, directional focus, close by drag | `pebrel_split/src/lib.rs` (tree, geometry, nav), `workspace.rs` (SplitDrag, pane lifecycle contract in module doc), `workspace/pane_header.rs` | W |
| Pane header with sidebar mode grip, pull a pane out into its own tab | `workspace/pane_header.rs`, `workspace/pane_header/sidebar.rs` | W |
| Broadcast input to all panes of a tab | `gpui_shell/terminal/view/broadcast.rs` | W |
| Multiple windows, new window, window registry with MRU routing | `workspace/windowing.rs` (WindowRegistry), `workspace/windowing/startup.rs` | W |
| Startup window geometry and directory launch size restore | `workspace/windowing/startup_geometry.rs` | W |
| Quick terminal (Quake style global hotkey window) | `workspace/quick_terminal.rs`, `workspace/windowing/quick_window.rs`, `platform/global_shortcut.rs`, `platform/quick_window.rs` | W |
| Close window keeps sessions alive (hidden HWND), tray icon, tray agent list | `workspace/residency.rs`, `src/tray.rs`, `platform/tray_native.rs` | W |
| Session save and restore of windows/tabs/splits, crash snapshot | `src/session.rs` (schema v4), `workspace/session_persistence.rs`, `workspace/session_recovery.rs`, `gpui_shell/session_restore.rs` | W |
| AI conversation resume on restore (claude/codex/opencode/... resume flags) | `src/session.rs` (LaunchSession), `workspace/agents.rs` (`restored_agent_command`), `src/ai_sessions.rs` | W |
| Layout recipes (named saved layouts) | `workspace/recipes/mod.rs`, `workspace/recipes/store.rs` | W |
| Command palette (Ctrl+Shift+P), shell picker/launcher (Ctrl+K), Quick Jump (tabs, panes, folders, SSH, agents) | `workspace/palette.rs`, `workspace/quick_jump.rs`, `workspace/launcher_menu.rs`, `workspace/shell_picker.rs`, shared catalog `display/command_palette.rs` | W |
| Saved commands manager (right overlay, groups, batch delete, built in recipes) | `workspace/command_manager.rs` (+ `command_manager/`), store `src/saved_commands.rs` | W |
| Frecency directory history | `src/directory_history.rs` | W |
| Windowing behaviour (new window vs new tab on second launch), single instance handover | `src/mux.rs`, `src/runtime_api.rs` (`try_open_*_existing`), `gpui_shell/mod.rs::run_shell` | W |
| Elevated (admin) instance handover | `platform/elevation/`, `workspace/windowing/elevated_launch.rs` | W |
| Launch at login, silent start | `platform/startup/` (`login.rs`) | W |
| Windows taskbar progress from OSC 9;4, taskbar icon, jump list identity | `src/taskbar.rs`, `src/app_icon/windows/` | W |
| App icon variants (dark, light, titanium) | `src/app_icon.rs`, `pebrel_app/windows/*.ico` | W |

### Terminal

| Feature | Module | W |
|---|---|---|
| VT emulation, grid, scrollback, selection, search, vi mode | `pebrel_terminal/src/term/`, `grid/`, `selection.rs`, `term/search.rs`, `vi_mode.rs` | W |
| ConPTY with bundled conpty.dll + OpenConsole.exe (falls back to inbox ConPTY) | `pebrel_terminal/src/tty/windows/conpty.rs`, `scripts/prepare-windows-runtime.ps1` | W |
| GPU grid painting, ligatures, box drawing, cursor painter, cursor motion animation | `gpui_shell/terminal/element.rs`, `terminal/ligatures.rs`, `pebrel_terminal/src/render/boxdraw.rs`, `terminal/cursor_painter.rs`, `terminal/cursor_motion.rs` | W |
| Key encoding, Win32 input mode records, IME | `gpui_shell/terminal/keymap.rs`, `terminal/keymap/win32.rs`, `terminal/view.rs` (EntityInputHandler) | W |
| Mouse reporting, application mouse, click to move caret in PowerShell | `terminal/mouse_protocol.rs`, `terminal/view/application_mouse.rs`, `terminal/view/shell_pointer.rs` | W |
| Hyperlinks (OSC 8, detected URLs and paths), file links open in app | `terminal/osc_links.rs`, `terminal/link_underline.rs`, `src/file_uri.rs`, `display/hint.rs` | W |
| Inline images: OSC 1337, Kitty graphics (RGB/RGBA), Sixel | `pebrel_terminal/src/inline_image.rs`, `kitty_graphics.rs`, `sixel.rs`, `gpui_shell/terminal/inline_image.rs` | W |
| Inline math in terminal output, molecules (SMILES) | `terminal/math_overlay.rs`, `display/terminal_math.rs`, `terminal/molecule_overlay.rs`, `src/chemistry.rs` | W |
| Native result views for command output (JSON, diff, table, markdown, code, fold) | `terminal/native_results/`, `src/native_result_model.rs`, `src/command_lenses.rs`, `pebrel_terminal/src/inline_content.rs` | W |
| Reading mode / output hover (copy a command's output block) | `terminal/reading.rs`, `terminal/view/reading.rs`, `terminal/view/reading/output_hover.rs` | W |
| Shell integration (prompt, OSC 133 marks, cwd OSC 7, Powerline prompt) for pwsh, bash, zsh, fish, cmd | `pebrel_app/res/shell/`, `platform/shell_integration.rs`, `pebrel_terminal/src/osc_cwd.rs`, `pebrel_terminal/src/tty/windows/powershell_launch.rs`, `cmd_prompt.rs` | W |
| Completion (Git, npm scripts, SSH aliases, WSL distros, files, history; inline/list/hybrid) | `pebrel-completions/`, `src/completion.rs`, `src/completion_context/`, `src/git_completion/`, `display/suggest_engine.rs`, `terminal/view/completion.rs`, `terminal/suggest.rs` | W |
| Clipboard paste confirm for multiline, PSReadLine native paste | `terminal/view/native_clipboard.rs`, `terminal/confirmation.rs` | W |
| Clipboard image paste saves PNG and inserts the path | `terminal/view/image_paste.rs` | W |
| Drag and drop files into a pane (path insert, SSH upload) | `terminal/view/path_drop.rs`, `terminal/view/path_drop/ssh_upload.rs` | W |
| Character art fitting, terminal shader effects (cursor trails etc.) | `terminal/character_art.rs`, `terminal/effects.rs`, `assets/terminal-effects/` | W |
| Shell detection (pwsh, PowerShell, cmd, Git Bash, WSL distros, Nu, Niu), terminal profiles importer | `src/shell_detect.rs`, `src/terminal_profiles.rs`, `src/profile_launch.rs`, `workspace/shell_launch.rs` | W |
| WSL panes (cwd mapping, guest shell probe, WSLENV pass through) | `src/shell_detect.rs`, `platform/wsl_guest_shell.rs`, `platform/wsl_hooks.rs`, `src/agent_env.rs` | W |
| Serial port panes (`serial:` destination) | `src/serial_session.rs`, `platform/serial_port.rs` | W |
| ZMODEM detect and cancel | `pebrel_terminal/src/zmodem.rs` | W |
| Bell, notifications per pane, OSC 9 notifications | `terminal/view/notifications.rs`, `src/notify.rs`, `platform/notifications.rs` | W |
| Recent command output archive per pane | `src/recent_output.rs` | W |
| Error auto recovery assistant (asks an LLM after a failed command) | `src/ai_assistant.rs` | W |
| Program status OSC 7501 (progress/status badges reported by programs) | `pebrel_terminal/src/program_status.rs`, `terminal/view/program_status.rs` | W |

### AI agents

| Feature | Module | W |
|---|---|---|
| Agent identity and logos for 15+ CLIs (claude, codex, opencode, pi, omp, kimi, copilot, grok, cursor, qoder, codebuddy, qwen, droid, antigravity, gemini...) | `src/ai_agents.rs`, `src/agent_detection/`, `workspace/logos.rs`, `extra/logo/ai_*` | W |
| Hook bridge: CLIs call `pebrel-hook`, which forwards to the app over a named pipe | `pebrel_hook/src/main.rs`, `src/ai_hook/windows.rs` | W |
| Automatic hook installation and self heal in agent config files, plus the `pebrel-runtime` skill | `src/ai_hook/installation.rs`, `ai_hook/local/*.rs`, `ai_hook/local/config_guard.rs`, `ai_hook/local/runtime_skills.rs` | W |
| Per pane agent lifecycle state machine (working, needs attention, done, failed) with screen fallback | `src/ai_hook/lifecycle.rs`, `ai_hook/ordering.rs`, `terminal/view/agent_activity.rs`, `workspace/terminal_activity.rs` | W |
| Tab badges and spinners, tray agent list, toasts and Windows toasts with "go to pane" | `workspace/sidebar.rs`, `workspace/top_tabs.rs`, `workspace/agents.rs`, `gpui_shell/toast.rs`, `src/notify.rs` | W |
| Approval/choice notification with inline choice buttons (reply to a permission prompt from a toast) | `gpui_shell/toast.rs` (`confirmation_for_pane`, `reply_to_choice`), `terminal/confirmation.rs` | W |
| Answer reader (captured final answer of Claude Code/Codex rendered as Markdown with math) | `src/assistant_answer.rs`, `assistant_answer/document.rs`, `gpui_shell/terminal/answer_reader.rs` | W |
| Send terminal or document selection to an agent pane as quote/comment | `workspace/send_to_chat.rs` | W |
| Prompt prediction (next message suggestion in agent input, via a configured provider) | `src/prompt_suggestions.rs`, `pebrel_app/res/prompt-suggestions/`, `terminal/view/editor.rs` | W |
| AI session index (session ids for resume), AI fork from tab menu | `src/ai_sessions.rs`, `platform/ai_session_identity.rs`, `workspace/tab_menu.rs` | W |
| Codex identity probe helper process | `platform/ai_session_identity/` | W |
| Remote (SSH) hook install and private OSC channel back through the PTY | `src/ai_hook/remote.rs`, `src/ssh_session/integration.rs`, `pebrel_app/res/hooks/remote_*.py`, `pebrel_terminal/src/osc_cwd.rs` | W |
| Providers (OpenAI, OpenRouter, Qwen, Zhipu, custom; keys in Credential Manager) | `src/ai_providers.rs`, `settings_pane/providers.rs`, `src/provider_test.rs` | W |
| Agent delegation: one agent starts another via Runtime API and gets a callback when it finishes; Git worktree per task | `src/runtime_api/orchestrate.rs`, `runtime_api/agent_api.rs`, `src/git_worktree.rs`, `workspace/windowing.rs` (`dispatch_ready_delegation_callbacks`) | W |

### Files, documents, VCS

| Feature | Module | W |
|---|---|---|
| Right side drawer with Files tree, Git/SVN panel and active document details (outline/info) | `workspace/details_panel.rs`, `workspace/file_tree.rs`, `workspace/vcs_panel.rs`, shared model `display/side_panel/mod.rs` | W |
| File tree: search, path bar, sticky folders, context menu (open, reveal, delete to Recycle Bin, open terminal here, WSL paths) | `workspace/file_tree.rs`, `file_tree/path_bar.rs`, `file_tree/sticky.rs`, `display/file_operations.rs` | W |
| File hover preview thumbnails (images and PDF first page via WinRT `Windows.Data.Pdf`) | `gpui_shell/file_preview.rs`, `platform/file_preview.rs` | W |
| Image tab (zoom/pan) | `gpui_shell/doc_tabs.rs` (`ImageTabView`), `display/image_viewer.rs` | W |
| Markdown tab: editable live Markdown with outline, math, images, reader focus mode | `gpui_shell/file_editor/` (`TextFileView`), aliased as `doc_tabs::DocTabView` | W |
| Code/text tab with tree-sitter highlighting and editing; merge conflict editor | `gpui_shell/code_tab.rs`, `gpui_shell/file_editor/` | W |
| Native math typesetting (LaTeX subset) without WebView | `src/math/`, `gpui_shell/math_view.rs`, `gpui_shell/scientific_render.rs` | W |
| Git panel: changes, stage, commit, discard, branches, history graph, conflicts, avatars | `workspace/vcs_panel.rs` (+ `vcs_panel/`), `src/svn_status.rs` | W |
| SFTP remote file browser following the SSH pane cwd, uploads/downloads with progress | `workspace/remote_files.rs` (+ `remote_files/`), `src/ssh_sftp.rs` | W |
| Remote documents opened over SFTP (streamed previews) | `doc_tabs.rs`, `ssh_sftp/document`, `workspace/documents.rs::open_remote_document` | W |

### SSH and network

| Feature | Module | W |
|---|---|---|
| Native SSH (russh), host library, SSH config aliases, jump hosts, proxies, agent auth, keyboard interactive, host key verification, reconnect, tmux resume | `src/ssh_session.rs`, `ssh_session/`, `src/ssh_profiles.rs`, `src/ssh_proxy.rs`, `src/ssh_prompt.rs`, `src/ssh_credentials.rs`, `platform/ssh_agent.rs`, `workspace/ssh_dialog.rs`, `workspace/ssh_reconnect.rs`, `gpui_shell/ssh_settings.rs` | W |
| Terminal proxy env (HTTP/SOCKS) for new terminals | `gpui_shell/network_settings.rs`, `src/update_proxy.rs`, `display/network_proxy_model.rs` | W |

### Appearance and settings

| Feature | Module | W |
|---|---|---|
| Settings page (13 sections, searchable, reset markers) | `gpui_shell/settings_pane.rs` + `settings_pane/` | W |
| Built in themes, follow system theme, custom theme editor, theme packages, community catalog | `pebrel_settings/src/themes.rs`, `custom_theme.rs`, `gpui_shell/theme.rs`, `theme/custom.rs`, `src/theme_library/`, `settings_pane/theme_*.rs` | W |
| Theme transition animation | `gpui_shell/theme/transition.rs` | W |
| Backgrounds: image, video (Media Foundation), GIF, WGSL/GLSL shader; opacity, blur | `gpui_shell/wallpaper.rs` + `wallpaper/`, `platform/background_media/`, `platform/video_underlay/` | W |
| Mica/Acrylic window material on Windows 11 | `platform/acrylic.rs`, `platform/window_material.rs` | W |
| Fonts: picker, private font import, CJK font, bundled Maple symbol font | `settings_pane/font_picker.rs`, `src/font_install.rs`, `gpui_shell/font_loading.rs`, `assets/fonts/` | W |
| 11 UI languages | `pebrel_app/i18n/*.json`, `src/i18n/`, `pebrel_settings/src/language.rs` | W |
| Keymap editor (remap/disable shortcuts) | `settings_pane/keymap.rs`, `workspace/keyboard_bindings.rs`, `src/config/bindings.rs` | W |
| Lua (Luau) configuration with live reload, legacy TOML | `src/config/` (`source.rs`, `lua/`), `src/luau.rs`, `docs/lua-configuration.md` | W |
| Plugins (Luau, install from folder, can ship themes) | `src/plugins/`, `settings_pane/plugins*.rs` | W |
| Notification duration, in-app toast stack | `gpui_shell/toast.rs`, `pebrel_settings/src/notifications.rs` | W |

### Data, sync, mobile, automation

| Feature | Module | W |
|---|---|---|
| Encrypted local backups (.nbk) of the data dir | `src/encrypted_backup.rs`, `settings_pane/backup.rs` | W |
| Remote backup upload to WebDAV or S3 (SigV4) | `src/backup_remote.rs` | W |
| WebDAV config sync with end to end encryption (Argon2id + AES-GCM) | `src/sync.rs` | W |
| Runtime Control API (loopback JSON Lines, CLI `pebrel tab/pane/agent ...`) | `src/runtime_api.rs` + `runtime_api/`, `docs/runtime-control-api.md`, `docs/runtime-api-v1.schema.json`, `src/console_main.rs` | W |
| Phone connection: pair an Android app by QR, LAN mode or self hosted relay | `mobile/link/` crate, `src/mobile_connection.rs`, `runtime_api/mobile_bridge.rs`, `runtime_api/mobile_screen.rs`, `settings_pane/mobile*.rs`, `mobile/android/`, `mobile/relay*/` | W (desktop side) |
| Auto update check and self install from GitHub Releases | `src/update_check.rs`, `src/update_download.rs`, `platform/update_installation.rs`, `workspace/update_dialog.rs` | W |
| Resource monitor (CPU/memory snapshots) | `src/resource_monitor/` | W |
| Sponsor page in About | `settings_pane/sponsor.rs`, `settings_pane/about.rs` | W |
| Linux portal shortcuts, StatusNotifier tray, desktop files | `platform/global_shortcut.rs`, `src/tray.rs`, `packaging/linux/` | L |
| macOS AVPlayer video background, NSToolbar, bundle updater | `platform/video_underlay`, `src/macos/`, `update_download/handoff/macos.rs` | M |
| Component acceptance lab (not shipped) | `pebrel_gpui/` | no |

---

## 2. Architecture

### 2.1 Crates and process model

```
pebrel_app (package "pebrel")       application: GPUI shell, domain adapters, platform
  -> pebrel_terminal                VT core, grid, ConPTY/PTY, event loop (Alacritty lineage, vte 0.15)
  -> pebrel_settings                runtime settings model, themes, languages, data paths (zero deps)
  -> pebrel_split                   split tree geometry and navigation (zero deps)
  -> pebrel_config(_derive)         TOML/Lua config structs and derive macros
  -> pebrel-completions             completion matching
  -> mobile/link                    Noise pairing, relay client and server
pebrel_hook (bin pebrel-hook)       tiny std only helper invoked by agent CLIs
pebrel_gpui                         component lab, never a product dependency
```

Direction is enforced by `architecture/dependencies.toml` and `scripts/check_architecture.py`. Core crates must not depend on the app or on renderer packages.

Processes at runtime on Windows:

1. `pebrel.exe` (GUI subsystem). One resident process owns all windows and all PTYs. A second launch hands over to it through the Runtime API (`runtime.port`) or the legacy mux (`mux.port`) and exits; `--new-instance` starts an isolated private instance.
2. One `OpenConsole.exe` per pane (bundled ConPTY host), plus the shell and its children.
3. `pebrel-hook.exe`, spawned by agent CLIs for each hook event; it writes one message to the app's named pipe and exits within 2 s.
4. `pebrel-cli.exe` (console subsystem) for `pebrel pane list` style commands; talks to the Runtime API over loopback TCP.
5. Optional helpers: Codex identity probe process, elevated (admin) instance with its own handover pipe.

### 2.2 Startup path

`src/main.rs` parses CLI (`src/cli.rs`), runs data migration (`pebrel_settings::migrate_legacy_data`), then calls `gpui_shell::run_shell` (`pebrel_app/src/gpui_shell/mod.rs`). `run_shell`:

1. Loads the Luau/TOML config snapshot (`config::source::initialize`).
2. Resolves elevated launch handover, scheduled update install, session end monitor.
3. Wires cross thread producers into one `std::sync::mpsc` channel of `GpuiShellEvent` (tray, notification clicks and choices, mux attach, Runtime API commands, update available, SSH prompts, open directories, elevated launch).
4. Starts `RuntimeServer::spawn_callback` (loopback control plane), tray, update check thread, AI config guard.
5. `gpui_platform::application().with_assets(NebulaAssets).run(...)`: inside, `ai_hook::spawn_gpui_server()` creates the named pipe, `init(cx)` registers fonts, `gpui_component::init`, `file_editor::init`, `math_view::register`, `http::register`, builds the global `config::Settings`, applies theme, then `terminal::init`, `workspace::init` (keybindings), `toast::init`; finally `workspace::windowing::open_initial_window`.

Module selection trick: `main.rs` compiles `product_ui/mod.rs` as the `display` module and `product_input.rs` as `input` when `legacy-shell` is off. `product_ui/mod.rs` re-exports chosen files of `src/display/` by `#[path]` (command palette catalog, side panel model, image viewer geometry, keymap, hint, terminal colour, terminal math, ...). So `crate::display::X` in GPUI code is shared model code, not the legacy renderer. `display/mod.rs` (10k lines), `display/settings.rs`, `event.rs`, `window_context.rs`, `renderer/`, `input/` are legacy only.

### 2.3 GPUI shell structure (`pebrel_app/src/gpui_shell/`)

- `mod.rs`: `run_shell`, `init`, native window show/hide (`SW_HIDE` for residency), window icon. Defines `println!`/`eprintln!` as compile errors inside the shell; use `try_write_stderr` or `log`.
- `config.rs`: the GPUI global `Settings` (fonts, colours, language and flags derived from `RuntimeSettings` + TOML/Lua), accessor helpers such as `ctrl_wheel_font_zoom(cx)`, `ui_language(cx)`.
- `workspace.rs` + `workspace/` (38k lines): `NebulaWorkspace` is the root view of each window.
  - `WorkspaceTab` enum: `Terminal { panes, tree: SplitTree<u64>, focused, zoomed, broadcast }`, `Settings`, `Image`, `Document` (`TextFileView`), `Code` (`CodeTabView`). `tab_meta: Vec<TabMeta>` is index aligned with `tabs`; only `insert_tab_at` / `remove_tab_at` / `move_tab` may change either.
  - `TerminalPane { id, view: Entity<TerminalView>, ... }`. Pane ids are unique per process and equal `PEBREL_PANE_ID`.
  - `render.rs` composes: title bar (`window_titlebar.rs`), left sidebar slot (`sidebar.rs`) or top tabs (`top_tabs.rs`), the pane card area (split tree rendering, `pane_header.rs`), the right drawer (`details_panel.rs::render_side_panel_slot` choosing `file_tree`, `remote_files` or `vcs_panel`), then overlays: command palette, command manager, the single root rendered context menus (`file_tree_menu`, `tab_menu`, `launcher_menu`, `selection_context_menu`), dialog layer (`Root::render_dialog_layer`), toast layer.
  - `windowing.rs`: `WindowRegistry` global, opening windows, cross window tab transfer, `GpuiShellEvent` pump (`dispatch_runtime`, `dispatch_ai_events`), runtime snapshot publishing, quit.
  - `agents.rs`: AI hook pump (75 ms poll of the pipe channel, batches of 64), 1 Hz screen watchdog over all panes, hook to pane routing.
  - Other: `documents.rs` (file routing and dirty file guards), `file_tree.rs`, `remote_files.rs`, `vcs_panel.rs`, `command_manager.rs`, `palette.rs`, `quick_jump.rs`, `send_to_chat.rs`, `residency.rs`, `session_persistence.rs`, `shell_launch.rs`, `ssh_dialog.rs`, `tab_*`, `update_dialog.rs`, `keyboard_bindings.rs`, `key_actions.rs`.
- `terminal/`: `mod.rs` (boundary: no pebrel_terminal types outside, no GPUI types inside the core), `session.rs` (spawn local/SSH/serial sessions), `session_pump.rs` + `event_mailbox.rs` (event delivery), `view.rs` + `view/` (TerminalView: input, IME, pointer, completion, agent activity, startup, runtime commands), `element.rs` (custom GPUI Element painting the grid), `keymap.rs`, `native_results/`, `answer_reader.rs`, `inline_image.rs`, `math_overlay.rs`, `confirmation.rs`, `osc_links.rs`, `effects.rs`.
- Doc tabs: `doc_tabs.rs` (`ImageTabView`, `openable_in_app`, re-export `DocTabView = file_editor::TextFileView`), `code_tab.rs` (`viewable_file` by tree-sitter language), `file_editor/` (42 files: live Markdown editing, source mode, outline, images, link actions, edit history, details), `math_view.rs` (formula rasterizer hook for gpui-component `TextView`), `scientific_render.rs`, `molecule_view.rs`, `file_preview.rs`.
- Settings: `settings_pane.rs` (state, `persist`, `toggle`, `switch_row`, `setting_override`), `settings_pane/navigation.rs` (13 stable section ids, search terms, nav groups), one file per section (`appearance*.rs`, `agents.rs`, `providers.rs`, `backup.rs`, `mobile.rs`, `plugins*.rs`, `keymap.rs`, `notifications.rs`, `about.rs`, ...), `setting_help.rs`, `design.rs` (row layout), `segmented.rs`.
- Theming: `theme.rs` (maps `ThemeName`/custom theme to gpui-component `Theme`, `PaneCardStyle`, document colours), `theme/custom.rs`, `theme/syntax.rs`, `theme/transition.rs`, `background_color.rs`, `wallpaper/`.
- Widgets and motion: `widgets.rs` (`NebulaSwitch`, `toolbar_button`, `settings_button`, ...), `widgets/switch.rs`, `widgets/segmented.rs`, `motion.rs` (shell local `ease` + `FocusUnderline`), `copy_feedback.rs` (shared copy tick contract), `toast.rs`, `prelude.rs`.
- UI component library: pinned forks of `gpui` 0.2.2 (Zed v1.16.1) and `gpui-component` 0.5.2 from `github.com/Kuddev/zed` and `github.com/Kuddev/gpui-component` (see root `Cargo.toml` `[patch]`). Menus are `gpui_component::menu::PopupMenu`, dialogs `window.open_dialog`, inputs `InputState`.

### 2.4 Threading and async

- GPUI foreground (main thread): all views and entities. Long work goes to `cx.background_executor().spawn(...)` and results come back via `cx.spawn(async move |this, cx| ... this.update(cx, ...))`. Rule from `pebrel_app/AGENTS.md`: every async task has an owner (store the `Task` in the view or `.detach()` with a weak handle), stale results must not overwrite newer state, render never blocks on disk, network, child process or long lock.
- PTY I/O: one std thread per pane named "PTY reader" (`pebrel_terminal/src/event_loop.rs::EventLoop::spawn`, line 764), using `polling::Poller` over the ConPTY pipes; writes and resizes arrive over an mpsc channel (`Notifier` / `EventLoopSender`). The `Term` sits in `Arc<FairMutex<Term<EventProxy>>>`.
- Terminal events: the reader thread sends `Event::Wakeup` etc. through `EventProxy` (`gpui_shell/terminal/session.rs`) into a coalescing futures channel (`terminal/event_mailbox.rs`); `terminal/session_pump.rs::attach` runs a foreground task that drains up to 128 events per batch and calls `TerminalView::process_event`, which `cx.notify()`s.
- Paint: `terminal/element.rs` locks `Term` once per paint, snapshots via `pebrel_terminal::render::RenderSnapshot`, unlocks, then shapes and paints.
- Tokio: no global runtime. Lazy multi thread runtime for SSH (`ssh_session.rs::runtime()`, 2 to 4 workers, thread name `nebula-ssh`), one for mobile (`mobile_connection.rs:105`), current thread runtimes for one shot SSH/SFTP work and global shortcuts.
- Dedicated std threads: hook pipe server (`pebrel-ai-pipe`), Runtime API server, tray, update check, directory history writer, codex probe.
- Cross thread to UI: `GpuiShellEvent` channel drained in `workspace/windowing.rs` and `workspace/residency.rs`; AI hook events through a separate `mpsc::Receiver<AiHookEvent>` polled by `workspace/agents.rs`.

### 2.5 State and persistence (Windows)

Data dir: `%APPDATA%\Pebrel` (`pebrel_settings/src/paths.rs::settings_dir`), override with `PEBREL_CONFIG_DIR` (legacy alias `NEBULA_CONFIG_DIR`). App side helper `platform/dirs.rs::data_dir()`. At startup `migrate_legacy_data` copies `%APPDATA%\Nebula` into it and renames `nebula_*` files (table in `pebrel_settings/src/paths/migration.rs`). `pebrel_terminal/src/tty/windows/mod.rs:178` holds a private duplicate of the path logic (core cannot depend on settings).

| File (in data dir) | Format | Owner |
|---|---|---|
| `pebrel_settings.txt` | `key=value` lines, case insensitive keys, single authority for UI preferences | `pebrel_settings::RawSettings` / `RuntimeSettings`, writes via `persist_keys` (atomic) |
| `pebrel.luau` (or `.lua`, `.toml`, `.yml`) | user config: fonts, colours, keybindings, shell | `src/config/source.rs`, `src/config/lua/` |
| `session.json`, `session.crashed.json` | window/tab/split snapshot, schema v4 | `src/session.rs`, `workspace/session_persistence.rs` |
| `ai_sessions.json` | agent session index for resume | `src/ai_sessions.rs` |
| `ssh_profiles.json` | SSH host library | `src/ssh_profiles.rs` |
| `saved_commands.json`, `directory_history.json`, `command-output.json`, `pebrel_history*.jsonl` | user data | respective modules |
| `pebrel_providers.json`, `pebrel_assistant.txt`, `pebrel_sync.txt`, `pebrel_backup.txt`, `pebrel_theme.txt` | provider list, assistant, sync, backup, theme state | `ai_providers.rs`, `ai_assistant.rs`, `sync.rs`, `backup_remote.rs` |
| `themes/`, `plugins/`, `recipes/`, `fonts/`, `shell-integration/`, `agent-hooks/`, `agent-detection/`, `updates/`, `runtime/prompt-suggestions/` | directories | theme_library, plugins, recipes, font_install, shell integration, ai_hook |
| `runtime.port`, `mux.port` | `port token version` endpoint files (private ACL) | `runtime_api/server.rs`, `mux.rs` |
| `update_state.json` | update prompt state | `update_check.rs` |
| `pebrel_debug.log`, `pebrel-panic.log`, `ui_anchor.log` | logs | `src/logging.rs`, `src/panic.rs` |

Secrets (SSH passwords, provider keys, backup secrets) go to Windows Credential Manager under service `Pebrel` with targets `Pebrel/SSH/...`, `Pebrel/AI/...` (`platform/credentials.rs`). Registry: AppUserModelID under `HKCU\Software\Classes\AppUserModelId\com.pebrel.terminal` (`platform/notifications.rs`), login item (`platform/startup/login.rs`), installer keys.

Settings flow: settings page row → `SettingsPane::persist(&[(key, value)])` → `pebrel_settings::persist_keys` writes the file → `RuntimeSettings::load()` → new global `gpui_shell::config::Settings` (`cx.set_global`) → `SettingsPaneEvent::Changed` → `NebulaWorkspace::apply_runtime_settings` (`workspace.rs:1069`) and `TerminalView::apply_settings` (`terminal/view.rs:1165`). Anything reading `Settings` through `cx.observe_global::<Settings>` updates live.

### 2.6 Hook server and agent activity detection

1. Agent CLI config (written by Pebrel) calls `pebrel-hook <source> ...`. Payload comes on stdin (claude style sources, kimi, copilot, grok, cursor, antigravity, native codex hooks) or as the last argv (codex notify, opencode plugin, pi extension). Known sources are whitelisted in `pebrel_hook/src/main.rs::known_source`.
2. The helper only acts when `PEBREL_NOTIFY_PIPE` (alias `NEBULA_NOTIFY_PIPE`) is set, i.e. only inside Pebrel panes. It writes one envelope: header line `nebula-hook/1 source=<s> pane=<PEBREL_PANE_ID>[ codex_hooks=..| event=..]` then the raw JSON. Always exits 0 and answers response contracts for cursor and antigravity.
3. Server: `pebrel_app/src/ai_hook/windows.rs` creates `\\.\pipe\pebrel-notify-<pid>`, exports `PEBREL_NOTIFY_PIPE` and `PEBREL_HOOK_EXE` process wide before the first PTY, accept loop thread `pebrel-ai-pipe`, adds kernel client PID identity.
4. `ai_hook/protocol.rs::parse_envelope` + `payload.rs` + `native_events.rs` normalize to `AiHookEvent { kind: AiHookKind (SessionStart, PromptSubmit, ToolComplete, TurnDone, NeedsAttention, SessionEnd), outcome, attention, session id, pid, ... }` (`ai_hook/event.rs`). `ordering.rs` reorders and gates batches.
5. GPUI: `workspace/agents.rs::start_ai_hook_pump` → `windowing::dispatch_ai_events` routes by pane id (late events for closed panes are dropped) → `NebulaWorkspace::handle_ai_hook` → `TerminalView::handle_ai_hook` → per pane `ai_hook::lifecycle::AgentActivity::apply_hook`. Status drives `SidebarActivity` badges, toasts (`gpui_shell/toast.rs`), Windows toasts (`src/notify.rs`), tray agent list, Runtime API snapshot, delegation callbacks.
6. Screen fallback: the 1 Hz watchdog calls `TerminalView::refresh_agent_screen_state`, matching structured screen observations from `src/ai_agents.rs` (titles, prompts). Hooks are authoritative; screen evidence only fills capabilities a provider lacks (`AiHookCapabilities`).
7. SSH panes: `ssh_session/integration.rs` installs Python bridges remotely; remote hooks travel back as a private OSC inside the PTY stream carrying a random token (`PEBREL_REMOTE_HOOK_TOKEN`), recognized in `pebrel_terminal/src/osc_cwd.rs` and checked in `event_loop.rs:363`.
8. Installation (`ai_hook/installation.rs`, `ai_hook/local/*.rs`): edits `~/.claude/settings.json` hooks (claude style, also qoder/codebuddy/qwen/droid files), Codex `config.toml` notify chain plus `hooks.json`, kimi `config.toml`, opencode plugin JS, pi extension TS (`res/hooks/`), cursor, antigravity, and copies the `pebrel-runtime` skill to `~/.claude/skills/` and `~/.agents/skills/`. `config_guard.rs` watches and self heals these files while the app runs (controlled by the `ai_hooks` setting).

### 2.7 Terminal engine fed by ConPTY

- `pebrel_terminal/src/tty/windows/mod.rs` (`tty::new`) builds the command line (`command_line.rs`), environment block (`environment.rs`), PowerShell launch (`powershell_launch.rs`) and calls `conpty.rs`: loads `conpty.dll` + `OpenConsole.exe` from the `runtime/` dir next to the exe (or exe dir), else inbox `CreatePseudoConsole`; creates pipes (`blocking.rs`, `miow`, `piper`), `STARTUPINFOEXW` with `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`, child watcher (`child.rs`).
- `gpui_shell/terminal/session.rs::spawn` (line 301): `tty::new(&options, window_size, 0)` → `EventLoop::new(term, proxy, pty, drain_on_exit, record)` → `event_loop.spawn()`. Returns `TerminalSession { term, notifier, ... }`. SSH uses `spawn_ssh` (russh channel as the transport, same `Term<EventProxy>`), serial uses `spawn_serial`.
- The reader thread feeds bytes to `vte::ansi::Processor` into `Term`, and in parallel to the OSC sniffer `osc_cwd.rs` for sequences vte drops: OSC 7 and 9;9 (cwd), 133 A/B/C/D (prompt marks), 1337 SetUserVar and File (inline image), 9 and 9;4 (notification, progress), 7501 (program status), the remote hook OSC. Kitty graphics and Sixel are parsed in `kitty_graphics.rs` and `sixel.rs`. ZMODEM headers are detected and cancelled.
- Resize: `TerminalElement` prepaint computes grid size from pane bounds, view calls `set_layout`; resizes are coalesced (burst then settle) before `ResizePseudoConsole`.
- Per pane environment (`src/agent_env.rs::apply`): `TERM_PROGRAM=pebrel`, `TERM_PROGRAM_VERSION`, `PEBREL_PANE_ID`, `PEBREL_CLI`, `PEBREL_BIN_DIR` (prepended to `PATH`), `PEBREL_RUNTIME_ENDPOINT` for private instances, `WSLENV` entries, all mirrored as `NEBULA_*`.

### 2.8 Runtime Control API

Loopback TCP on `127.0.0.1:<random>` with a bearer token; endpoint written to `runtime.port` (private file). JSON Lines, versioned (`docs/runtime-api-v1.schema.json`). Methods include `runtime.snapshot`, `window.create/close/focus`, `tab.new/close/rename/move/focus/open/read`, `pane.split/close/zoom/resize/prompt/notify/paste/read/scroll/procs/send_key/run/exec`, agent list and delegation. Parsing: `runtime_api/command.rs`; transport: `runtime_api/server.rs`, `transport.rs`; CLI front end: `runtime_api/cli.rs` (`pebrel pane list`, `pebrel agent ...`); execution on the UI thread: `workspace/windowing.rs::dispatch_runtime` and `workspace/residency.rs`. The plugin host may call only methods allowed in `src/plugins/boundary.rs`.

---

## 3. Extension recipes

All paths under `pebrel_app/src/` unless noted. After each recipe: `cargo fmt`, the relevant `cargo test` filter, `python scripts/check_architecture.py` (from `gpui/`).

### 3.1 Add a setting and its UI row

Example to copy: `ctrl_wheel_font_zoom` (bool). Grep `ctrl_wheel_font_zoom` to see every touch point.

1. `pebrel_settings/src/lib.rs`: add the field to `RuntimeSettings` (line 1011) and parse it in `from_raw` (pattern: `ctrl_wheel_font_zoom: raw.bool_on("ctrl_wheel_font_zoom").unwrap_or(true)`, line 1232). WARNING: this file is exactly at the 2000 line hard limit. Before adding a field, move a cohesive block (for example its `#[cfg(test)] mod tests` or a parse helper family) into a new submodule in the same commit, or put enum types and parsing into a new module like `quick_terminal.rs` / `notifications.rs` and re-export it.
2. `pebrel_settings/src/config_defaults.rs::ui_value_kind`: add the key with its kind (Boolean/Number/String) so Luau defaults accept it.
3. `pebrel_settings/src/reset.rs`: add the key to the preference list reset by "restore defaults" (line 20 area) and a reset test.
4. Tests in `pebrel_settings` (default, all spellings, round trip). Run `cargo test -p pebrel-settings`.
5. `gpui_shell/config.rs`: add a field to `Settings` (line 46), copy it in `load_with_runtime` (line 278), add an accessor like `ctrl_wheel_font_zoom(cx)` (line 128).
6. UI row: in the section file (example `gpui_shell/settings_pane/appearance_advanced.rs:145`) add `self.switch_row("key", language.text(Message::...Label), language.text(Message::...Description), self.runtime.key, cx)`. Other row builders: `select_row`, `row`, `font_size_row` in `settings_pane.rs`; enums with few values use `segmented.rs`.
7. `gpui_shell/settings_pane.rs::setting_override` (line 797): add `"key" => flag!(key)` (or `pick!` for enums) so the reset marker works. Special side effects go in `toggle` (line 379). This file is at 1957/2000 lines.
8. Optional help text: `settings_pane/setting_help.rs::help` and the searchable key list (line ~170).
9. Strings in `pebrel_app/i18n/en-US.json` and `zh-CN.json` (see 3.9).
10. Consumer: read `crate::gpui_shell::config::key(cx)` where needed; for live effect on open terminals use `TerminalView::apply_settings` or `cx.observe_global::<Settings>`.
11. UI test: copy `settings_pane/tests.rs:451` (`ctrl_wheel_font_zoom_setting_is_searchable_and_has_a_visible_switch`), which finds the switch by debug selector `nebula-switch-<key>` and clicks it. Run `cargo test -p pebrel --bin pebrel --features gpui-test-support settings_pane::tests::`.

Settings core rule (`pebrel_settings/AGENTS.md`): each new setting defines default, range, serialization, legacy compatibility, reset, round trip test, and whether open sessions change immediately.

### 3.2 Add a side panel

The right drawer is one workspace owned panel with a header switch. Model: `display/side_panel/mod.rs::PanelView { Files, Git }` (line 49). Router: `gpui_shell/workspace/details_panel.rs::render_side_panel_slot` (line 323) matches `PanelView` and calls `render_file_tree` / `render_remote_files` / `render_git_tree`; header tabs in `render_details_header` in the same file. Example to copy: the Git panel (`workspace/vcs_panel.rs`, toggled by action `ToggleGitPanel`).

1. Add a variant to `PanelView` (shared model file, compiled into the product through `product_ui/mod.rs`).
2. New module `gpui_shell/workspace/<name>_panel.rs` with `impl NebulaWorkspace { pub(super) fn render_<name>_panel(&mut self, window, cx) -> AnyElement }`; keep panel state in a struct field on `NebulaWorkspace` (like `details_panel: DetailsPanelState`) or better in its own `Entity` to avoid growing `workspace.rs`.
3. Register `mod <name>_panel;` in `workspace.rs` module list, add the match arm in `render_side_panel_slot`, a header button in `render_details_header`, and a toggle action (3.7).
4. Title bar entry buttons live in `workspace/window_titlebar.rs` (use `title_bar_panel_controls()` from `workspace.rs` so the button blocks window drag).
5. Width, resize and open animation are already handled by `details_panel.rs` (`panel_width`, `closing_width`, resize handle).

A left side panel is the tab sidebar (`workspace/sidebar.rs`, `render_sidebar_slot`); adding a second left rail means editing `render.rs` where `render_sidebar_slot` is placed.

### 3.3 Add a doc tab or viewer type (for example a MuPDF PDF viewer)

Example to copy: `ImageTabView` in `gpui_shell/doc_tabs.rs` (async load task with generation counter, zoom/pan geometry, local and remote sources).

1. New module `gpui_shell/pdf_tab.rs` (or `pdf_tab/` with `mod.rs`, `render.rs`, `document.rs`): `pub struct PdfTabView { path, title, focus: FocusHandle, load_task: Option<Task<()>>, ... }`, `impl Render`, `impl Focusable`, `EventEmitter<PdfTabEvent>` if the workspace must react. Decode pages on `cx.background_executor()`, hand back `Arc<RenderImage>` and paint with `img()` or a `canvas` like the image tab. Register `pub mod pdf_tab;` in `gpui_shell/mod.rs`.
2. Native dependency: MuPDF is a new dependency and C library; per `docs/architecture.md` "New dependency/crate/long-lived service" needs a written rationale (note under `architecture/notes/pebrel_app/gpui_shell/doc_tabs/`). The license must be compatible (MuPDF is AGPL, matches Ceteris AGPL-3). Any `cfg(windows)` code goes under `platform/` (budget in `scripts/platform_cfg_budget.txt`).
3. `workspace.rs`: add `WorkspaceTab::Pdf { view: Entity<PdfTabView> }`. Then fix every exhaustive match; the compiler lists them, currently in `workspace/documents.rs`, `workspace/render.rs`, `workspace/tab_presentation.rs` (title, icon), `workspace/key_actions.rs`, `workspace/quick_jump.rs`, `workspace/residency.rs`, `workspace/runtime_tabs.rs`, `workspace/file_tree/path_bar.rs`, `workspace/keyboard_bindings/tests.rs`.
4. Routing: `workspace/documents.rs::open_document_path` (line ~170) decides image, markdown, code, else system handler. Add a `pdf_tab::viewable_file(&path)` branch before the system fallback and an `open_pdf_tab` that reuses an already open tab for the same path (copy `open_image_tab`, line 198). Also extend `doc_tabs::openable_in_app` so the file tree double click opens it in app.
5. Session: doc tabs are not persisted in `session.json` today (only terminal tabs). Keep that unless the product decides otherwise.
6. Thumbnails: `platform/file_preview.rs` already renders PDF first pages with WinRT `Windows.Data.Pdf`; a MuPDF path could replace it later, but do not run two PDF stacks in the same feature without a note.

### 3.4 Add a context menu item

Menus are built with `gpui_component::menu::PopupMenu::build` and rendered once at the workspace root (never with `ContextMenuExt`, see the doc comment at the top of `workspace/tab_menu.rs` explaining the shadow stacking bug).

- Tab menu: `workspace/tab_menu.rs::tab_popup_menu` (line 202). Copy an entry such as `.item(PopupMenuItem::new(language.text(Message::CommonDuplicateTab)).icon(IconName::Copy).on_click(...))`. The click closure gets a weak workspace handle; call a `NebulaWorkspace` method inside `workspace.update`.
- File tree menu: `workspace/file_tree.rs::file_tree_popup_menu` (opened by `open_file_tree_context_menu`, line 810).
- Terminal/document selection menu: `workspace/send_to_chat.rs` (`open_terminal_selection_context_menu`, line 122).
- Launcher menu: `workspace/launcher_menu.rs`. Saved command rows: `workspace/command_manager/rows.rs`.
- New root menu kinds need a state field on `NebulaWorkspace` plus a `render_*_context_menu` child in `render.rs` (see lines ~213 to 219 of `render.rs`).

### 3.5 Add a tab strip item

- Per tab row content (badge, icon, chip): data in `workspace/tab_presentation.rs` (`TabPresentation`, built by `tab_presentation()`), drawing in `workspace/sidebar.rs` (vertical) and `workspace/top_tabs.rs` (top). Both layouts must be updated; they share `TabPresentation`.
- Per tab persistent metadata: `TabMeta` in `tab_presentation.rs` (index aligned with `tabs`).
- Strip level button next to "+": sidebar header `sidebar_new_tab_control` (`sidebar.rs:12`) and top `top_new_tab_control` / `top_tab_action_slot` (`top_tabs.rs:85`). Production element constructors are shared with mouse tests; add the button through such a constructor and test its hitbox.
- Activity spinner and status glyphs: `SidebarActivity` from `terminal/view.rs`, frame clock fields `spinner_*` on `NebulaWorkspace`.

### 3.6 Add an animation

Two layers:

1. `src/motion.rs`: renderer independent `Easing` (Linear, EaseInQuad, EaseOutQuad, EaseInOutCubic, CssEase, CssStandard, LiquidToggle, SwiftOut), `MotionRole` (Enter 120 ms, Exit 90 ms, Relocate 140 ms, Fade 100 ms, Continuous) with `spec()`, `MotionPolicy` (Full, Reduced, Off), `Tween` and `MotionClock` for stateful window level animations (used in `workspace/windowing.rs`).
2. GPUI element animations: `element.with_animation(id, Animation::new(duration).with_easing(|t| crate::motion::Easing::CssStandard.sample(t)), |el, t| ...)`. Example to copy: `gpui_shell/widgets/switch.rs:116` (switch knob slide with an epoch in the element id so a new toggle restarts the animation and a `Cell` remembers the current position). Other examples: `gpui_shell/motion.rs::FocusUnderline` (search focus line, shell local `ease`), `workspace/sidebar.rs` and `top_tabs.rs` (fold/reveal), `theme/transition.rs`.

Rules: choose a `MotionRole` instead of inventing durations; respect the `tab_reveal_instant(cx)` style preference checks; continuous animations must stop requesting frames when offscreen (see `spinner_offscreen` in `workspace/agents.rs`).

### 3.7 Add a keyboard action

Example to copy: `ToggleGitPanel`.

1. `workspace.rs` `gpui::actions!(nebula_workspace, [...])` (line 116): add the action name.
2. `workspace/keyboard_bindings.rs::default_workspace_bindings`: `KeyBinding::new("ctrl-shift-x", MyAction, None)`. Use a key context (for example `PALETTE_KEY_CONTEXT`) if the key must not steal input from the terminal; Esc and plain keys must reach the PTY.
3. Mirror the combo in `STATIC_DEFAULT_COMBOS` (same file, test only) and update `workspace/keyboard_bindings/tests.rs`.
4. Handler: `workspace/render.rs` `.on_action(cx.listener(|this, _: &MyAction, window, cx| ...))` near line 160.
5. User remapping: add a variant to `crate::config::Action` (`src/config/bindings.rs:89`) and map it in `keyboard_bindings.rs::workspace_binding_in_context` (around `Action::ToggleGitPanel`); the keymap editor lists actions from `settings_pane/keymap.rs`.
6. Command palette entry (optional): `display/command_palette.rs::PaletteAction` plus its catalog row, handled in `workspace/palette.rs`.
7. Terminal scoped keys use context `KEY_CONTEXT = "NebulaTerminal"` in `gpui_shell/terminal/mod.rs`.

Product rule from Ceteris (`AGENTS.md` 3rd boundary): no keyboard shortcut to switch sessions; check before adding tab switching keys (Pebrel ships Ctrl+Tab and SelectTab1..9).

### 3.8 Add an IPC or hook message

Two IPC surfaces exist.

A. AI hook event (agent CLI to app). Example to copy: the `cursor` source.
1. `pebrel_hook/src/main.rs`: add the source to `known_source`, `payload_on_stdin` if stdin, `native_event` if it carries `--event`. Keep std only and exit 0.
2. `pebrel_app/src/ai_hook/protocol.rs` (`parse_envelope`) and `ai_hook/native_events.rs` / `payload.rs`: map the payload to `AiHookKind` and fields; capability table `capabilities_for` in `ai_hook/event.rs`.
3. If a new kind is needed: add it to `AiHookKind` (`ai_hook/event.rs:8`) and handle it in `ai_hook/lifecycle.rs::apply_hook`, then in `terminal/view/agent_activity.rs`.
4. Installer: `ai_hook/local/<agent>.rs` + `ai_hook/installation.rs`; config guard in `ai_hook/local/config_guard.rs`.
5. Tests in `ai_hook/tests.rs` and `ai_hook/native_tests.rs`; the helper has tests at the bottom of `pebrel_hook/src/main.rs`.

B. Runtime Control API method (CLI or agent to app). Example to copy: `pane.notify`.
1. `docs/runtime-api-v1.schema.json`: method name in the enum (line 82), request branch (line 451), params def (line 1874).
2. `runtime_api/command.rs`: parse in the method match (line 604) into `RuntimeCommand::Notify { ... }`, with validation.
3. Execute on the UI thread: `workspace/windowing.rs` (routing list near line 192 and line 747) and `workspace/residency.rs:526`.
4. CLI verb: `runtime_api/cli.rs` (`CliCommand::NotifyPane`, line 452).
5. Docs: `docs/runtime-control-api.md`; plugin exposure only through `plugins/boundary.rs` after review.
6. Tests: `runtime_api/tests.rs` (1990 lines, near the limit; add a new test file module).

C. Cross thread event into the shell: add a variant to `GpuiShellEvent` (`gpui_shell/mod.rs:74`) and handle it in `workspace/windowing.rs` (line ~808) and `workspace/residency.rs` (line ~135).

### 3.9 Add a localized string

Languages: en-US, zh-CN, zh-TW, fr-FR, de-DE, es-ES, pt-BR, it-IT, ru-RU, ja-JP, ko-KR (`pebrel_app/i18n/*.json`, registry `pebrel_settings/src/language.rs`). en-US and zh-CN must be complete and aligned; others may be partial and fall back to English.

1. Add a nested key to `pebrel_app/i18n/en-US.json` and the same key to `zh-CN.json`, for example `"settings": { "font": { "my_label": "..." } }`. Placeholders are named: `"Could not save: {error}"`; `{{`/`}}` escape braces.
2. The build script `pebrel_app/build/i18n.rs` (+ `build/i18n/catalog.rs`) validates and generates the typed enum: path `settings.font.my_label` becomes `Message::SettingsFontMyLabel`.
3. Use `language.text(Message::SettingsFontMyLabel)` (zero allocation) or `language.format(Message::X, &[("error", &err)])`. Get the language with `crate::gpui_shell::config::ui_language(cx)`.
4. Do not add new `language.pick("中文", "English")` or `tr("id")` calls; they are migration bridges only.
5. Tests: `cargo test -p pebrel --test i18n_contract` and `cargo test --manifest-path tools/i18n-contract/Cargo.toml --locked`.

---

## 4. Conventions agents must follow

### 4.1 Rules from Pebrel `AGENTS.md` files (root, `pebrel_app/`, `pebrel_terminal/`, `pebrel_settings/`, `scripts/`, `docs/`, `architecture/notes/`, `pebrel_app/src/plugins/`)

- Read the nearest `AGENTS.md` on the path of the file you edit; module rules override root rules for that path.
- Dependency direction: UI/composition → application capabilities → shared domain rules. Views never duplicate settings, persistence, terminal state or protocol state machines. One authority per rule.
- `pebrel_terminal` must not know GPUI, windows or product concepts. Input fixes must be verified separately for native console readers, translated byte stream readers and negotiated protocols.
- `pebrel_settings`, `pebrel_split`, `pebrel_hook` keep zero production dependencies.
- Interactive UI must cover default, hover, pressed, keyboard focus, disabled/loading, success/failure states as applicable; success shows only after the operation really completed. Copy buttons use the shared `copy_feedback.rs` contract (icon to tick for about 1.5 s).
- Async work: owner, cancellation/staleness, cleanup on view drop; render never waits on disk, network, child process or long locks.
- New UI text: typed message IDs with named placeholders (3.9).
- Platform differences belong in `pebrel_app/src/platform/` behind `platform::CAPABILITIES` (`platform/capabilities.rs`); `#[cfg(windows)]` outside `platform/` (and legacy dirs) is budgeted at 459 by `scripts/check_platform_cfg.py` and may only go down.
- Non trivial decisions (ownership, persistence formats, protocols, threading, performance contracts) get a note under `architecture/notes/<mirrored code path>/YYYY-MM-DD-kebab.md` with sections Status, Context, Evidence, Decision, Rejected alternatives, Consequences, Validation, Supersedes, Revisit when (max 200 lines). No note for styling or single file fixes.
- Never pass a gate by raising budgets, deleting tests, compressing formatting, mechanical `part1/part2` splits or excluding directories.
- GPUI code must not use `println!`/`eprintln!` (compile error by macro in `gpui_shell/mod.rs`).
- Ceteris `AGENTS.md` (repo root) still applies: three boundaries (destructive ops, new dependencies, product philosophy), worktree per branch, Conventional Commits, no force push, no reading or writing `%APPDATA%\Ceteris\`.

### 4.2 File size budgets (`architecture/file-budgets.txt`)

Hard limit 2000 physical lines per first party source file (Rust, py, ps1, mjs, js, sh, lua, luau) in the declared roots; 800 is advisory. Legacy allowances (cannot grow): `display/mod.rs` 11150, `display/settings.rs` 8434, `workspace.rs` 4798 (currently 2440), `display/command_palette.rs` 3935, `window_context.rs` 3735, `event.rs` 3594, `pebrel_terminal/src/term/mod.rs` 2713, `display/chrome.rs` 2442, `display/markdown_view.rs` 2067. With `--base`, the allowance is also capped at the base size.

Files at or near 2000 with no allowance (any growth needs an extraction first): `pebrel_settings/src/lib.rs` 2000, `ssh_session.rs` 1993, `runtime_api/tests.rs` 1990, `display/ssh_editor_render.rs` 1987, `gpui_shell/terminal/element.rs` 1980, `gpui_shell/settings_pane.rs` 1957, `cli.rs` 1942, `gpui_shell/workspace/windowing.rs` 1928, `runtime_api.rs` 1923, `pebrel_terminal/src/tty/windows/mod.rs` 1909, `gpui_shell/terminal/view.rs` 1874, `ai_agents.rs` 1858, `shell_detect.rs` 1826.

### 4.3 Checks (run from `gpui/`)

```powershell
python scripts/check_architecture.py                  # line budgets + dependency direction (add --base <commit> for ratchet)
python scripts/check_platform_cfg.py                  # platform cfg budget
python -m unittest scripts.tests.test_architecture_budgets scripts.tests.test_architecture_dependencies scripts.tests.test_architecture_governance scripts.tests.test_ceteris_branding
cargo fmt --all -- --check                            # rustfmt.toml in gpui/
cargo test -p pebrel-settings
cargo test -p pebrel --test file_line_budget
cargo test --manifest-path tools/i18n-contract/Cargo.toml --locked
cargo test -p pebrel --test i18n_contract
cargo check -p pebrel --bin pebrel --features gpui-shell --tests --locked
cargo test -p pebrel --bin pebrel --features gpui-test-support <filter>   # GPUI UI tests (TestAppContext)
cargo test -p pebrel_terminal <filter>
python scripts/ci_native_tests.py                     # what CI runs: cargo test --locked --workspace --features pebrel/gpui-test-support
```

Pebrel's prohibited-names check was removed for Ceteris (it enforced Pebrel's own branding policy). `scripts/tests/test_ceteris_branding.py` now guards the Ceteris identity instead: binaries, data dir, env vars, hook pipe and envelope, credentials, and the absence of Pebrel update or sponsor endpoints.

Note on this layout: Pebrel's CI lives in `gpui/.github/` and does not run in the Ceteris repo (GitHub only reads the repo root `.github/`). The scripts take `ROOT` as `gpui/`. The `--base` modes call `git show <commit>:<path>` with paths relative to `gpui/` while git expects repo root paths, so the ratchet mode is unverified here; run the checks without `--base` until the scripts are adapted.

Toolchain: Rust 1.97.1 pinned in `rust-toolchain.toml` (minimal profile + rustfmt + clippy).

Where tests live: unit tests in `#[cfg(test)] mod tests` blocks or sibling `*_tests.rs` / `tests.rs` files declared from the parent module; GPUI interaction tests are gated with `#[cfg(all(test, feature = "gpui-test-support"))]` and use `gpui::TestAppContext`, `cx.debug_bounds("<debug selector>")` and real element constructors; integration tests in `pebrel_app/tests/` (`file_line_budget.rs`, `i18n_contract.rs`, `theme_package_cli.rs`, `windows_console_startup.rs`); Python gate tests in `scripts/tests/`. Opt-in desktop acceptance probes use `PEBREL_*_QA_DIR` env vars and are `#[ignore]`.

### 4.4 Windows build

```powershell
cd gpui
./scripts/build-windows-product.ps1 -Configuration debug     # cargo build --locked --timings -p pebrel --bin pebrel --bin pebrel-cli -p pebrel_hook --bin pebrel-hook --features pebrel/gpui-shell
./scripts/prepare-windows-runtime.ps1 -Destination target/debug/runtime   # bundled conpty.dll + OpenConsole.exe (downloads the Microsoft NuGet, hash pinned)
```

Default features are `gpui-shell` + `shader-background` (pulls video and GIF background). Release packaging: `scripts/package-release.ps1`, `scripts/build-installer.ps1` with `scripts/installer.iss` (Inno Setup), `scripts/package-msix.ps1`. Never build with `legacy-shell`.

Dev isolation: run with `PEBREL_CONFIG_DIR=<temp dir>` (data dir), or `pebrel --new-instance` (does not take over `runtime.port`). Turn off `ai_hooks` in the test data dir, otherwise the app installs hooks into the real `~/.claude/settings.json` and Codex config and its config guard keeps rewriting them.

---

## 5. Branding and author infrastructure

### 5.1 User visible name and identity (must change for Ceteris)

| What | Where |
|---|---|
| Product name, description, Windows AppUserModelID `com.pebrel.terminal`, Linux app ids | `pebrel_app/src/brand.rs` (single authority; test `display_name_and_cli_use_pebrel`) |
| CLI name `pebrel`, `--help` text, version string | `src/cli.rs` (`bin_name`, `display_name = crate::brand::NAME`), `src/console_main.rs` |
| Window title and window class `Pebrel` | `src/config/window.rs:20` (`DEFAULT_CLASS`), GPUI `window.set_window_title(crate::brand::NAME)` in `workspace/windowing.rs:399` |
| Exe resources: icon, CompanyName "Kuddev", ProductName, OriginalFilename `pebrel.exe`, InternalName `nebula` | `pebrel_app/windows/nebula.rc`, `nebula.manifest`, `nebula*.ico`; `pebrel_app/build.rs` embeds them |
| App icons and logos | `extra/logo/nebula*.png/svg`, `extra/logo/icon-catalog.json`, `src/app_icon.rs` (`COVERAGE_PNG`), `scripts/render-app-icons.mjs` |
| Data dir `%APPDATA%\Pebrel`, migration from `%APPDATA%\Nebula`, file names `pebrel_settings.txt`, `pebrel.luau`, `pebrel_*.txt/json/jsonl`, `pebrel_debug.log`, `pebrel-panic.log`, lock `.pebrel-migration.lock` | `pebrel_settings/src/paths.rs`, `paths/migration.rs`, `pebrel_app/src/platform/dirs.rs`, duplicate in `pebrel_terminal/src/tty/windows/mod.rs:178` and the PowerShell snippet at line 311 |
| Env vars injected into panes: `TERM_PROGRAM=pebrel`, `PEBREL_PANE_ID`, `PEBREL_CLI`, `PEBREL_BIN_DIR`, `PEBREL_PANE_REMOTE`, `PEBREL_RUNTIME_ENDPOINT`, `PEBREL_WINDOW_ID`, `PEBREL_NOTIFY_PIPE`, `PEBREL_HOOK_EXE`, `PEBREL_REMOTE_HOOK_TOKEN`, plus every `NEBULA_*` alias | `src/agent_env.rs`, `src/ai_hook.rs` (constants), `pebrel_hook/src/main.rs::aliased_env`, shell scripts in `pebrel_app/res/shell/` (`NEBULA_PROMPT_PS1`, `NEBULA_ZSH_INTEGRATION`, ...) |
| Diagnostic and config env vars: `PEBREL_CONFIG_DIR`, `PEBREL_CONFIG_FILE`, `PEBREL_GPUI_CONFIG`, `PEBREL_LOG`, `PEBREL_DEBUG_LOG`, `PEBREL_BOOT_TRACE`, `PEBREL_PTY_RECORD`, `PEBREL_HOOK_LOG`, `PEBREL_HTTP_PROXY`, `PEBREL_GPUI_OPEN_DOC`, many `PEBREL_*_QA_DIR` test hooks | grep `PEBREL_` |
| Named pipe `\\.\pipe\pebrel-notify-<pid>`, hook envelope header `nebula-hook/1` (wire protocol; keep or version), helper exe `pebrel-hook.exe` (and recognition of `nebula-hook`) | `src/ai_hook/windows.rs:33`, `ai_hook/protocol.rs`, `ai_hook.rs::is_helper_executable` |
| Hook entries written into agent configs reference `pebrel-hook` by path; skill name `pebrel-runtime` copied to `~/.claude/skills/` and `~/.agents/skills/` | `ai_hook/local/*.rs`, `ai_hook/local/runtime_skills.rs`, `docs/skills/pebrel-runtime/` |
| Runtime endpoint files `runtime.port`, `mux.port`; Runtime API docs say "Pebrel Runtime Control API" | `runtime_api/server.rs`, `src/mux.rs`, `docs/runtime-control-api.md` |
| Credential Manager service `Pebrel`, targets `Pebrel/SSH/...`, `Pebrel/AI/...` (reads `Nebula/` too) | `platform/credentials.rs` |
| Toast registration `HKCU\Software\Classes\AppUserModelId\<AUMID>`, Start menu shortcut `Pebrel.lnk` | `platform/notifications.rs`, `src/notify.rs`, `app_icon/windows/taskbar.rs` |
| Login startup entry | `platform/startup/login.rs` |
| Tray id and thread name `pebrel-tray`, tooltip | `platform/tray_native.rs:167`, `src/tray.rs` |
| Installer: AppId GUID `{61022144-7D0A-4E54-94F2-C329A8F58656}`, AppName, `{localappdata}\Programs\Pebrel`, `HKCU\Software\Pebrel`, App Paths `pebrel.exe`, Explorer "Open in Pebrel" verbs, `PackageBrand`, migration from "Nebula Terminal" | `scripts/installer.iss`, `installer-migration.iss`, `installer-launch.iss`, `build-installer.ps1`, `package-release.ps1`, `package-msix.ps1`, `packaging/windows/AppxManifest.xml`, `packaging/scoop/` |
| Package marker file `pebrel-distribution`, install receipt `pebrel-install.json` | `platform/distribution.rs`, `update_download.rs` |
| Acrylic runtime probe family name `Pebrel.MissingAcrylicRuntime_...` | `platform/acrylic/runtime.rs:86` |
| UI strings mentioning Pebrel (welcome, About, settings help, toasts) | `pebrel_app/i18n/*.json` (grep `Pebrel`), `settings_pane/about.rs`, `settings_pane/navigation.rs` (`REPOSITORY_URL`, bug template) |
| README, INSTALL, CHANGELOG, CONTRIBUTING, docs | top level of `gpui/` |
| Branding tests that will fail after rename (update them with the rename) | `scripts/tests/test_pebrel_branding.py`, `scripts/tests/test_windows_resources.py`, `scripts/tests/test_app_icons.py`, `brand.rs` tests, `platform/dirs.rs` tests |
| CSS like debug selectors and action namespaces (`nebula-switch-*`, `nebula_workspace`, `NebulaTerminal` key context, `NebulaWorkspace` type) | internal; leave until a dedicated rename |

Crate names (`pebrel_*`, package `pebrel`) can stay for now; the binary names `pebrel.exe`, `pebrel-cli.exe`, `pebrel-hook.exe` come from `[[bin]]` names in `pebrel_app/Cargo.toml` and `pebrel_hook/Cargo.toml`.

Data dir collision: the Electron Ceteris already owns `%APPDATA%\Ceteris\` (Ceteris `AGENTS.md` forbids touching it). Renaming `default_dir("Pebrel")` to `"Ceteris"` would make the GPUI build read and write the Electron app's real data directory. Pick a distinct directory name (or prove the file sets cannot collide) before changing `paths.rs`, and change `migrate_legacy_data` so it does not import a Pebrel or Nebula install by surprise.

Hook coexistence: both Electron Ceteris (ceteris-tabs plugin hooks) and the GPUI build would edit `~/.claude/settings.json` and Codex config. Decide which installer owns them before enabling `ai_hooks` by default.

### 5.2 Author infrastructure to switch off or repoint

| Item | Where | Action |
|---|---|---|
| Update check (on by default, `auto_check_updates=true`) against `api.github.com/repos/Kuddev/pebrel/releases/latest`, fallback scraping `github.com/Kuddev/pebrel/releases` | `src/update_check.rs:20`, `update_check/fallback.rs`, `update_check/assets.rs` | Repoint to Fanisting releases or disable; otherwise users see Pebrel updates |
| Self update installer download and install from `github.com/Kuddev/pebrel/releases/download/...` with SHA256SUMS | `src/update_download.rs`, `update_check/assets.rs`, `platform/distribution.rs:199`, `platform/update_installation.rs`, `platform::CAPABILITIES.self_update_install` | Disable until Ceteris publishes signed assets; a wrong target would replace Ceteris with Pebrel |
| GPUI and gpui-component forks fetched from `github.com/Kuddev/zed` and `github.com/Kuddev/gpui-component` at pinned revs | root `Cargo.toml` lines 81, 209, 213, 214 | Mirror or vendor under Fanisting so builds do not depend on the author's repos |
| Community theme catalog `raw.githubusercontent.com/pebrel-community/themes/main/catalog/index.json` | `src/theme_library/community/mod.rs:21` | Disable or repoint |
| Sponsor page with referral link `cn.aiapi.bot/invite?code=...` and sponsor logos | `settings_pane/sponsor.rs:12`, `settings_pane/about.rs:312`, `extra/logo/sponsor_*.png`, README sponsors | Remove |
| Repository and bug report links `github.com/Kuddev/pebrel` | `settings_pane/navigation.rs` (`REPOSITORY_URL`, `BUG_REPORT_TEMPLATE`), `pebrel_app/Cargo.toml` homepage, `pebrel_terminal/Cargo.toml` | Repoint |
| Gravatar avatars in Git history (sends MD5 of commit author emails to gravatar.com) | `workspace/vcs_panel/avatars.rs:27` | Consider disabling for privacy |
| Discord link, Scoop bucket, Linux metainfo, Android release workflow | `README*.md`, `packaging/scoop/`, `packaging/linux/`, `.github/workflows/` | Remove or replace |
| Default provider endpoints (OpenAI, OpenRouter, DashScope, Zhipu) | `src/ai_providers.rs:85`, `src/ai_assistant.rs:69` | Neutral (only used with user keys); keep |
| WebDAV, S3/OSS backup and sync | `src/sync.rs`, `src/backup_remote.rs` | User configured only; no author server |
| Mobile relay | `mobile/link` (protocol v2, `wss://<user host>`), `mobile/relay/` (Node v1), `mobile/relay-native/` | Self hosted by the user over SSH; no author relay found. Android app id and APK are author built |
| Telemetry | none found (no analytics or crash upload endpoints) | nothing to remove |
| ConPTY runtime download from `api.nuget.org` (Microsoft package, hash pinned) | `scripts/prepare-windows-runtime.ps1` | Keep |

---

## 6. Merge conflict hotspots and how to split work

### Central files (ordered by expected conflict rate)

1. `pebrel_app/i18n/en-US.json` and `pebrel_app/i18n/zh-CN.json`: every UI string; both must stay aligned. Parallel appends to the same nested object conflict. Advice: each feature adds its own top level namespace object (for example `"pdf_viewer": {...}`) at a distinct position, never edits shared namespaces like `settings.font` unless it owns them; merge these files last.
2. `pebrel_settings/src/lib.rs` (+ `config_defaults.rs`, `reset.rs`): `RuntimeSettings` struct and `from_raw`. At the 2000 line limit. Advice: one agent first extracts a submodule pattern (for example `pebrel_settings/src/<feature>.rs` with a `pub(crate) fn parse(raw: &RawSettings) -> FeatureSettings`), then each feature adds one field of its own struct type, one line each.
3. `pebrel_app/src/gpui_shell/settings_pane.rs`: `setting_override` match, `toggle`, row builders. 43 lines of headroom. Advice: move `setting_override` into `settings_pane/overrides.rs` in a dedicated preparatory commit; give each new settings group its own section file.
4. `pebrel_app/src/gpui_shell/workspace.rs`: `actions!` list, module list, `NebulaWorkspace` fields, `WorkspaceTab` enum. Advice: new features keep state in their own `Entity` or a single field of a feature struct; append modules and actions at the end of the lists; one agent at a time adds a `WorkspaceTab` variant.
5. `pebrel_app/src/gpui_shell/workspace/render.rs`: root composition, `.on_action` handlers, overlay children. Advice: add one `.child(self.render_<feature>(...))` or one `.on_action` line per feature; put logic in the feature module.
6. `pebrel_app/src/gpui_shell/workspace/keyboard_bindings.rs` (+ `keyboard_bindings/tests.rs`, `src/config/bindings.rs` `Action` enum): every shortcut. Advice: reserve key combos up front in the coordinating doc; append bindings at the end of the vector.
7. `pebrel_app/src/gpui_shell/workspace/windowing.rs` (1928 lines) and `workspace/residency.rs`: `GpuiShellEvent` and `RuntimeCommand` dispatch, window registry. Advice: avoid new `GpuiShellEvent` variants unless required; route new runtime commands through a per feature handler function in a new file.
8. `pebrel_app/src/gpui_shell/terminal/view.rs` (1874) and `terminal/element.rs` (1980): `TerminalView` struct and grid painting. Advice: add submodules under `terminal/view/` (pattern of `view/broadcast.rs`) holding a single new field; never two agents on `element.rs` at once.

Also conflict prone: `pebrel_app/src/gpui_shell/mod.rs` (`init`, module list), `pebrel_app/src/main.rs` (module list), `workspace/tab_presentation.rs`, `workspace/documents.rs` (file routing), `workspace/details_panel.rs` and `display/side_panel/mod.rs` (`PanelView`), `runtime_api/command.rs` + `docs/runtime-api-v1.schema.json`, `ai_hook/event.rs` + `ai_hook/lifecycle.rs`, `CHANGELOG.md` `## Unreleased`, `architecture/file-budgets.txt`, `pebrel_app/Cargo.toml` + `Cargo.lock` (new dependencies, which also need developer approval).

### Splitting advice

- Before parallel work, land three small preparatory commits on the base branch: extract room in `pebrel_settings/src/lib.rs`, in `settings_pane.rs`, and in `workspace/windowing.rs`. Every later feature then only appends.
- Give each agent a vertical slice with its own new files: a viewer in `gpui_shell/<feature>/`, a panel in `workspace/<feature>_panel.rs`, a setting group in `pebrel_settings/src/<feature>.rs` + `settings_pane/<feature>.rs`, strings in their own i18n namespace.
- Serialize changes to shared enums (`WorkspaceTab`, `PanelView`, `AiHookKind`, `GpuiShellEvent`, `config::Action`, `RuntimeCommand`): one agent per enum at a time, since each variant touches every exhaustive match.
- Rebranding (section 5) touches hundreds of files and every test fixture; do it as one dedicated branch while no other branch is open, or after the first wave merges.
- `Cargo.lock` conflicts: only one branch adds dependencies at a time; regenerate with `cargo update -p <crate>` rather than hand merging.
- Keep CHANGELOG edits to the final merge step, or give each branch one bullet appended at the end of its subsection.

---

## 7. Ceteris identity and extension points (state after the foundation commits)

### 7.1 Identity

| What | Ceteris value |
|---|---|
| Binaries (crates keep `pebrel_*` names) | `ceteris.exe` (package `pebrel`, `cargo build -p pebrel --bin ceteris --features pebrel/gpui-shell`), `ceteris-cli.exe`, `ceteris-hook.exe` |
| Data dir | `%APPDATA%\CeterisNext`, override `CETERIS_CONFIG_DIR`. Never `%APPDATA%\Ceteris` (Electron data). No migration from Pebrel or Nebula. File names inside keep the `pebrel_` prefix (`pebrel_settings.txt`, ...) |
| Env vars | every `PEBREL_*` and `NEBULA_*` became `CETERIS_*` (`CETERIS_PANE_ID`, `CETERIS_CLI`, `CETERIS_BIN_DIR`, `CETERIS_NOTIFY_PIPE`, `CETERIS_HOOK_EXE`, `CETERIS_RUNTIME_ENDPOINT`, `CETERIS_REMOTE_HOOK_TOKEN`, `CETERIS_PROCESS_ID`, `CETERIS_DEBUG_LOG`, ...). No aliases are read. `TERM_PROGRAM=ceteris` |
| Hook transport | pipe `\\.\pipe\ceteris-notify-<pid>`, envelope header `ceteris-hook/1`; only `ceteris-hook(.exe)` entries count as ours |
| Agent config entries | opencode `plugins/ceteris.js`, Pi `extensions/ceteris.ts`, Oh My Pi and others `hooks/ceteris.json`, Antigravity group `ceteris`, skill `ceteris-runtime`, markers `*.ceteris-managed`, backups `*.ceteris-bak` / `*.ceteris.bak`, Codex provider ids `ceteris_*`. Pebrel and Nebula files are never adopted, renamed or removed |
| Credentials | service `CeterisNext`, targets `CeterisNext/SSH/...`, `CeterisNext/AI/...`, `CeterisNext Backup ...`, `CeterisNext Sync ...` |
| Windows app id | `com.fanisting.ceteris.next` (Electron uses `com.fanisting.ceteris`) |
| Icon | `pebrel_app/windows/ceteris.ico` (exe), `extra/logo/ceteris-256.png` (window, tray, toast); every `AppIconName` variant renders it |
| Removed | update check, download, installer handoff and update dialog; sponsor page; community theme catalog fetch (`fetch_catalog` returns `Error::Unavailable`); prohibited-names check |

### 7.2 Where Ceteris features go

Add files, not lines in Pebrel hotspots. Each registry below is the single place a feature registers.

| Need | Put it here |
|---|---|
| Domain code (models, persistence, protocols, no GPUI) | `pebrel_app/src/ceteris/<feature>.rs`, declared in `pebrel_app/src/ceteris/mod.rs` |
| UI code | `pebrel_app/src/gpui_shell/ceteris/<feature>.rs`, declared in `gpui_shell/ceteris/mod.rs` |
| Settings fields | struct and parsing in `pebrel_settings/src/ceteris/<feature>.rs`; one field in `CeterisSettings`, one line in its `from_raw`, keys in `RESET_KEYS`, kinds in `ui_value_kind` (all in `pebrel_settings/src/ceteris/mod.rs`). Read as `RuntimeSettings::ceteris.<feature>` |
| Settings rows | append a `RowsFn` to `ROWS` in `gpui_shell/ceteris/settings.rs`; reset markers in its `setting_override`. Rows render on the "Ceteris" settings page (route `ceteris`, `CETERIS_SECTION` = 13), which stays hidden while `ROWS` is empty |
| Side panel in the right drawer | `pub(crate) const ID: crate::ceteris::PanelId`, a render fn, and a `PanelSpec` appended to `PANELS` in `gpui_shell/ceteris/panels.rs`; open with `NebulaWorkspace::toggle_ceteris_panel(ID, cx)`. The drawer header tabs do not list Ceteris panels yet |
| Work from another thread onto the UI thread | send `GpuiShellEvent::Ceteris(Box::new(move |cx| ...))`; do not add `GpuiShellEvent` variants |
| User-visible strings | a top-level `ceteris.<feature>` namespace in `pebrel_app/i18n/en-US.json` and `zh-CN.json` (the `ceteris.settings` object already exists; add siblings) |

Hotspots split by the foundation commits (pure moves): `pebrel_settings/src/lib.rs` tests now in `src/tests.rs` (lib.rs about 1410 lines); `settings_pane.rs` reset markers now in `settings_pane/overrides.rs`; `workspace/windowing.rs` shell event pump now in `windowing/shell_events.rs` and its tests in `windowing/tests.rs` (windowing.rs about 1700 lines).

Running tests: Pebrel's unit tests read and write the real data dir and register the toast AUMID in HKCU when a toast path runs. Always set `CETERIS_CONFIG_DIR` to a temp dir for `cargo test` as well as for app runs.
