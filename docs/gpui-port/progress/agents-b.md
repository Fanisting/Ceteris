# agents-b progress

Branch `gpui/agents-b`, worktree `D:/cgpui/agents-b`. Area C (agent helpers) and area I (updates).

| Feature id | Status | Where | How verified |
|---|---|---|---|
| next-prompt | in progress: chip over the terminal after Claude Code or Codex finishes, click types without Enter, dismiss button, focus reports ignored; provider/model/key from Pebrel's Providers page (`prompt_suggestions_*`); Pebrel native adapters kept, default off (`ceteris_next_prompt_native`); cost total with reset on the Ceteris settings page | `ceteris/next_prompt*`, `terminal/view/ceteris_prompting.rs`, `gpui_shell/ceteris/next_prompt.rs` | unit tests (rules, usage, client body/parse) |
| frequent-prompts | in progress: history tails via `CLAUDE_CONFIG_DIR` / `CODEX_HOME`, cached by size and mtime, shown on the settings page | `ceteris/next_prompt/frequent.rs` | unit tests with temp files |
| agent-titles | in progress: "New Tab" until a task, shortened agent titles, optional AI titles after each turn with guide and limit | `ceteris/agent_titles.rs`, `terminal/view/ceteris_titles.rs`, `gpui_shell/ceteris/agent_titles.rs` | unit tests |
| name-commands | in progress: tracker port of `ColonTracker`, settings switch and list editor | `ceteris/name_commands.rs`, `gpui_shell/ceteris/name_commands.rs` | unit tests |
| ceteris-update-check | domain only: GitHub releases of Fanisting/Ceteris, version compare, installer pick | `ceteris/update_check.rs` | unit tests |
| user-name, main-agent | settings fields only | `pebrel_settings/src/ceteris/profile.rs` | settings tests |
| model-effort, preset-prompts, skills-panel, fintuner-shortcut, agent-usage-snapshot, agent-wait-helpers, agent-updates, agent-full-reload | not started | | |

## Red line notes

- Pebrel prompt predictions (native composer adapters started through a `ceteris predict` wrapper) kept but off by default; on only through `ceteris_next_prompt_native`.

## Open questions

- Version of the GPUI build: `CARGO_PKG_VERSION` is Pebrel's 2.5.0, Ceteris releases are 0.4.x, so the update check never reports a newer release until the GPUI build carries a Ceteris version.
