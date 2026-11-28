# Settings and data: progress

Branch `gpui/settings`, worktree `D:/cgpui/settings`. Features from `ceteris-features.md`
section H plus release-channels and i18n.

| Feature | State |
|---|---|
| settings-model | Ceteris rows done (right click, bracketed paste, new terminal shell, ask before quitting, log level); mapping below |
| electron-import | done: Ceteris page row, folder picker, summary dialog, writes `<data>/ceteris/` stores and maps settings |
| settings-archive | not started |
| data-bundle | not started |
| secrets | not started |
| logs | log level setting only; daily files not started |
| data-folder-info | not started |
| release-channels | not started |
| i18n | Ceteris strings added in en-US and zh-CN with each feature |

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
| appearance.terminalLineHeight | not mapped yet (no Pebrel line height setting; open question) |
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
- Writes the stores into `<data>/ceteris/` (`crate::ceteris::stores`) in the Electron v1
  schemas: bookmarks (SSH folders without a server dropped, like the Electron loader),
  templates, prompts (`{version, items}` from `settings.prompts.items`), shelf, restore,
  template usage, and the whole Electron settings as `electron-settings.json` for packages
  that own settings without a Pebrel equivalent.
- Persists the mapped settings through the settings pane (table above).
- Not imported, listed in the dialog: SSH folders without a server, the Electron default
  shell id, start at sign in, the OpenRouter key (`secrets.json`), SSH servers.
- Feature packages (sidebar folders, templates, prompts, shelf, session restore) must read
  these stores; until they do, imported data waits there.
