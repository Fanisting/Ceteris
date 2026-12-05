# Settings and data: progress

Branch `gpui/settings`, worktree `D:/cgpui/settings`. Features from `ceteris-features.md`
section H plus release-channels and i18n.

| Feature | State |
|---|---|
| settings-model | Ceteris rows done (right click, bracketed paste, new terminal shell, ask before quitting, log level); mapping below |
| electron-import | done: Ceteris page row, folder picker, summary dialog, writes the stores at the top of the data dir and maps settings |
| settings-archive | done: export and import rows, Electron `ceteris-archive` v1 both ways |
| data-bundle | done: export (archive, open tabs, chosen agent chats) and import (archive + chats); reopening bundled tabs left to the sessions package |
| secrets | done: Pebrel credential store holds secrets; Electron OpenRouter key imported (DPAPI + AES-GCM) |
| logs | done: `<data>/logs/<channel>-YYYY-MM-DD.log`, 7 days, Info or Debug (live) |
| data-folder-info | done: About shows version, commit, build date, license, acknowledgments, data folder, open data and logs buttons |
| release-channels | done: `CETERIS_CHANNEL` stable / beta / dev picks data dir, name and app id |
| i18n | every Ceteris string of this package is in en-US and zh-CN (`ceteris.*` namespace) |

## Electron settings mapping

Every key of the Electron `settings.json` (v1) and where it lives in the GPUI build.
"Pebrel" = an existing Pebrel setting with the same meaning; "Ceteris row" = new key on the
Ceteris settings page (`gpui_shell/ceteris/settings.rs`, keys in
`pebrel_settings/src/ceteris/`); "owner" = belongs to another feature package.

| Electron key | GPUI build |
|---|---|
| appearance.theme, legadoSeedColor, legadoPaletteStyle, legadoContrast | owner: themes |
| appearance.windowStyle, macOSTrafficLightHoverSymbols | not ported (Windows only, GPUI title bar) |
| appearance.language | Pebrel `language` (system / zh-CN / en-US and more) |
| appearance.terminalFontFamily, terminalFontSize | Pebrel `font_family`, `font_size` |
| appearance.terminalLineHeight | `ceteris_terminal_line_height` (look package), clamped to 1.0 to 2.0 when read |
| appearance.uiFontFamily | Pebrel `ui_font_family` |
| appearance.uiZoom | Pebrel `ui_font_size` is a size, not a factor; the import does not map zoom |
| appearance.hideTopTabBar | Pebrel tab position setting (sidebar or top); not mapped by the import |
| appearance.celebrations, pebble | owner: agents (celebrations) |
| windowDefaults | Pebrel window geometry persistence |
| shell.defaultShellId | Pebrel `shell` |
| shell.newTerminalShellPolicy | Ceteris row `ceteris_new_terminal_shell` (default / last-used), memory in `ceteris_last_used_shell` |
| behavior.startupBehavior | Pebrel `silent_start` + `tray` |
| behavior.autoStart | Pebrel launch at login |
| behavior.confirmOnQuit | Ceteris row `ceteris_confirm_on_quit` (quit asks while terminals run; closing a window never asks) |
| behavior.selectOnCopy | Pebrel `copy_on_select` |
| behavior.terminalRightClick | Ceteris row `ceteris_terminal_right_click` (menu / paste) |
| behavior.bracketedPaste | Ceteris row `ceteris_bracketed_paste` |
| behavior.quickLaunch, quickLaunchTipSeen | owner: ghost tab / new tab page |
| behavior.remoteSetupGuideSeen | owner: remote |
| behavior.mainAgent(Asked), userName(Asked) | owner: agents |
| behavior.autoCheckUpdates | not ported (no Ceteris update feed yet) |
| behavior.autoCheckAgents, autoUpdateAgents | owner: agent updates |
| behavior.shelveIdleAfterHours | owner: sessions (tab shelf) |
| behavior.restoreTabsOnLaunch | Pebrel `restore_session` |
| systemIntegration.explorerOpenIn | owner: explorer menu |
| advanced.logLevel | Ceteris row `ceteris_log_level` (info / debug) |
| advanced.activeIdleThresholdSeconds | owner: agent phase |
| advanced.includeSshConfig, enableControlMaster | owner: remote |
| advanced.terminalRenderer | not ported (one GPUI renderer) |
| extensions.* | owner: MCP and formula extensions |
| ai.* | owner: agents (next prompt, titles) |
| link | owner: remote |
| agents.folderDefaults | owner: agents (model and effort) |
| prompts.items | owner: agents (preset prompts) |
| notifications | owner: notifications |

