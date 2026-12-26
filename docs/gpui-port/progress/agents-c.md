# agents-c progress

Branch `gpui/agents-c`, worktree `D:/cgpui/agents-c`, cargo target `D:/ceteris-gpui-target/agents-b`. Continues agents-b (see `agents-b.md`).

All cargo runs set `CETERIS_CONFIG_DIR`, `PEBREL_CONFIG_DIR`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `XDG_CONFIG_HOME`, `PI_CODING_AGENT_DIR`, `KIMI_CODE_HOME`, `COPILOT_HOME` to a temp folder.

| Feature id | Status | Where |
|---|---|---|
| model-effort | done, not tried live: bracket buttons `[model] [effort]` at the top right of a local Claude Code or Codex pane (grey = the agent's own setting); a pick relaunches the agent in the same tab: clear draft (Ctrl-K/Ctrl-U, one key per write), `/exit`, Enter only when the box reads exactly `/exit`, wait for the OSC 133 shell prompt, resume with the id the agent printed (else the hook session id, else a new `--session-id`), veil with spinner until the input box is back on a quiet screen; refused while working or blocked; toasts for each outcome. Folder picks (`ceteris_folder_models.json`) add flags to bare `claude` / `codex` starts | `ceteris/agent_model_options.rs`, `ceteris/agent_model_switch.rs`, `ceteris/folder_models.rs`, `gpui_shell/ceteris/model_effort.rs`, `terminal/view/ceteris_model.rs` |
| folder-agent-defaults-row | entry ready, not placed: `model_effort::folder_row(folder, agents, cx)` for the sidebar | `gpui_shell/ceteris/model_effort.rs` |
| skills-panel | done, not tried live: drawer panel (BookOpen icon), groups fold, rows name + first line, hover for the whole description, click opens SKILL.md through the file tree route; read on the background executor, refreshed every 15 s or when the tab changes. Entry for the sidebar: `skills::render` | `gpui_shell/ceteris/skills.rs` |
| agent-updates | done, not tried live: check loop (30 s, then 6 h), Check now and switches on the Ceteris settings page, notice with Update / Skip this version / Full reload, update runs in a visible terminal tab and the tab closes on exit 0, automatic updates after a 30 s notice and only when the agent has no tabs. Installer detection ported (npm, bun, pnpm, winget, scoop incl. shims, pipx, uv, Homebrew, self update) | `ceteris/agent_versions.rs`, `gpui_shell/ceteris/agent_updates.rs` |
| agent-full-reload | done, not tried live: confirm notice (Full reload / Update only / Cancel; warns when the agent has no resume flag), closes the agent's tabs in every window, updates, reopens each in its folder and window with resume flags, restores tab names, sends `continue` to tabs that were working once the box is back | `ceteris/agent_reload.rs`, `gpui_shell/ceteris/agent_reload.rs` |
| preset-prompts | done: edit in place (name, text, Save, Delete, Cancel) and drag to reorder, `preset_prompts::update_in` / `move_in` | `gpui_shell/ceteris/prompts.rs`, `preset_prompts.rs` |
| main-agent, user-name | done, not tried live: first start cards (main agent from installed agents, then the name card prefilled with the OS account name), settings row for the name | `gpui_shell/ceteris/profile.rs` |
| fintuner-shortcut | partial: "Set it up for me" opens the main agent in the active tab's folder, names the tab Fintuner, types the brief without Enter. The Fintuner role itself is missing from `tab_control::Role` (roles owner) | `gpui_shell/ceteris/profile.rs` |
| agent-usage-snapshot | done, not tried live: where a tab has no pick, the model and effort buttons show what the agent reported in its transcript (read every 15 s for the hook session id), then the agent's own setting in grey, as in Electron (ADR-038 keeps context and limits out of the UI; the OMC status line shows them). Reader also parses context and Codex limits | `ceteris/agent_usage.rs`, `terminal/view/ceteris_model.rs` |
| next-prompt cost chart | done, not tried live: 14 stacked bars per model with legend and day totals, under the cost total on the Ceteris settings page | `gpui_shell/ceteris/cost_chart.rs` |
| OpenRouter connect | done, not tried live: PKCE in the browser with a one shot loopback listener, key into the OpenRouter provider (Credential Manager), provider selected for suggestions | `ceteris/openrouter_connect.rs`, `gpui_shell/ceteris/openrouter.rs` |

## Entry points for other agents

- w2-sidebar: `gpui_shell::ceteris::skills::render(workspace, window, cx)` and `gpui_shell::ceteris::prompts` (`render`) for the bottom panel switch; `gpui_shell::ceteris::model_effort::folder_row(folder, &[ModelAgent], cx)` for the folder row under an opened folder.
- `NebulaWorkspace::ceteris_all(cx)`, `ceteris_terminal_views`, `ceteris_open_terminal`, `ceteris_close_pane_tab`, `ceteris_tab_name`, `ceteris_name_pane_tab`, `ceteris_open_file` in `workspace/ceteris_access.rs`.
- `TerminalView::type_when_agent_ready(line, text, submit, window, cx)` for anything that types into a freshly started agent (tour, open_tab with prompt).

## Verification

- `cargo test -p pebrel --bin ceteris --features gpui-test-support -- ceteris preset_prompts`: 84 passed (relaunch sequence with a fake pane and clock, option readers, folder store, installer detection, version compare, PATH scan, reload lines, usage parsing, PKCE incl. RFC 7636 vector, prompts update and move).
- `cargo test -p pebrel --test i18n_contract`: 24 passed. `scripts/check_architecture.py` and `check_platform_cfg.py` pass.
- `cargo build -p pebrel --bin ceteris --features pebrel/gpui-shell` builds. Sandbox run (`--new-instance`, all config dirs in a temp folder, `ai_hooks=0`) starts and draws: `D:/cgpui/shots/agents-c-start.png`. Nothing was clicked: the model buttons, veil, cards and notices were not exercised live.

## Notes

- `update_notice::start` now runs once per process with or without agent hooks (e09731b).
- Open: the first start card does not draw. Sandbox run (ai_hooks=0, fresh config, `CETERIS_EXTRA_LOG_TARGETS=ceteris -vv`) logs `profile: main agent card with [...]` and `card pushed; window now holds 1 notices` 2.5 s after start, and the process has a single visible GPUI window, yet PrintWindow captures (`D:/cgpui/shots/agents-c-cards7.png`, also after a resize that redraws the workspace) show no notice. The notice is in the Root notification list, so the gap is in how the notification layer is drawn (`toast::render_layer`, `workspace/render.rs`) or in the capture; no other toast was checked in this build.

- The shape loader does not exist yet; the model switch veil uses gpui-component's `Spinner`.
- Electron's `settings.agents.folderDefaults[]` maps to `ceteris_folder_models.json` items `{folder, agent, model, effort}` for the importer.
