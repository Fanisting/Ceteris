# agents-b progress

Branch `gpui/agents-b`, worktree `D:/cgpui/agents-b`. Area C (agent helpers) and area I (updates).

Verification so far: `cargo check -p pebrel --bin ceteris --features gpui-shell --tests` clean for these files; `cargo test -p pebrel --bin ceteris --features gpui-test-support -- ceteris preset_prompts` 57 passed; `cargo test -p pebrel-settings ceteris` 7 passed; `cargo test -p pebrel --test i18n_contract` passed. All test runs with `CETERIS_CONFIG_DIR`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and the other agent dirs in a temp folder. Sandbox run (`--new-instance`, all config dirs in a temp folder, `ai_hooks=0`) starts and draws; screenshot `D:/cgpui/shots/agents-b-start.png` (a shell tab keeps its directory label, as intended for non agent tabs). The chip, the drawer prompts panel and the Ceteris settings rows were not exercised live: that needs clicks inside the window or a fake agent with hooks.

| Feature id | Status | Where | How verified |
|---|---|---|---|
| next-prompt | done, not tried live: chip bottom right over the terminal when Claude Code or Codex goes from working to done or idle (screen tail, once per screen); click types without Enter; dismiss; typing hides it, focus reports do not; provider, model and key from Pebrel's Providers page (`prompt_suggestions_*`, key in Credential Manager `CeterisNext/AI/<id>`), OpenAI chat protocol providers only; cost total with reset on the Ceteris settings page | `ceteris/next_prompt*`, `terminal/view/ceteris_prompting.rs`, `gpui_shell/ceteris/next_prompt.rs` | unit tests (rules, usage store, request body, reply parse) |
| frequent-prompts | done: history tails via `CLAUDE_CONFIG_DIR` / `CODEX_HOME`, cached by size and mtime, listed on the settings page, sent with each guess | `ceteris/next_prompt/frequent.rs` | unit tests with temp files |
| agent-titles | done, not tried live: "New Tab"/"新标签" until the agent reports a task, agent titles shortened to the limit, optional AI title after each turn with guide and limit (settings rows); manual names win (workspace custom name); Pebrel static titles setting still keeps directory labels | `ceteris/agent_titles.rs`, `terminal/view/ceteris_titles.rs`, `gpui_shell/ceteris/agent_titles.rs` | unit tests |
| name-commands | done, not tried live: port of `ColonTracker` on outgoing bytes in Claude Code and Codex panes; switch and list editor (`name=command;...`, four defaults) | `ceteris/name_commands.rs`, `gpui_shell/ceteris/name_commands.rs` | unit tests |
| preset-prompts | partial: drawer panel (header button, Inbox icon) on `prompts.json` from tabsmcp; click types into the focused pane (multi-line as bracketed paste in agent panes, else joined), add field, delete. Missing: edit in place, drag reorder | `gpui_shell/ceteris/prompts.rs`, `preset_prompts::remove_in` | store test; compile |
| ceteris-update-check | done: one loop per process, 20 s after start then every 6 h, toast in every window once per version, switch on the settings page; never downloads | `ceteris/update_check.rs`, `gpui_shell/ceteris/update_notice.rs` | unit tests (version compare, release parse) |
| skills-panel | domain only: groups Project/Personal/Plugin/Built in, front matter parser | `ceteris/agent_skills.rs` | unit tests with temp dirs |
| agent-wait-helpers | domain only: `agent_input_after`, `input_line_reads` (exact `/exit` before Enter), `exit_resume_id` | `ceteris/agent_model.rs` | unit tests |
| model-effort | domain only: launch and relaunch args, safe values, shell command line | `ceteris/agent_model.rs` | unit tests |
| user-name, main-agent | settings fields only (`ceteris_user_name`, `ceteris_main_agent`, asked flags; not reset by Restore defaults); the user name is appended to the update notice | `pebrel_settings/src/ceteris/profile.rs` | settings tests |
| fintuner-shortcut, agent-usage-snapshot, agent-updates, agent-full-reload | not started | | |

## Shared registry changes

- `PanelSpec` gained `icon` and `title`; registered panels get a header button in the drawer (`workspace/ceteris_access.rs::ceteris_panel_buttons`, one line in `details_panel.rs`).
- `workspace/ceteris_access.rs`: `active_terminal_view()` for Ceteris code outside the workspace module.
- `config::ceteris(cx)` accessor and `Settings::ceteris` (same lines as agents-a).

## Red line notes

- Pebrel prompt predictions (native composer adapters started through a `ceteris predict` wrapper) kept but off by default; on only with `ceteris_next_prompt_native`, which also turns the chip off.

## Open questions

- Version of the GPUI build: `CARGO_PKG_VERSION` is Pebrel's 2.5.0 while Ceteris releases are 0.4.x, so the update check will not report a newer release until the GPUI build carries a Ceteris version number.