## Electron data import

`crate::ceteris::electron_import` (domain, tests with hand-written fixtures) and
`gpui_shell/ceteris/electron_import.rs` (row and dialogs). The user picks the Electron data
folder; nothing is read before that and the source is never written.

- Reads `settings.json`, `bookmarks.json`, `templates.json`, `shelf.json`, `restore.json`,
  `template-usage.json` with Electron JsonStore rules: a broken file falls back to its `.bak`;
  only `version: 1` is accepted. A folder without settings, bookmarks or templates is refused.
- Writes the stores at the top of the data dir, where the folder, template and prompt modules read them (`crate::ceteris::stores` points at their names), in the Electron v1
  schemas: bookmarks (SSH folders without a server dropped, like the Electron loader),
  templates, prompts (`{version, items}` from `settings.prompts.items`), shelf, restore,
  template usage, and the whole Electron settings as `electron-settings.json` for packages
  that own settings without a Pebrel equivalent.
- Persists the mapped settings through the settings pane (table above).
- Not imported, listed in the dialog: SSH folders without a server, the Electron default
  shell id, start at sign in, the OpenRouter key (`secrets.json`), SSH servers.
- Feature packages (sidebar folders, templates, prompts, shelf, session restore) must read
  these stores; until they do, imported data waits there.

## Settings archive

