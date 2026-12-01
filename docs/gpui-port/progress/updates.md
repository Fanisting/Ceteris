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

## Not done

- Remote and Link do not read the table yet: `remote_launch::TMUX_SOCKET` (gpui/remote) and `link::DEFAULT_PORT` (gpui/link) should become `channel::current().tmux_socket()` and `link_port()` after those branches merge.
- The installer was not compiled (no ISCC on this machine). `scripts/tests/installer.tests.ps1` and `package-release.tests.ps1` already failed before this branch: the first still expects Pebrel names, the second needs a release build.
- `installer-migration.iss` still points at Pebrel's uninstall key (`{61022144...}`) and `Software\Pebrel` for every channel, and the stable default folder is `Programs\Pebrel`. That belongs to the installer rebrand.
- Agent hooks: two installed channels both write `ceteris-hook` entries into the same agent configs (see `progress/settings.md`).
- The Electron releases on Fanisting/Ceteris use `Ceteris-Setup-<v>-x64.exe`; the GPUI check ignores those and offers the release page until GPUI installers are published.
