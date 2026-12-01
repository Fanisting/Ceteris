# answers progress (package 7)

Branch `gpui/answers`, worktree `D:/cgpui/answers`, cargo target `D:/ceteris-gpui-target/agents-b`. Area: agent answers and AI notices (show-last-answer, next-prompt, cute-notify, done-notify).

All cargo runs set `CETERIS_CONFIG_DIR`, `PEBREL_CONFIG_DIR`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `XDG_CONFIG_HOME`, `PI_CODING_AGENT_DIR`, `KIMI_CODE_HOME`, `COPILOT_HOME` to a temp folder.

| Feature id | Status | Where |
|---|---|---|
| show-last-answer | done: tab menu item writes `last-answer.md` to `<temp>/ceteris-answers/<pid>-<pane>/` and opens it beside the pane in the Ceteris viewer. Fast path: the Stop hook answer once the turn is over. Otherwise the Claude Code or Codex transcript (by the hook session id, else the newest of the folder with a warning note), read from the tail with a growing window; notes for "still working", "answer to the prompt before" and the 128 KiB cut | `ceteris/last_answer.rs`, `ceteris/last_answer_lookup.rs`, `terminal/view/ceteris_answer.rs` |
| next-prompt | recommended models added: five OpenRouter models with reason and price (shipped data, checked 2026-12-01), one click saves model and OpenRouter provider; the Providers page draft is dropped so it shows the pick | `ceteris/next_prompt/recommended.rs`, `gpui_shell/ceteris/next_prompt.rs`, `settings_pane/ceteris_rows.rs` |
| cute-notify | done: five voice cards (letter, name, blurb), two real example notifications of the picked voice with the user's name, "Send a real one in this voice" (background request, plain test and reason on failure), model row | `ceteris/push_voice_cards.rs`, `gpui_shell/ceteris/voice_cards.rs`, `gpui_shell/ceteris/agent_notices_settings.rs` |
| done-notify | done: bell button beside the model and effort buttons (alone on agents without them), ringing when on, hidden while the master switch is off, toast when turned on; "Send a test notification" row | `terminal/view/ceteris_bell.rs`, `terminal/view/ceteris_model.rs`, `gpui_shell/ceteris/voice_cards.rs` |

## Not done

- WSL tabs: the transcript lives in the distro, so only the Stop hook answer is shown (Electron reads `\\wsl$`).
- (done on gpui/updates) The answer page folder is removed when its pane closes.
- The transcript lookup does not prefer files written since the tab opened (the pane has no open time); without a hook session id it takes the newest file of the folder.
- Prices of the recommended models are a snapshot; the live `/models` list with prices is not fetched.
