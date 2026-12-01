# updates progress (package 8)

Branch `gpui/updates`, worktree `D:/cgpui/answers`, cargo target `D:/ceteris-gpui-target/agents-b`. Area: updates and channels (ceteris-update-check, agent-updates, release-channels, data-folder-info).

All cargo and app runs set `CETERIS_CONFIG_DIR`, `PEBREL_CONFIG_DIR`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `XDG_CONFIG_HOME`, `PI_CODING_AGENT_DIR`, `KIMI_CODE_HOME`, `COPILOT_HOME` to a temp folder.

| Feature id | Status | Where |
|---|---|---|
| ceteris-update-check | done: automatic check on stable only; status shared by all windows; dot on the settings button (sidebar layout and the tabs on top menu), which then opens About; in-app notice with Download (this channel's installer for this CPU, else the release page) and Details (Settings, About), once per version, not in windows that show Settings; Check now with the last result on the Ceteris page | `ceteris/update_check.rs`, `gpui_shell/ceteris/update_notice.rs`, `workspace/ceteris_access.rs` |
| agent-updates | channel gate added: the automatic checks and the new tab page dots run on stable only; Check now works everywhere | `gpui_shell/ceteris/agent_updates.rs` |
| data-folder-info | done: About has an update card with the status, Download vX, Release notes and Check now | `gpui_shell/ceteris/about.rs` |
| release-channels | table extended: exe, console launcher, package brand, registry key, tmux socket and Link port per channel. Build, zip and installer scripts take `-Channel`; installer identity, shortcuts, App Paths and Explorer menu keys per channel | `pebrel_settings/src/channel.rs`, `scripts/channel.ps1`, `scripts/installer.iss` |

Debug builds read `CETERIS_UPDATE_FEED_FILE` (a JSON file shaped like the GitHub `releases/latest` reply) instead of GitHub, for sandbox runs. Tests never touch the network.

## Second round (user decisions)

- Installer identity: AppId `{FEF1D54D...}` (Ceteris only since the rebrand, never Pebrel's), `Software\CeterisNext`, `Programs\CeterisNext` (`CeterisNext Beta`, `CeterisNext Dev`). `installer-migration.iss` keeps only the PATH and WSL menu helpers; nothing discovers, migrates or removes Pebrel or Nebula Terminal. `installer.tests.ps1` checks the Ceteris names and the absence of any Pebrel key, folder or migration step.
- Hooks per channel: helper `ceteris-hook.exe`, `ceteris-beta-hook.exe`, `ceteris-dev-hook.exe`; agent config files `ceteris.js` / `ceteris-beta.js` and so on, and the Antigravity group. Each channel heals and removes only entries of its own helper (`ai_hook::local::channel_tests`).
- Release feed: a release without `<brand>-v*-windows-<arch>-setup.exe` for this channel raises nothing (no notice, no dot, no release page). Unit tests plus a sandbox run with an Electron-only fake feed (`D:/cgpui/shots/updates-5-electron-feed.png`).

## Not done

- Remote and Link do not read the table yet: `remote_launch::TMUX_SOCKET` (gpui/remote) and `link::DEFAULT_PORT` (gpui/link) should become `channel::current().tmux_socket()` and `link_port()`; the remote hook helper (`ai_hook/remote.rs`, `ceteris-hook` on SSH hosts) is not per channel yet.
- The installer was never compiled (no ISCC on this machine); `installer.tests.ps1` passes its pattern checks and then needs a release build for `-ValidateOnly`, as before.
- A cargo build of beta or dev finds no hook helper unless `ceteris-hook.exe` is copied as `ceteris-beta-hook.exe` (or `-dev-`) next to the exe; packaging does the rename.
- Codex has one notify slot: the first channel to wrap it keeps it, and the others do not wrap a Ceteris wrapper.
