# Progress: sessions (tabs, sessions, terminal parity)

Branch `gpui/sessions`. One line per feature id: status, what changed, how verified.
Status: done / partial / todo / already in Pebrel.

| Feature | Status | Notes | Verified |
| --- | --- | --- | --- |
| session-restore | partial | Pebrel restores every launch (`restore_session` on, 1 Hz snapshot, crash breaker, exact agent resume). Added `ceteris/session_restore.rs`: cap 60 tabs; a `--continue` guess (agent pane without id) only when it is the only pane of that agent in that folder, else the pane reopens as a shell. Kept Pebrel: SSH tabs reconnect instead of going to the shelf; custom commands reopen. | unit tests |
| tab-shelf | partial | `ceteris/shelf.rs` store (`ceteris_shelf.json`, newest first, max 100, damaged file refused, never overwritten), idle rule; `workspace/ceteris_shelf.rs`: tab menu "Put in the shelf" and "Shelf" (opens a right drawer panel: click reopens with agent resume, x forgets, Clear), idle sweep every 60 s with `ceteris_shelve_idle_hours` (off, 1/3/5 h, 1/3/5 d). Missing: the grey box at the left of the tab strip (sidebar/top tabs belong to other agents); Coordinator/Fintuner exemption (roles not ported yet). | unit tests |
| tab-bar | partial | In-app shortcuts are now off by default (see red lines). Pebrel menu already has rename, copy cwd, move to new window, close; added shelf items. Missing: Copy initial path, Copy PID, Show in Explorer, Show last answer, Role submenu, focus mode window, hide top tab bar. | unit tests |
| split-panes | already in Pebrel | Pebrel split tree with draggable dividers (min size, persisted ratios). Ceteris differences not ported: fixed 1/2/3/4 layout picker, double click reset. Split shortcuts now masked by the shortcut policy. | read code |
| multi-window | partial | `keep_session` now defaults on: closing a window with live tabs hides it and keeps the sessions, no dialog. Pebrel windows still own their tabs (no shared session pool, no greyed tabs of other windows). | unit test (settings default) |
| tray-lifecycle | already in Pebrel | Tray with agent list, single instance handover, quit path that saves before stopping PTYs. Not compared: Ceteris tray menu items and `confirmOnQuit`. | read code |
| search-paste-drop | partial | Ctrl+F opens Pebrel's reading search (Ceteris key table). Multi-line paste confirm already in Pebrel. Added: dropping one local folder on a pane opens a new tab there (`ceteris/drop_rules.rs`); SSH drag upload off by default (`ceteris_ssh_drop_upload`), paths are typed instead. | unit tests |
| shell-hooks-cwd | already in Pebrel | Pebrel shell integration emits OSC 7 / 133 for pwsh, cmd, bash; Ceteris OSC 1337 CurrentDir hook files not needed in-process. Cwd warning icon (ADR-008) not ported. | read code |
| admin-wsl-shells | todo | WSL panes exist in Pebrel; Admin Shell template not compared. | |
| term-core | partial | Copy on select default on. Key table: Ctrl+Insert copies; Ctrl+Shift+C/V, Ctrl+V, Shift+Insert already bound; Ctrl+F search; every other app key goes to the PTY while shortcuts are off. IME not re-tested. | unit tests |
| pty-sessions | already in Pebrel | One process owns all PTYs (ConPTY, bundled OpenConsole). Exited tabs: not compared. | read code |
| output-flow | already in Pebrel | In-process mailbox coalescing; no IPC backpressure needed. | read code |
| conpty-speed | already in Pebrel | Bundled conpty.dll + OpenConsole, cursor blink pauses after silence. DA1 first-reply shortcut not checked. | read code |
| terminal-extensions-render | already in Pebrel | OSC 1337 File, Kitty, Sixel inline images. | read code |
| explorer-menu | todo | Pebrel only has installer verbs; HKCU opt-in toggle not written. | |
| autostart-startup | already in Pebrel | `launch_at_login` and `silent_start` (tray only start). | read code |
| clipboard | already in Pebrel | One clipboard path in the terminal view; copy feedback contract. | read code |

## Red line conflicts (kept, default off)

- In-app shortcuts (Ctrl+Shift+T/W/E/B/P/F/D/S/G/O, Ctrl+K, Ctrl+Tab, Ctrl+1..9, F2, Ctrl+Alt+arrows, Alt+Enter, Ctrl+=/-/0, Ctrl+,): masked with `NoAction` while `ceteris_app_shortcuts` is off (default); the terminal encodes those keys for the PTY. Keys the user binds in the keymap editor still work. `gpui_shell/ceteris/shortcut_policy.rs`.
- Global quick terminal hotkey: default changed from Ctrl+` to none; the user can still set one.
- SSH drag upload: off by default (`ceteris_ssh_drop_upload`).
- Close window confirm with busy processes: only reachable when the user turns `keep_session` off (default now on, window hides, no dialog).
- Tab close confirm for a busy process: kept (Pebrel safety, not a listed red line). Open question.

## State at pause (2026-11-27)

- Head is a WIP commit: `cargo build -p pebrel --bin ceteris` compiled with three errors, all fixed since (`gap_1` trait import, `ToastKind::Error` does not exist, digit-leading i18n ids renamed). The rebuild that confirms those fixes had not finished when the pause came. Tests for the app crate not run yet; `cargo test -p pebrel-settings` passes (106).
- Next: finish the build, run tests with CETERIS_CONFIG_DIR and agent config vars on temp dirs, merge rewrite/gpui, sandbox run with screenshots.
- After gpui/agents-a merges: add `ceteris: None` to the TabSession literal in `ceteris/session_restore.rs` tests; skip panes with `tab_control::role(pane) != Role::Worker` in `sweep_idle_tabs`.
