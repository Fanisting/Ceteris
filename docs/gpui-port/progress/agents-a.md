# agents-a progress

Branch `gpui/agents-a`, worktree `D:/cgpui/agents-a`. Area: agent state, roles, notices (C and G).

| Feature id | Status | How verified |
|---|---|---|
| agent-phase | done (on Pebrel's lifecycle) | unit tests `ceteris::agent_phase`, `ai_hook::lifecycle::hook_screen` |
| agent-wave | done | unit tests `ceteris::agent_wave`; sandbox screenshot pending |
| choice-notice | done (w4-look): Ceteris wording, Go to tab, card leaves when the agent continues or the tab is shown; "Options" opens the wide panel (option A): the prompt as drawn with the agent's colours, one button per option, Type something field, chat message, Next page, closes when the prompt is gone. Answers in stages with a screen re-read before each (`terminal/view/ceteris_choice.rs`) | unit tests `ceteris::choice_prompt` (12 Electron fixtures), GPUI test `gpui_shell::ceteris::choice_panel`; no sandbox shot (needs a live agent) |
| celebrations | done: burst, and the title bar pebble (w4-look: doze, watch, smile 2 s; settings row) | unit tests `ceteris::celebration`, `ceteris::pebble`; shot look-pebble.png |
| roles | done except the coordinator row: Role submenu (Worker, Coordinator, Fintuner) on `tab_control::set_role`, Fintuner added to `Role` (controls tabs), tab renamed after the role and named back as Worker, roles and bells restored through `TabSession.ceteris` (cold restore and shelf), Fintuner shortcut sets the role. The coordinator row (w4-look) shows the folder's role tabs as pills above TABS (shot look-coordinator-row.png) | unit tests `workspace::tab_role`, `ceteris::tab_state` |
| coordinator-tour | partial (w4-look): step logic ported, corner bubble with progress dots, Next, skip for other agents, Later, Don't show again (`ceteris_coordinator_tour_seen`), pastes the example job and the Fintuner brief without Enter; no animated cursor or spotlight | unit tests `ceteris::coordinator_tour`; shots look-tour-intro.png, look-tour-row.png |
| show-last-answer | adapted: tab menu "Show last answer" opens Pebrel's answer reader (answer from the Stop hook); no transcript lookup yet | build only |
| toasts | covered by Pebrel's toast layer (`gpui_shell/toast.rs`) | |
| done-notify | done: tab menu bell ("Notify when done"), 1.5 s settle, prompt or 5 s turn, not while the window is in front, master switch; Pebrel's notifications for every agent kept behind a setting, off | unit tests `ceteris::done_notify` |
| cute-notify | done: five voices, include-answer switch, OpenRouter key from the provider store, 5 s timeout, plain text fallback, sticker count per day | unit tests `ceteris::push_voice` |

## Design notes

### agent-phase
One source of state stays Pebrel's `ai_hook::lifecycle::AgentActivity` (hook > title > screen,
all agents Pebrel knows). Ceteris adds, without a second reducer:
- `ai_hook/lifecycle/hook_screen.rs`: the two screen duties of ADR-063 under full Claude Code
  hooks (hook blocked ends after the prompt was seen and then missed twice; hook working ends
  after two idle reads, the Esc interrupt that sends no Stop). Claude only.
- `agent_detection/claude.toml` rule `spinner_ellipsis_working`: Claude Code 2.1.3xx shows no
  "esc to interrupt"; its spinner line ("✻ Cogitating… (5s · ↓ 24 tokens)") now reads as working.
- `ceteris/agent_phase.rs`: phase projection, work kind (generating, tool, waiting) and pace
  from the spinner and tool header, and the unseen done dot (`PhaseTracker`), fed by
  `terminal/view/ceteris_phase.rs` from the 1 Hz agent watchdog.
- `workspace/ceteris_agents.rs`: done dot and completion tick hidden once the tab was shown
  (Pebrel brought them back each time you left the tab).

### agent-wave
`ceteris/agent_wave.rs` (shape and easing, from Electron `AgentWave.tsx`) and
`gpui_shell/ceteris/agent_wave.rs` (canvas path, keyed per tab state, frames only while the
line moves). Drawn under the tab row in both top tabs and the sidebar. Blocked tabs get a
breathing warning line. Reduced motion: still line.

### Notices
Settings in `pebrel_settings/src/ceteris/agent_notices.rs`, rows on the Ceteris settings page
(`gpui_shell/ceteris/agent_notices_settings.rs`). The GPUI `config::Settings` global carries
`ceteris` so frame paths read Ceteris settings without disk access.

## Red line conflicts (kept, default off)
- Pebrel sends a system notification for every agent turn and question in a background tab
  (with choice buttons). Ceteris notifies only belled tabs. Kept behind
  `ceteris_notify_all_agents`, off.

### Hooks
Claude Code hook list gains `Elicitation` (NeedsAttention, input) and `ElicitationResult`
(ends the wait), so MCP questions block the tab and raise the decision notice.

## Open questions
- Coordinator row above the tab bar: Electron shows role tabs in their folder's row; the
  GPUI build has no sidebar folders on this branch yet.
- `settings_pane::tests::settings_nav_*` fail on rewrite/gpui itself since the Ceteris page
  has rows (expected section 13 hidden); not caused by this branch.
