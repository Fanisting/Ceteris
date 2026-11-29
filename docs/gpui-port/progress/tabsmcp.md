# tabsmcp: ceteris-tabs tools, plugin and extension setup (area J)

Branch `gpui/tabsmcp`, worktree `D:/cgpui/tabsmcp`, cargo target `D:/ceteris-gpui-target/tabsmcp`.

## Done (merged into rewrite/gpui at f338494)

- `ceteris-mcp` (crate `gpui/ceteris_mcp`): MCP stdio server with the ten tools of ceteris-tabs 0.4.1, plus `ceteris-mcp hook open-written`.
- `tabctl.*` runtime methods (`pebrel_app/src/runtime_api/tab_control.rs`), role and folder registry (`tab_control.rs`), preset prompt store (`preset_prompts.rs`), Coordinator tick in the tab menu.
- Plugin `ceteris-next-tabs@ceteris-next` in `gpui/extensions`, Codex block `[mcp_servers.ceteris-next-tabs]`, packaging of `ceteris-mcp.exe` and the extensions folder.

## Package 2: rest of area J (head dddc321)

| Feature | Status |
| --- | --- |
| plugin-hooks | Done by design. The plugin ships the PostToolUse open-written hook. State hooks and the session id come from the app's own Claude Code hook install (`ai_hook`, `CLAUDE_EVENTS`, setting `ai_hooks_claude`), which covers every event the Electron plugin's agent-state and announce-session hooks sent except Elicitation and ElicitationResult. Shipping them in the plugin too would deliver every event twice. |
| codex-mcp-config | `ceteris/extensions.rs`: writes `[mcp_servers.ceteris-next-tabs]` with the real `ceteris-mcp.exe` path into `$CODEX_HOME/config.toml`, keeping the rest of the file; status for the settings row. |
| local-marketplace | `ceteris/extensions.rs`: finds the bundled `extensions` folder (install folder, else the source tree in dev builds), plugin installed check via `installed_plugins.json`, install and update lines. |
| extension-setup-card | `gpui_shell/ceteris/extensions.rs`: one-time card after the first window shows (setting `ceteris_extensions_setup_seen`), preselected by which agent homes exist; Set up writes the Codex table and types the Claude Code line into a new PowerShell tab without Enter. Settings, Ceteris has three rows: plugin status with install or update line, Codex entry status with a write button, and Open the list. |

## Not ported, for other agents

- Formula items of the card (Claude formula images, Codex formula rendering) belong to formula-claude and formula-codex; add them as more `SetupItem`s.
- The card should wait for the main agent card (ADR-042) and other first-run hints should wait for this card (`ExtensionSettings::setup_seen`).
- Elicitation and ElicitationResult hook events (agent state owner).

## Verification (package 2)

- `cargo test -p pebrel --bin ceteris -- ceteris tab_control preset_prompts`: 43 passed, with CETERIS_CONFIG_DIR, CLAUDE_CONFIG_DIR and CODEX_HOME on temp folders. The Codex writer tests write only into `tempfile` folders.
- `cargo test -p pebrel-settings`: 104 passed. `i18n_contract`: 24 passed. `test_ceteris_branding.py`: OK. `check_platform_cfg.py`: OK.
- `check_architecture.py` fails on rewrite/gpui itself (dev-dependency edge pebrel_app to pebrel_settings from a7d8e67), not on this work.
- Not run: the card and the settings rows in a live window (no screenshot taken), and a real `claude plugin install` from the typed line.

## Integration pass (2026-11-29)

- `cargo test --workspace` (sandboxed, through cargo-slot): fixed `settings_nav_*` (Ceteris page now listed) and the i18n payload budget (384 KiB).
- Sidebar: TABS list shows the selected folder's tabs (all with none selected); other windows redraw when this window's tab rows change.
- Remaining failures are not from merges: git based completion tests and one antigravity subagent test vary between runs (load and timing); `pebrel_terminal` ref tests miss the ignored `*.recording` fixtures and the ConPTY tests miss the ignored `assets/windows/conhost/` binaries (neither is in the base import); `bash_input` and `event_loop` hook frame tests failed once under load.

## Handoff: sidebar leftovers (not started, 2026-11-29)

The coordinator gave this agent six sidebar leftovers (spec: Electron dev-build, `D:/ceteris-wt-preview`). This agent's context is nearly full, so none is started. Branch `gpui/tabsmcp` at the 948589f merge (7129587) is clean. Pointers for whoever takes them:

1. Template editor in Settings, Admin Shell, env per template. Electron: `src/renderer/components/SettingsView.tsx` (template editor), `src/main/templates-manager.ts`, `templates.json` shape in ceteris-features.md (launch-templates). GPUI data side: `pebrel_app/src/ceteris/templates.rs` (overrides and custom templates). Settings rows go through `gpui_shell/ceteris/settings.rs` `ROWS`; env values blurred until hover.
2. Shelf grey box in the sidebar. Needs the sessions branch: `shelf_len` and the shelf `PANEL_ID` are not on rewrite/gpui 948589f yet (only `ceteris/tab_state.rs` mentions the shelf). Electron: ADR-036, sidebar grey box restores a shelved tab.
3. Drag resize of the sidebar bottom card, saved per window: `gpui_shell/ceteris/sidebar_bottom.rs` has `CARD_HEIGHT = 280.0` fixed; per window state lives in `folder_sidebar::SidebarState`. Electron key `ceteris.sidebar.fileTreeHeight`.
4. Main agent Change button and update dots on the new tab page: `gpui_shell/ceteris/new_tab_page.rs`; main agent from `gpui_shell/ceteris/profile.rs` (`ProfileSettings::MAIN_AGENT_KEY`, `persist`); versions from `ceteris/agent_versions.rs` (`status`, `System::installed`, the check in `gpui_shell/ceteris/agent_updates.rs`).
5. Ghost quick launch row in top tabs mode: the sidebar version is `folder_sidebar/rows.rs::ghost_row`; top strip items per pebrel-map 3.5 (`workspace/top_tabs.rs`, `top_tab_action_slot`).
6. Folder dropped onto the terminal area opens a tab there: Pebrel's drop handling is `gpui_shell/file_drop.rs`; opening a tab in a folder is `folder_sidebar::launch_default` / `open_new_tab_page`.