`crate::ceteris::archive` and `gpui_shell/ceteris/archive.rs`. Export writes an Electron
`ceteris-archive` v1 file: `settings` is the imported Electron settings overlaid with this
build's mapped values, plus `bookmarks`, `templates`, empty `recent`, and `gpuiSettings`
(this build's own keys; the Electron app ignores the field). Link tokens are always removed;
template environment values and proxy keys only stay when the user picks "Include secrets"
(asked only when there are any). Import accepts `ceteris-archive` and `easyterm-archive`
v1, reuses the Electron import dialog and write path, and only takes `gpuiSettings` keys of
the form `[a-z0-9_]+` with one-line values.

## Logs

`crate::ceteris::logs` names, rolls and prunes `<data>/logs/<channel>-YYYY-MM-DD.log`
(only this channel's files older than 7 days are removed). `crate::logging` writes there
instead of `%TEMP%\Ceteris-<pid>.log`; `CETERIS_LOG` points at today's file. The level is the
Ceteris setting (Info or Debug) or the command line level when that is higher; changing the
setting applies at once. The app's own target `ceteris` is now in the logged targets (the
Pebrel list still said `nebula`).

## About and data

`gpui_shell/ceteris/about.rs`: the version line carries the commit (`VERSION` from build.rs)
and the build date (`CETERIS_BUILD_UNIX`), and a card shows license, acknowledgments, the data
folder path and Open data folder / Open logs folder.

## Release channels

`pebrel_settings::channel` holds the only table, chosen at build time with
`CETERIS_CHANNEL` (unset = stable; anything but stable, beta, dev fails the build):

| | stable | beta | dev |
|---|---|---|---|
| data dir | `%APPDATA%\CeterisNext` | `%APPDATA%\CeterisNext Beta` | `%APPDATA%\CeterisNext (dev)` |
| name (title, tray, toasts) | Ceteris | Ceteris Beta | Ceteris (dev) |
| Windows app id | com.fanisting.ceteris.next | ...next.beta | ...next.dev |
| logs | stable-*.log | beta-*.log | dev-*.log |

Single instance follows from the data dir (`runtime.port` lives there). `pebrel_terminal`
mirrors the data dir name (it cannot depend on pebrel_settings) and rewrites the shell
scripts' stable name. Not done here: Link default port and remote tmux socket per channel
(owner: remote), installer and exe names per channel (packaging), and hooks: two channels
installed at once both claim `ceteris-hook` entries in agent configs.

Decided by the user (2026-11-30): the app registers its app id key under HKCU on first run,
as Pebrel does, so the portable zip shows toasts too. Tests never write it (they run with the
isolated data dir and no registry writes).

## Secrets

This build keeps secrets in Windows Credential Manager through Pebrel's
`platform::credentials` (service and target prefix `CeterisNext`); the UI never shows them.
The Electron build used `safeStorage`; `crate::ceteris::electron_secrets` reads it during the
Electron import: `Local State` `os_crypt.encrypted_key` (`DPAPI` + DPAPI blob, unwrapped with
`platform::dpapi`) gives the AES-256 key, and `secrets.json` `nextPromptKey` is `v10` + nonce
+ AES-GCM. After the user confirms, the decrypted OpenRouter key goes through
`gpui_shell::ceteris::openrouter::adopt_key`, the same path as the browser sign in: it is
saved on the OpenRouter provider and selected for next prompt suggestions. A folder from another
user or PC cannot be unwrapped; the dialog lists the key as not imported. SSH passwords are not
imported because SSH servers are not (owner: remote). `ImportPlan` holds the key in
`SecretText`, whose `Debug` never prints it.

## Data bundle

`crate::ceteris::data_bundle` and `gpui_shell/ceteris/data_bundle.rs`, Electron
`ceteris-export` v1: `manifest.json`, `ceteris.json` (archive without secrets), `tabs.json`
(open local terminal tabs), `agents/<claude|codex>/` with the allowlisted chat entries only
(Claude `projects`, `file-history`, `history.jsonl`; Codex `sessions`, `archived_sessions`,
`session_index.jsonl`, `history.jsonl`, `thread_history_1.sqlite`). Agent folders follow
`CLAUDE_CONFIG_DIR` and `CODEX_HOME`. Export shows the chat sizes and asks Settings only /
Include chats. Import confirms through the archive dialog and copies chats only after the
user confirms: add or update newer, never delete, sqlite index only when absent, Claude
project folders renamed from the old home to this one. Bundled tabs are read with home paths
moved and missing folders counted; opening them is for the session restore package (the
Electron app typed `claude --continue` / `codex resume --last` into new tabs).

## Open items

- Reopen bundled tabs and the imported `restore.json` / `shelf.json`: sessions package.
- Folders, templates, template usage and prompts are read by their modules from the same
  top level files the import writes. The imported OpenRouter key uses the
  provider store. Still to check: SSH profiles and Link pairings once remote and Link land.
- `appearance.uiZoom` has no mapping.
- Two channels installed at once both own `ceteris-hook` entries in agent configs.

## Test health (w8-tests, 2026-12-04)

`cargo test -p pebrel --bin ceteris --features gpui-test-support` on gpui/settings after
merging rewrite/gpui 9db0f5e. Causes and fixes:

- Agents and backup pages sat at the left edge (code bug): the md3 page fade wrapped each
  settings page in a full width block div, which undid the column's `items_center`.
  `ceteris::look::page_enter` now animates the content column itself.
- Palette and mobile tests (stale tests): settings loaded from disk follow the machine
  locale when no language is saved, and opening a workspace window reloads them, so a zh-CN
  machine saw Chinese labels and a 46 px Pause button. Both tests pin English.
- `cli::tests::completions` (stale snapshot): 6b41f68 changed the close tab and pane help.
  Windows snapshots regenerated; the Unix ones got the same text by hand (not regenerated
  on Unix).
- Sidebar spinner test (shared state): test panes all start at id 1 and `tab_control` kept
  one process wide table, so a folder another test recorded gave this test's tab a FOLDERS
  row with its own spinner. The table is per thread under `cfg(test)`.
- Completion tests (shared state and timing): `HISTORY_REVISION` was process wide, so any
  test recording a command made other tests drop their pending result as stale; it is per
  thread under `cfg(test)`. The 3 s git metadata budget is 30 s in tests.

Still seen once each in full runs, not reproduced: a real `pwsh.exe` child
(`powershell_cmd_launchers_inherit_the_prepared_windows_directory`) exiting 0xC000013A and a
real bash child (`wsl_prompt_command_executes_repeatedly_without_checkout_carriage_returns`)
failing with empty output. Other process wide tables keyed by pane id
(`remote_tabs`, `template_launch::HELD`, `choice_notice::SHOWN`) could cause the same kind of
cross test leak as `tab_control` did.

agents-c leftovers (24 modified files, never committed): every hunk is rustfmt output (line
reflow and sorted `mod` lists), no behaviour change. 18 files are already rustfmt clean on
rewrite/gpui; the other 6 (`ceteris/mod.rs`, `gpui_shell/ceteris/mod.rs`, `settings_pane.rs`,
`terminal/view.rs`, `workspace.rs`, `windowing.rs`) differ only in `mod` order on code that
has moved on. Nothing ported: a formatting pass over hotspot module lists belongs to one
quiet moment on rewrite/gpui, not to a feature branch.
