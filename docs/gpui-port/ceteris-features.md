# Ceteris feature inventory for the GPUI port

Source of truth: Electron app on branch `dev-build` (worktree `D:/ceteris-wt-preview`, head `eb4fd7c`, 2026-11-27). Covers every feature page in `features/` (67 pages), the ADR list and version table of `docs/软件定义书.md` (ADR-001 to ADR-064; ADR-043 to 046 are the abandoned WinUI Reactor rewrite and are not on dev-build; ADR-065 Mica and ADR-066 glyph/font options are pending and not built), `docs/ipc-protocol.md`, `docs/ceteris-link-protocol.md`, `docs/键盘交互规范.md`, and the `src/` tree.

Paths below are relative to the Electron repo root. `M:` = `src/main/`, `S:` = `src/shared/`, `R:` = `src/renderer/`, `C:` = `src/renderer/components/`, `X:` = `extensions/`. "Port" gives difficulty S/M/L for a Rust GPUI rewrite on Windows. Behaviour marked macOS/Linux only is noted and can be skipped.

## Totals per area

| Area | Features |
| --- | --- |
| A. Terminal and tabs | 17 |
| B. Sessions, folders and sidebar | 8 |
| C. Agents and AI features | 20 |
| D. File tree, file viewer and editors | 15 |
| E. Remote: SSH, SFTP, tmux, Ceteris Link | 15 |
| F. Themes, look and animations | 8 |
| G. Notifications | 3 |
| H. Settings and data | 7 |
| I. Updates and release | 4 |
| J. Plugins, MCP and hooks | 6 |
| K. Misc and system integration | 6 |
| **Total** | **109** |

## Data folder layout (must stay importable)

Data dir name comes from the Electron app name: stable `%APPDATA%\Ceteris\`, beta `%APPDATA%\Ceteris Beta\`, dev `%APPDATA%\Ceteris (dev)\`, portable `%APPDATA%\Ceteris (portable)\`. Pre 1.5 data lived in `%APPDATA%\EasyTerm\`. All JSON stores go through `M:persistence.ts` `JsonStore`: debounced 500 ms, write temp, fsync, rename; previous copy kept as `<name>.bak`; on parse failure load `.bak`, then defaults; `version: 1` everywhere, unknown version refused.

| File | Format (types in `S:types.ts` unless noted) |
| --- | --- |
| `settings.json` | `Settings` v1: `appearance` (theme id, windowStyle, language system/zh-CN/en-US, terminal font family/size 8..24/line height 1.0..2.0, uiFontFamily, uiZoom 0.75..1.5, macOSTrafficLightHoverSymbols, hideTopTabBar, celebrations, pebble, legadoSeedColor, legadoPaletteStyle, legadoContrast), `windowDefaults` {width,height,x,y,maximized}, `shell` {defaultShellId, newTerminalShellPolicy}, `behavior` (startupBehavior, autoStart, confirmOnQuit, selectOnCopy, terminalRightClick menu/paste, quickLaunch[], quickLaunchTipSeen, remoteSetupGuideSeen, mainAgent, mainAgentAsked, userName, userNameAsked, bracketedPaste, autoCheckUpdates, autoCheckAgents, autoUpdateAgents, shelveIdleAfterHours, restoreTabsOnLaunch), `systemIntegration.explorerOpenIn`, `advanced` (logLevel, activeIdleThresholdSeconds, includeSshConfig, enableControlMaster, terminalRenderer), `extensions` (claudeMathImages, terminalMath, tabControlGuideSeen, setupSeen, colonCommands {enabled, commands[]}), `ai` (legacy provider/apiKey/baseURL/model, nextPrompt {enabled,keySaved,baseURL,model}, tabTitles {enabled,guide,maxChars}, statusRecheckEnabled, statusRecheckSource), `link` (hostEnabled, hostBindAddress, hostPort, hostToken plaintext, savedHosts[] {id,label,host,port,token plaintext,autoConnect}), `agents.folderDefaults[]`, `prompts.items[]`, `notifications` {enabled, ai {enabled, voice, model, includeAnswer}}. Old files are deep merged with defaults; a stray plaintext OpenRouter key is migrated to secrets.json on start. |
| `bookmarks.json` | `{version, paths: PersistedBookmark[] {id,path,kind?,sshProfileId?,tags?,displayName?,defaultTemplateId?,addedAt}, tagColors?}`. Missing `kind` = local; ssh entry without profile id is dropped on load. Path id: local = normalized path, ssh = `ssh:<profileId>:<remotePath>`. |
| `recent.json` | `{version, paths: {path,kind?,sshProfileId?,lastUsedAt,useCount}[]}`. Legacy (recent category removed in ADR-015), still loaded. |
| `templates.json` | `{version, defaultTemplateId, templates: Template[] {id,name,icon,isBuiltin,command,args[],env{},shellFirst,postExitAction close_session/keep_shell/hold,hidden?}}`. Built-in ids fixed (`shell`, `claude-code`, `codex`, ...). |
| `ssh-profiles.json` | `{version, profiles: SshProfile[] {id,name,host,port,username,authType agent/keyFile/password,keyFilePath?,passwordEncrypted? (safeStorage base64),defaultRemoteCwd?,proxyJump?[],tmuxMode,tmuxSessionName,tmuxSessionPolicy,tmuxOnMissing,addedAt}}` |
| `known-hosts-history.json` | `{version, entries: [{host, timeline: [{fingerprint,keyType,firstSeenAt}]}]}` |
| `secrets.json` | `{version, nextPromptKey?}` OpenRouter key encrypted with Electron safeStorage (DPAPI protected AES key in Chromium `Local State` `os_crypt.encrypted_key`, ciphertext prefixed `v10`, AES-256-GCM). Importer must replicate to decrypt; else ask the user to reconnect. Same for SSH `passwordEncrypted`. |
| `next-prompt-usage.json` | Running cost and per day per model cost of next prompt calls (`M:next-prompt-usage.ts`). |
| `template-usage.json` | `{version, entries[] (max 64)}` click counts per new tab button, key `templateId` or `shell:<shellId>` (`S:template-usage.ts`). |
| `shelf.json` | `{version, entries: ShelfEntry[] (max 100)}` {id, sessionId, pathId, templateId, displayName, cwd, createdAt, lastActivity, resume id, reason 'idle'/'manual'/'restore', role...} (`S:shelf.ts`). |
| `restore.json` | `{version, savedAt, tabs: RestoreTab[] (max 60)}` {pathId, templateId, displayName, keepName, role, cwd, originalCwd, createdAt, lastActivity, agent resume id, notifyOnDone, model/effort...} (`S:session-restore.ts`). Written 1 s after any tab change and every minute. |
| `themes/*.css`, `themes/_template.css` | User themes (ADR-026). id `custom:<file slug>`. |
| `extensions/terminal-look.json` | Terminal colours and cell aspect for the latex-math plugin (ADR-019). |
| `askpass/<hash>.exe` | Compiled SSH_ASKPASS helper (csc.exe, C# source in `M:platform/askpass-helper-source.ts`). Regenerable. |
| `logs/<channel>-YYYY-MM-DD.log` | Daily rolling, 7 days. Regenerable. |
| `session-data/` | Chromium profile. Holds renderer `localStorage` (leveldb): `ceteris.fileTree.pins` (file tree pins, JSON), `ceteris.textDraft.v1:<key>` (unsaved editor drafts), `ceteris.sidebar.{width,segment,folderLayout,fileTreeOpen,bottomPanel,fileTreeHeight,skillsFolded}`, `ceteris.link.tutorial-seen`. Only pins and drafts are worth importing. |

Outside the data folder: `%TEMP%\ceteris-answers\<sessionId>\last-answer.md`, `%TEMP%\ceteris-paste\<sessionId>\`; remote `~/.cache/ceteris/paste/<tab>/`; `~/.codex/config.toml` block `[mcp_servers.ceteris-tabs]` written by Ceteris; one instruction line appended to `~/.codex/AGENTS.md` (Codex formula button); Claude Code plugins installed from the local marketplace `<install>\resources\extensions`; registry `HKCU\Software\Classes\Directory\shell\Ceteris` and `...\Directory\Background\shell\Ceteris` (Explorer menu), autostart Run key; MSIX sparse package for the Win11 menu.

Export formats: settings archive `{format: 'ceteris-archive' (reader also accepts 'easyterm-archive'), version: 1, ...}` one JSON (`cmd:settings:export/import`); data bundle folder `{manifest.json (format 'ceteris-export' v1), ceteris.json (the archive), tabs.json, optional copies of ~/.claude {projects,file-history,history.jsonl} and ~/.codex {sessions,archived_sessions,session_index.jsonl,history.jsonl,thread_history_1.sqlite}}` (`M:data-bundle.ts`).

Wire contracts that live outside the app and must keep working: the tab control pipe (ipc-protocol appendix D, used by the installed ceteris-tabs plugin), env vars `CETERIS_CONTROL_PIPE`, `CETERIS_CONTROL_TOKEN`, `CETERIS_CONTROL_NODE` (plugin runs `${CETERIS_CONTROL_NODE:-node}` with `ELECTRON_RUN_AS_NODE=1`), the Ceteris Link wire (`LINK_PROTOCOL_VERSION = 2`, carries Electron IPC `cmd:*`/`evt:*` JSON verbatim), shell hook OSC 1337 `CurrentDir`, remote tmux socket names `ceteris`, `ceteris-beta`, `ceteris-dev`.

## Red lines (docs/软件定义书.md ch. 2, 7.1, 13.2; AGENTS.md)

Principles: (1) Path is stable, Session is cheap, UI is temporary. (2) Never make the user type a path; paths are clicked or dropped. (3) Minimise user decisions; automate what can be automated. (4) The app is decoupled from windows: closing any window never affects sessions; all windows are equal.

Never do:
- In-app shortcuts outside the terminal key table (ch. 7.2.2): no Ctrl+T, Ctrl+W, Ctrl+Tab, Alt+1..9, menu accelerators, vim/emacs modes. Every unlisted key goes to the PTY.
- Global hotkeys.
- A text box to type a path (or a command box).
- A "main window" or any window with special status.
- A confirm dialog when closing a window (only exception, Linux: last window with live sessions, ADR-013; not relevant on Windows).
- Project / Workspace / Repo container layers.
- Cross session context accumulation, kanban, workstreams.
- A built-in AI assistant or chat UI (agents do agent work; read-only pages like Show last answer are fine).
- Remote SSH "session management" as a product focus (SSH terminals exist, but no file manager: no remote edit, upload, delete, drag upload; only exception is image paste writing into `~/.cache/ceteris/paste`).
- A general purpose file editor or IDE features (formatting, completion, go to definition). Light editing of txt, json, md, tex and the code list in `S:code-files.ts` is allowed.
- A Save button for settings (settings apply instantly).
- X11 forwarding, VPN integration, GUI forwarding.
- Restarting an exited session (make a new one in the same path).
- Automatic download or install of Ceteris updates; system (OS) notifications for Ceteris updates (in-app only).
- Never install tools on the user's behalf (linters show the install command only).
- Never erase files for good (delete = Recycle Bin).
- Never press Enter for the user when Ceteris types into an agent (name: commands, preset prompts, extension setup, coordinator tour prompts), except explicit agent tool calls (`send_input` submit) and the ADR-037 auto `continue`.

---

## A. Terminal and tabs

### term-core: terminal emulator and input
- Does: xterm.js per session view. ANSI and truecolor, modern Unicode width rules shared by renderer and main headless terminal (`S:terminal-unicode-width.ts`), clickable URLs (open in system browser only for http(s)). Copy on select (default on), right click = menu (Copy, Paste, Clear, Search) or direct paste (setting). Bracketed paste on by default (setting, for cmd users). Ctrl+Wheel changes font size globally (8..24, synced to all windows). Renderer setting auto/webgl/dom (applies to new tabs). Cursor shape: exited session shows a solid underline that never blinks.
- Key table (only authority, `S:terminal-keybindings.ts`, `docs/键盘交互规范.md`): Copy = Ctrl+C with selection, Ctrl+Shift+C, Ctrl+Insert (all clear the selection so the next Ctrl+C is SIGINT); Paste = Ctrl+V, Ctrl+Shift+V, Shift+Insert (one paste path); Ctrl+F search; Esc closes the top overlay via an overlay stack, else goes to PTY. During IME composition every key passes through. Terminal input hidden and inert during scrollback replay.
- IME fixes: delayed clear of the helper textarea after compositionend (Chinese punctuation flushing history), composition position lock (`S:ime-textarea-workaround.ts`, `S:ime-composition-position-lock.ts`, probe ring for diagnostics).
- Auto replies filtered so terminal query responses are not written back as user input (`S:terminal-input-filter.ts`).
- Src: `C:TerminalView.tsx`, `R:clipboard.ts`, `R:focus.ts`, `S:terminal-keybindings.ts`, `S:ui-overlay-stack.ts`. Docs: 软件定义书 5.1.4, 7.2.2; 键盘交互规范.
- Data: settings.appearance.terminal*, behavior.selectOnCopy, terminalRightClick, bracketedPaste, advanced.terminalRenderer.
- Port: L. Pebrel's terminal widget replaces xterm.js; keep the key table exactly and the IME rules.

### pty-sessions: PTY sessions owned by the app process
- Does: Main process owns every PTY (node-pty). Session states active / idle / exited (idle after `advanced.activeIdleThresholdSeconds`, default 2 s; 1.5 s startup grace). Exited tabs stay with full scrollback, grey dot, exit code; no restart. Close = kill (ConPTY kills at once). Scrollback is a headless xterm per session serialized for replay (SerializeAddon); a new owner window gets a snapshot then live output with seq numbers. Output batched 8 ms, leading edge for the first chunk after idle.
- Env: per tab `CETERIS_CONTROL_PIPE`, `CETERIS_CONTROL_TOKEN`, `CETERIS_CONTROL_NODE`; Windows env normalisation (expand `%SystemRoot%` in registry PATH, canonical SystemRoot/windir) in `M:platform/windows-env.ts`; refreshed PATH from registry so newly installed tools are found.
- Src: `M:session-manager.ts`, `M:pty-utils.ts`, `M:sync-output.ts`, `M:output-ring.ts`, `M:screen-runs.ts`. Docs: 软件定义书 4, 8.3, 11.2; ADR-004, 005, 008.
- Port: L (core). Windows: ConPTY via bundled OpenConsole (see conpty-speed).

### shell-hooks-cwd: OSC 1337 cwd tracking and shell busy state
- Does: Shell hooks injected without touching dotfiles: pwsh wraps `prompt`, cmd puts OSC in `PROMPT`, Git Bash `--rcfile bash.sh`, WSL via login shell. Hook emits OSC 1337 `CurrentDir=` at each prompt. A session never changes folder; when cwd differs from its folder the tab shows a warning icon with the real cwd tooltip (ADR-008). The prompt report also marks `shellBusy` false; Enter marks it true (Running filter, ADR-023). OSC 0/1/2 titles parsed for agent titles. Process cwd polling fallback is a stub on Windows.
- Src: `src/shell-hooks/{pwsh.ps1,cmd.bat,bash.sh,zsh.sh,fish.fish}`, `M:osc1337-parser.ts`, `M:platform/windows.ts` (`buildShellLaunchParams`). Docs: 5.1.8, 12.5, ADR-003, ADR-008.
- Port: M. Reuse the hook files unchanged (they are the wire). Keep `__ceteris_emit_cwd` names.

### launch-templates: Shell, 22 agents, custom templates
- Does: New tab list: shells detected (pwsh > powershell > cmd > Git Bash > WSL and each WSL distro `wsl:<distro>` from `wsl -l -q`, docker distros hidden), Admin Shell (Windows: inline if Windows sudo inline mode, else elevated separate window), and 22 agent templates: Claude Code, Codex, OpenCode, Gemini CLI, GitHub Copilot, Cursor, Aider, Pi, Oh My Pi, Qwen Code, Amp, Crush, Kimi CLI, Goose, Droid, Kiro CLI, Cline, Auggie, Kilo Code, CodeBuddy, Qoder CLI, Letta Code. Local folders show only agents whose command is on PATH (`cmd:agent:list-installed`, refresh button); SSH/WSL folders show all. Custom templates: name, icon (emoji), command, args, env (values blurred until hover), shellFirst, postExitAction (close / keep shell / hold), hidden flag, one default template. Built-ins editable but not deletable. Default shell setting and "default or last used" policy.
- Src: `M:templates-manager.ts`, `C:SettingsView.tsx` (template editor), `C:launch-options.ts`, `M:platform/windows.ts`, `M:agent-versions.ts` (`AGENT_UPDATE_SPECS`). Docs: features/launch-templates.md, 6.6.3, ADR-034, version row 1.50.
- Data: templates.json, settings.shell.
- Port: M. Windows: sudo detection, WSL distro list, Git Bash paths.

### new-tab-page: empty folder page
- Does: Folder with no selected tab shows the launch page: greeting line "Hi <name> · good morning/afternoon/evening" (12 / 18 h), Shell section, Agents section with main agent as a full-width card with Change, yellow dot on agents with updates (click = update / full reload dialog), frequent buttons animated (3+ clicks in 30 days, top 3, favourite star; order never changes), refresh button. Clicking a button counts usage.
- Src: `C:MainPane.tsx`, `S:template-usage.ts`, `M:template-usage.ts`, `S:main-agent.ts`, `S:user-name.ts`. Docs: ADR-034, ADR-042, ADR-052.
- Data: template-usage.json, behavior.mainAgent, behavior.userName.
- Port: M.

### ghost-tab: quick launch strip
- Does: Dashed "ghost" tab at the end of the tab strip with icons of quick launch agents (default Claude Code and Codex, main agent first, hidden when not on PATH), then the + button (opens new tab page). One click opens that agent in the selected folder. First run bubble under + ("Got it" or first use dismisses it in every window, waits for the extension setup card).
- Src: `C:GhostTab.tsx`, `C:useQuickLaunch.tsx`, `C:QuickLaunchTip.tsx`, `C:QuickLaunchSettings.tsx`, `S:quick-launch.ts`. Docs: features/ghost-tab-quick-launch.md.
- Data: behavior.quickLaunch[], behavior.quickLaunchTipSeen.
- Port: S.

### tab-bar: tab strip and tab menu
- Does: Tabs of the selected folder: state dot, template icon, name, close on hover; tabs held by other windows greyed on the right, click focuses the owner window. Overflow scroll buttons. Active tab = solid down triangle on its top edge (bottom edge reserved for wave and approval bar). Tab and sidebar row share one context menu (`C:sessionContextMenu.ts`): Rename (manual names never overwritten; "clear manual rename" exists), Role submenu, Show last answer, Copy initial path, Copy cwd, Copy PID, Show in Explorer, Open in new window, Open in focus mode window (simpleMode: no sidebar), Put in the shelf, Close. Option to hide the top tab bar (`appearance.hideTopTabBar`). Coordinator row above tabs (see roles).
- Src: `C:MainPane.tsx`, `C:sessionContextMenu.ts`, `C:ContextMenu.tsx`. IPC `cmd:session:rename`, `clear-manual-rename`, `open-in-new-window`, `export-scrollback`, `clear-scrollback`.
- Port: M.

### split-panes: split layouts and resize
- Does: Layout picker bottom right: 1, 2, 3 (one big plus two), 4 grid panes; each pane shows a session of this window (`cmd:session:set-pane-sessions`). Dividers draggable (min 120 px each side), double click resets to half; in 3-pane layouts the short line moves only the two small panes; in grid both lines move all four. Ratios per window, memory only; terminals refit after pause. No shortcuts. The same bottom row shows the selected agent tab's model/effort buttons and bell.
- Src: `S:pane-layout.ts`, `C:PaneDividers.tsx`, `C:PaneLayoutBar.tsx`. Docs: features/split-pane-resize.md, 软件定义书 6.4.
- Port: M.

### multi-window: equal windows, single owner
- Does: Any number of windows (0..N), all equal, numbered "Window N" per run (never reused). A session has 0 or 1 owner window; non-owners see it greyed and clicking focuses the owner; unowned sessions are claimed on click (`cmd:session:claim/release/focus-owner`). Closing a window releases its sessions, never asks. Window bounds remembered (last closed window, multi-monitor fallback). Per window state: selected folder, selected session, expanded folders, pane layout, recent sessions, PDF view mode. Global: folders, sessions, settings.
- Src: `M:window-manager.ts`, `R:store.tsx`, `M:ipc.ts`. Docs: ch. 4, 5.1.5, 7.4, 8.4; ADR-005, 006.
- Data: settings.windowDefaults.
- Port: L (GPUI multi-window in one process; ownership rules must hold).

### tray-lifecycle: tray, single instance, quit
- Does: Windows tray icon always present (two states active/default, tooltip "Ceteris: N sessions"). Left click focuses last active window or opens one. Menu: New window, Show all windows, Close all windows, Running sessions submenu (click opens and focuses), Settings, Quit Ceteris (confirm if sessions run and `confirmOnQuit`). Single instance lock: second launch opens a new window (argv may carry a folder from Explorer). Startup behaviour open-window / tray-only; autostart. uncaughtException keeps the process alive. Shutdown: persist then kill PTYs. Channel label in title bar, taskbar and tray.
- Src: `M:tray.ts`, `M:index.ts`, `M:argv-utils.ts`. Docs: 6.5, 7.4, ADR-011.
- Data: behavior.startupBehavior, autoStart, confirmOnQuit.
- Port: M. Windows: AppUserModelID `com.fanisting.ceteris` (beta `.beta`) for toasts.

### search-paste-drop: terminal search, paste guard, folder drop
- Does: Ctrl+F search bar with current/total count, Enter next, Shift+Enter previous, Esc close. Multi-line paste asks for confirmation with line count and 200 char preview (single line pastes are silent). Large paste warning and ESC detection in the one paste handler. Dropping a folder on the terminal area opens a new tab there (default template); dropping files types their paths.
- Src: `C:TerminalView.tsx`, `C:path-drag.ts`. Docs: features/terminal-search-and-paste-guard.md, 7.3.
- Port: S/M.

### output-flow: responsive terminals under heavy output
- Does: Main counts bytes sent to the owner window; window acks in ~5 KB steps (`cmd:session:ack-output`). Over ~100 KB unacked, main holds output (PTY never paused); release when ack < 5 KB; over 1 MiB drop backlog and send `evt:session:output-resync` so the terminal replays the snapshot. No holding for unowned sessions, before first ack, and watchdog release after 2 s. DEC 2026 synchronized output frames (Claude Code, Codex redraws) never split, held at most 50 ms or 256 KiB, with the cursor move after them.
- Src: `M:output-flow-control.ts`, `S:output-flow.ts`, `M:sync-output.ts`, `S:replay-rounds.ts`. Docs: features/output-flow-control.md, ADR-051.
- Port: M (simpler in-process, but keep sync frame atomicity and Link behaviour).

### conpty-speed: bundled ConPTY and idle cursor
- Does: All Windows terminals use bundled OpenConsole (node-pty 1.23), about 2.8x faster bulk output. Main answers OpenConsole's first DA1 (`ESC[c` in first 256 chars) with `ESC[?1;2c` and strips it, so startup is not stalled 3 s; later DA1 go to the terminal. Cursor blinks only 8 s after last output, key or focus (`CURSOR_BLINK_IDLE_MS`), DECSCUSR still honoured. Perf script `npm run perf:baseline`.
- Src: `M:conpty-handshake.ts`, `S:cursor-blink-idle.ts`, `scripts/perf-baseline.mjs`. Docs: features/terminal-speed.md, ADR-061.
- Port: S if Pebrel already ships OpenConsole; Windows only.

### session-restore: reopen tabs at launch
- Does: On by default. restore.json kept current (1 s debounce, plus every minute) so installer kills and crashes are covered. On launch: shells and built-in agents reopen in place; Claude Code `claude --resume <id>`, Codex `codex resume <id>` (id from plugin SessionStart hook, else the transcript file the tab wrote; unknown = fresh, never guess); OpenCode, Gemini CLI, Copilot, Cursor, Aider resume latest only when they were the only tab of that agent in the folder; custom commands, SSH and Admin Shell go to the shelf (reason restore). Names, roles, bells restored; last viewed tab shown in the first window. Unsent input and pending approvals not saved. Max 60 tabs. Per channel file.
- Src: `M:session-restore.ts`, `S:session-restore.ts`, `M:agent-resume.ts`. Docs: features/reopen-tabs-at-launch.md, ADR-039.
- Data: restore.json, behavior.restoreTabsOnLaunch.
- Ext: Claude transcripts `~/.claude/projects/<slug>/<id>.jsonl` (CLAUDE_CONFIG_DIR), Codex `~/.codex/sessions/YYYY/MM/DD/rollout-*-<id>.jsonl` (CODEX_HOME).
- Port: M.

### tab-shelf: idle tabs shelved
- Does: Setting off by default; 1, 3, 5 h or 1, 3, 5 days without output/keys. Process killed, tab slides into a grey box at the left of the tab row; manual "Put in the shelf". Never shelves a working agent, a Coordinator/Fintuner, or a tab a window shows. Box popover: icon, name, folder, age; click restores in this window (agents resume conversation, shell reopens in folder), x forgets, Clear empties. Max 100, survives restart.
- Src: `M:shelf-manager.ts`, `S:shelf.ts`, `C:ShelfBox.tsx`. IPC `cmd:shelf:put/restore/remove/clear`, `evt:shelf:changed`. Docs: features/tab-shelf.md, ADR-036.
- Data: shelf.json, behavior.shelveIdleAfterHours.
- Port: M.

### admin-wsl-shells: Admin Shell and WSL details
- Does: Admin Shell template (Windows only): Windows sudo inline mode runs in tab, else UAC elevated external window. WSL tabs: per distro shell ids, `/mnt/<drive>` path mapping for drops and image paste, transcripts read via `\\wsl$\<distro>\...` (Show last answer), shell id remembered per session (`SessionManager.getShellId`).
- Src: `M:platform/windows.ts`, `C:launch-options.ts`, `M:last-answer-lookup.ts`. Docs: launch-templates.md, ADR-062, ADR-064.
- Port: M. Windows only.

### terminal-extensions-render: inline images and title handling
- Does: When the Claude formula images extension is on: iTerm2 inline image protocol (OSC 1337 File=) drawn in terminal, XTVERSION answers "iTerm2 3.5.0", Claude Code placeholder cells blanked in main (`M:placeholder-filter.ts`), LATEX_MATH_* env vars with theme colours and cell aspect. Detail in D/formula-claude.
- Src: `R:inline-images.ts`, `M:claude-math-images.ts`. Docs: ADR-019.
- Port: L (image protocol in the terminal widget).

## B. Sessions, folders and sidebar

### folder-list: one folder list
- Does: Single sidebar list of folders (bookmarks) plus folders that only have running tabs (temporary). Add via + (folder picker) or drag from Explorer; any folder where a tab opens stays. Rename (inline), reorder by drag, default template per folder (double click launches it), remove. Same-name folders get a parent suffix. Unreachable folders greyed with warning, never auto removed (startup scan). Local / Remote segment at top. Expand a folder to see its sessions (state dot, icon, name, "held by other window" fade and arrow).
- Src: `M:path-manager.ts`, `C:Sidebar.tsx`, `S:path-display.ts`, `S:path-invariants`, `S:remote-path.ts`. IPC `cmd:bookmark:*`, `cmd:path:remove-from-recent`. Docs: features/folder-list-and-tags.md, ADR-015, 6.2.
- Data: bookmarks.json, recent.json (legacy), localStorage ceteris.sidebar.segment, width.
- Port: M. Windows: default bookmark seeds from adapter.

### folder-tags: coloured tag filters
- Does: Folders get coloured tags shown as dots; tag bar on top of sidebar; click a dot filters (multi-select narrows), right click renames or recolours; tag colour derived from name unless picked. Tags never touch files.
- Src: `S:path-tags.ts`, `C:TagEditor.tsx`. IPC `cmd:bookmark:set-tags/set-tag-color/rename-tag/delete-tag`. Docs: ADR-015.
- Data: bookmarks.json paths[].tags, tagColors.
- Port: S.

### folder-blocks: pebble view
- Does: Toggle list vs blocks in Folders header. Each folder a symmetric capsule as wide as its name, wrapping like words, one status dot per terminal up to 5 then +N. Current folder outlined (no fills). Click opens that folder's terminals under a back row (back, name, tag dots, terminal button). Menus, tags, drag behave the same.
- Src: `C:Sidebar.tsx`, `R:styles/*`. Docs: features/folder-blocks.md, 6.2.4a.
- Data: localStorage `ceteris.sidebar.folderLayout`.
- Port: S.

### status-filters: Running and Needs you
- Does: Two fixed filters at the start of the tag bar. Running: agents working, shells from Enter until the next prompt report (typing at a prompt does not count). Needs you: tabs that finished a round not yet seen (agent turn or shell command) plus Claude Code/Codex tabs at an approval or choice prompt; opening the tab clears it. Filter shows only matching folders, expanded with matching tabs; combinable with tags; not editable.
- Src: `S:session-status.ts`, `C:Sidebar.tsx`. Docs: features/status-filters.md, ADR-023.
- Port: S (given agent phase and shellBusy).

### back-chip: back to the last session
- Does: Chip left of Running: `↶ <session> · <folder>`; click toggles between last two sessions (any folder, focuses owner window, switches to remote list for remote folders); on new tab page goes to last viewed. Per window, memory only, closed sessions skipped, hidden when empty. No shortcut.
- Src: `S:recent-sessions.ts`, `C:Sidebar.tsx`. Docs: features/back-to-last-session.md, ADR-049.
- Port: S.

### sidebar-bottom-panel: file tree, skills, prompts switch
- Does: Bottom of sidebar: buttons (prompts bubble, skills sparkles, file tree) all 32 px like split buttons; only one card open at a time, sharing a resizable height; settings gear. Sidebar width draggable.
- Src: `C:Sidebar.tsx`. Data: localStorage ceteris.sidebar.{fileTreeOpen,bottomPanel,fileTreeHeight,width}.
- Port: S.

### session-row-behaviour: sidebar session rows
- Does: Click: own session shows, other window's focuses it, unowned is claimed. Same context menu as tabs, inline rename. Status dot colours, done dot until seen, warning breathe when blocked. Drag a folder row to the terminal area opens a tab.
- Src: `C:Sidebar.tsx`, `C:sessionContextMenu.ts`. Docs: 6.2.3.
- Port: S.

### folder-agent-defaults-row: per folder model rows
- Does: See C/model-effort (folder row `CC [Opus] [high]` under an opened folder).
- Port: covered in C.

## C. Agents and AI features

### agent-phase: one source of agent state
- Does: Per tab `agentPhase` working / blocked / done, plus `agentWork` (generating / tool / waiting) and `agentPace` (0.25..1). Owner order: hooks (ceteris-tabs 0.4.1 `agent-state` events) > terminal title markers (Claude ◐/◑ working, ✳ idle only after the title moved once; Codex "[ ! ] Action Required") > screen text rules on the headless screen tail (Claude Code and Codex prompt shapes, approval boxes, AskUserQuestion choices). Hook mapping in `hookEffect`: UserPromptSubmit/PreToolUse -> working; AskUserQuestion PreToolUse, PermissionRequest, Elicitation, Notification permission_prompt/elicitation_dialog -> blocked; Stop/StopFailure -> done; PostToolUse(Failure)/ElicitationResult only clear blocked; idle_prompt only ends working; SessionStart owns (compact keeps phase), SessionEnd releases. Reports ordered by `at`; foreign session ids (`claude -p` in a tool) ignored. With hooks, screen read 1 s while working, none while done; Esc interrupt detected by two quiet screen reads; screen blocked clears after two misses. Release on SessionEnd, next shell prompt, or PTY exit.
- Src: `S:agent-activity.ts`, `S:agent-phase.ts`, `M:session-manager.ts`, `X:ceteris-tabs/hooks/agent-state.mjs`. Docs: features/agent-state-from-hooks.md, ADR-021, ADR-063.
- Port: L. Screen rules are fragile regex on rendered rows; port with their test fixtures (`*.test.ts`).

### agent-wave: tab animations
- Does: Wave line under a running agent tab in the theme primary colour; shape by work (fast dense ripples generating, faster with tokens/s; slow gentle waiting; single pulse running a tool), flattens then fades on stop. Blocked: tab bottom and sidebar dot breathe in warning colour. Done while unseen: dot stays on tab and sidebar until opened. Plain shells: output only. Reduced motion respected.
- Src: `C:AgentWave.tsx`, `R:motion.ts`. Docs: features/agent-state-animations.md, ADR-021.
- Port: M (GPUI animation).

### celebrations: done burst and title pebble
- Does: When an agent finishes and the user looks elsewhere, three particles fly off the done dot and fade in under 1 s; style by theme (hearts for cute themes, petals Rose Pine and Meizi, ring of light pearl, plain check Business and Windows Terminal, stars otherwise). Optional 16 px title bar pebble (off by default): naps when all idle, eyes open while working, smiles 2 s on finish. No sound, no focus steal, off with reduced motion.
- Src: `C:CelebrationBurst.tsx`, `R:celebration-style.ts`, `C:TitlebarPebble.tsx`. Docs: features/celebrations.md, ADR-027.
- Data: appearance.celebrations, appearance.pebble.
- Port: S/M.

### next-prompt: next prompt suggestions
- Does: Off by default. When Claude Code or Codex finishes, a model reads the screen tail and suggests a short next message, shown as a chip; click types it (no Enter). Messages the user sent 3+ times (from agent history files) go along as examples. Model picker: recommended OpenRouter models plus the API's model list with prices, or free text. "Connect OpenRouter" = OAuth PKCE in browser, key encrypted to secrets.json, sent only to OpenRouter; any OpenAI-compatible base URL (local models) allowed. Daily cost chart per model for 14 days and resettable running total. Chip click must survive Claude Code focus reports (`ESC [O`).
- Src: `M:next-prompt-client.ts`, `M:next-prompt-usage.ts`, `M:frequent-prompts.ts`, `M:openrouter-connect.ts`, `M:secret-store.ts`, `S:next-prompt.ts`, `C:NextPromptModelPicker.tsx`, `C:NextPromptCostChart.tsx`, `C:OpenRouterAccount.tsx`. IPC `cmd:ai:*`. Docs: features/next-prompt-suggestions.md, ADR-025.
- Data: settings.ai.nextPrompt, secrets.json, next-prompt-usage.json.
- Ext: OpenRouter API and OAuth; `~/.claude/history.jsonl`, Codex history.
- Port: M.

### agent-titles: short agent tab titles
- Does: New agent tab is named "New Tab"/"新标签" until it has a task; a title naming only the agent does not replace it. Agent set titles have spinners and symbols stripped, cut to maxChars (default 24, range 8..60). Optional (off): after each turn a model writes a title from the last prompt and screen tail following the user's guide; keeps the title while the task is the same; on failure falls back to the agent's own title until the model answers again. Manual names never overwritten. All built-in agents.
- Src: `S:agent-title.ts`, `M:agent-titler.ts`, `M:agent-title-client.ts`. Docs: features/agent-tab-titles.md, ADR-029.
- Data: settings.ai.tabTitles.
- Port: M.

### model-effort: model and effort per folder and tab
- Does: Claude Code and Codex, local folders only. Folder row under an opened folder per agent with tabs: `CC [Opus] [high]` / `CX [...]`; grey values show the agent's own settings (Claude settings.json, Codex config.toml); picking the same value again returns to following them. New tabs then start with `--model/--effort` (Claude) or `-m` and `-c model_reasoning_effort=` (Codex); global agent settings untouched. Per tab buttons in the split row (outlined, theme gradient, aligned with the agent status line column): click to switch; Ceteris types `/exit`, waits for the shell prompt, relaunches in the same tab with resume flags and new choice; veil plus shape loader "Switching to ..." in every window until the input box returns (resolve within 60 s); disabled while working or blocked. Unsent input cleared (Ctrl+Y recovers); if not clearable, sends nothing and asks. SSH tabs show model only. Usage panel data (`cmd:agent:usage`: context, 5 h and weekly limits) exists but is not shown. Never type `/model`.
- Src: `M:agent-model-switch.ts`, `M:agent-usage.ts`, `S:agent-model.ts`, `C:AgentModelControls.tsx`, `C:PaneLayoutBar.tsx`. IPC `cmd:agent:model-options/switch-model/usage`. Docs: features/agent-model-effort.md, ADR-038, version row 1.51.
- Data: settings.agents.folderDefaults[]; SessionInfo.agentModel/agentEffort/agentLaunchId/agentSwitching.
- Ext: `~/.claude/settings.json`, `~/.codex/config.toml`, `~/.codex/models_cache.json`, transcripts, OMC HUD cache.
- Port: L (relaunch choreography on screen state).

### skills-panel: skills of the tab's agent
- Does: Sparkles button; card lists skills of the selected tab's Claude Code or Codex (also detected when typed in a shell tab), grouped Project (folder up to git root: `.claude/skills`, `.agents/skills`, `.codex/skills`), Personal (`~/.claude/skills`, `~/.codex/skills`, `~/.agents/skills`), Plugin (enabled Claude plugins for this folder), Built in (Codex). Row: name + first description line, hover for full; click opens SKILL.md in the viewer; groups fold. Read only; SSH tabs not listed.
- Src: `M:agent-skills.ts`, `S:agent-skills.ts`, `C:SkillsPanel.tsx`. IPC `cmd:agent:list-skills`. Docs: features/agent-skills-panel.md, ADR-053.
- Data: localStorage ceteris.sidebar.skillsFolded.
- Ext: `~/.claude/plugins/installed_plugins.json`, settings enabledPlugins.
- Port: M.

### preset-prompts: prompts card
- Does: Speech bubble button; card of saved prompts (name + first line). Click types into the selected tab without sending; in Claude/Codex multi-line goes in as a bracketed paste, in shells lines are joined. + adds (name optional, first words used), pencil edits (delete inside the form), drag to reorder. New install: four samples (review changes, explain, write tests, commit), deleted ones never return. Agents add via `add_prompt` MCP tool from any tab (add only, dedupe, max 100, no control chars); appears in every window.
- Src: `S:preset-prompts.ts`, `C:PromptsPanel.tsx`, `M:tab-control-server.ts` (`add-prompt`). Docs: features/preset-prompts.md, ADR-060.
- Data: settings.prompts.items[] (exported with settings).
- Port: S/M.

### choice-notice: waiting for your decision
- Does: When a Claude Code/Codex tab not on screen blocks (approval or AskUserQuestion), each window shows a toast "X is waiting for your decision, <name>" with Go to tab (focuses owner window) and Options. Options widens the notice to the tab page width (16 px margins) and mirrors the prompt exactly as drawn (tool header, command or diff, preview box, colours, ❯ ☐ marks) from styled screen runs; clicking a choice answers it in the tab after re-reading the screen (sends nothing if changed); "Type something" / "Chat about this" open a text field; multi select and multi page supported. Disappears when the agent continues, the tab is viewed or closes. Tabs already waiting when a window opens raise no toast. Theme surface colours.
- Src: `C:AgentChoiceNoticeBridge.tsx`, `C:ChoicePanel.tsx`, `M:screen-runs.ts`, IPC `cmd:session:read-choice`, `cmd:session:answer-choice`. Docs: features/agent-choice-notice.md, ADR-035.
- Port: L.

### name-commands: name: to slash command
- Does: Extension, off by default. In Claude Code or Codex tabs, a saved name at the start of a word followed by `:` is replaced by its command (default `/name`, or a mapping like `plan` -> `/oh-my-claudecode:plan`), case-insensitive; never presses Enter; other text untouched. List editor in Settings, Extensions.
- Src: `S:colon-commands.ts`, `C:ColonCommandsSettings.tsx`, `C:TerminalView.tsx`. Docs: features/name-commands.md, ADR-020.
- Data: settings.extensions.colonCommands.
- Port: S.

### roles: Worker, Coordinator, Fintuner
- Does: Role submenu on tab or sidebar row. Coordinator and Fintuner tabs move to a row above the tab bar, shown only when their folder is open; tab renamed after the role (treated as manual name), clearing restores the old name. Roles same in every window, end with the session, restored at launch. Coordinator row tabs open workers (no tab switching). A role is the permission for tab control (no setting).
- Src: `S:session-role.ts`, `M:session-manager.ts` (`setRole`), IPC `cmd:session:set-role`, `cmd:session:set-coordinator`. Docs: features/coordinator-and-worker-roles.md, ADR-023, ADR-024 (amended 2026-11-22).
- Data: SessionInfo.role/coordinator; restore.json.
- Port: S.

### coordinator-tour: animated guide
- Does: Spotlight and fake cursor tour over the real UI, advances on real user actions (state derived each frame), clicks pass through. Starts on first launch of a new or upgraded build (after extension card and quick launch bubble) and when a Coordinator is set. Introduces roles, shows making a Coordinator, adding Workers, installing the plugin, giving a task (pastes sample, no Enter), making a Fintuner (pastes ready brief when the agent is quiet; 30 s fallback copies to clipboard). Bilingual prompts. Skips Claude-only steps for other agents.
- Src: `C:CoordinatorTour.tsx`, `S:coordinator-tour.ts`, `S:coordinator-prompts.ts`, `C:type-into-terminal.ts`. Docs: features/coordinator-tour.md, ADR-024.
- Data: settings.extensions.tabControlGuideSeen.
- Port: M (overlay and target lookup; Electron used DOM `data-guide` attributes).

### show-last-answer: last answer as a page
- Does: Tab menu item for Claude Code/Codex: reads the latest answer from the agent transcript (text after the last tool call in the latest turn; Codex `phase: final_answer`), or newest text while working, or previous answer with a note; writes `%TEMP%\ceteris-answers\<sid>\last-answer.md` atomically and opens it in the viewer (joins file pills). Max 128 KiB with note (closes open code fence). Probe within 300 ms greys the item when no transcript; SSH greyed; WSL via `\\wsl$`; Link reads on Host. Lookup by plugin session id, then Claude launch id, else newest transcript of the folder with a "guessed" note. Tail read from 512 KiB growing 4x up to 64 MiB. Folder deleted when tab closes.
- Src: `M:last-answer.ts`, `M:last-answer-lookup.ts`, `M:last-answer-service.ts`, `S:markdown-math.ts`. IPC `cmd:agent:last-answer-probe`, `cmd:agent:show-last-answer`. Docs: features/show-last-answer.md, ADR-064.
- Port: M.

### main-agent: main agent card
- Does: First start card (existing users once) lists installed agents, preselects most opened; Continue or Later. Main agent goes first in quick launch, wide card on new tab page with Change, used by remote setup guide, Fintuner shortcut and extension setup. Fallback: first installed agent.
- Src: `S:main-agent.ts`, `C:MainAgentCard.tsx`, `C:main-agent-ui.ts`. Docs: features/main-agent.md, ADR-042.
- Data: behavior.mainAgent, mainAgentAsked.
- Port: S.

### user-name: what to call the user
- Does: Non-modal bottom right card after the main agent and extension cards: "Hi! What should I call you?" prefilled with OS account name (capitalised); Save/Enter or Skip/Escape; asked once. Used in the new tab greeting and at the end of user-facing notices (choice notice, done notification, agent update notices). Never sent to agents or terminals. Max 40 chars, no control chars. Editable in Settings, Appearance.
- Src: `S:user-name.ts`, `C:UserNameCard.tsx`, `C:use-named-notice.ts`, IPC `cmd:system:get-os-user-name` (local only under Link). Docs: features/user-name.md, ADR-052.
- Data: behavior.userName, userNameAsked.
- Port: S.

### fintuner-shortcut: Fintuner quick setup
- Does: Part of the tour and roles: "set it up for me" link opens the main agent, sets role Fintuner and pastes the brief (never sends).
- Src: `S:coordinator-prompts.ts`, `C:CoordinatorTour.tsx`. Docs: ADR-024.
- Port: S.

### legacy-ai-recheck: AI status recheck (hidden)
- Does: Legacy BETA-006: LLM recheck of active to idle transitions with Anthropic/OpenAI key; UI hidden since ADR-025, settings fields remain (`ai.provider`, `apiKey`, `statusRecheckEnabled`). `cmd:ai:test-connection`.
- Src: `M:ai-client.ts`. Port: skip, keep the settings fields readable for import.

### agent-wait-helpers: agent ready detection
- Does: Shared logic to wait until a new agent tab shows its input box before typing (`agentInputAfter`), used by tour, model switch, open_tab with prompt, reload continue.
- Src: `S:agent-model.ts`, `C:type-into-terminal.ts`, `M:tab-control-server.ts`. Port: M (depends on screen rules).

### frequent-prompts: frequent message mining
- Does: Reads the user's Claude Code and Codex history to find messages sent 3+ times; feeds next prompt.
- Src: `M:frequent-prompts.ts`. IPC `cmd:ai:get-frequent-prompts`. Port: S.

### agent-usage-snapshot: agent usage data
- Does: Reads model, effort, context and limits from agent files for display and for the model buttons' current values.
- Src: `M:agent-usage.ts`. Port: S/M.

## D. File tree, file viewer and editors

### file-tree: sidebar file tree
- Does: Shows the selected session's folder (or a pin). Local: browse, slow double click rename, new file, delete to Recycle Bin, open in Explorer; remote (SSH): read-only over SFTP, no rename. Click opens supported files in the viewer. Refresh by polling (no fs.watch), skip when hidden. Shape loader at root and under expanding folders after 300 ms (network drives, WSL, cloud files, Link). Root derivation rules in shared.
- Src: `C:FileTreePanel.tsx`, `M:file-tree.ts`, `S:file-tree.ts`. IPC `cmd:fs:list-dir/rename/create-file/delete`. Docs: 14.6, features/file-tree-*.md.
- Port: M.

### file-tree-new-file: create empty file
- Does: + in tree header or right click (folder = inside, file = beside, empty space = root) shows an input row; Enter creates, Esc or empty cancels; refuses existing names (never truncates); new txt, json, md open at once. Local only.
- Src: `C:FileTreePanel.tsx`, `M:file-tree.ts`. Docs: features/file-tree-new-file.md.
- Port: S.

### file-tree-pins: pinned folders
- Does: Right click a folder or the header: Pin to top. Pins shown as small blocks under the header; click shows that folder in the tree, click again or session change returns. Remote pins keep their SSH profile (read-only). Shared by all windows; follow local renames.
- Src: `R:file-tree-pins.ts`, `C:FileTreePanel.tsx`. Docs: features/file-tree-pins.md.
- Data: localStorage `ceteris.fileTree.pins` (import from Chromium leveldb or reset).
- Port: S. Store pins in a real file in the new app.

### file-tree-explorer: Explorer and Recycle Bin
- Does: Folder: Open in File Explorer (also from header, pin block, empty space). File: Show in File Explorer (selects it, never runs it). Delete moves to Recycle Bin without confirm. Local only.
- Src: `M:file-tree.ts` (`shell.trashItem`), `cmd:system:show-in-explorer`. Docs: features/file-tree-open-in-explorer.md, 14.6.
- Port: S. Windows: SHFileOperation / IFileOperation recycle, `explorer /select,`.

### viewer-shell: file viewer placement and pills
- Does: File opens beside the session: one terminal -> file left, terminal right; empty pane available -> uses it; all panes full -> covers its pane until closed; folder with no terminal -> over the new tab page. Viewer per session; per tab list of opened files: 2+ show as pills (filled = current; click switches, click current copies name, x or middle click removes; overflow "+N" menu); closing clears. Click file name copies name; copy button copies full text including unsaved edits (not for too large files). Opening animation; "Opening..." shape loader after 300 ms. Open requests from MCP/hook/last answer via `evt:file-view:open-requested {sessionId, name, path, more?}`.
- Src: `C:PdfOverlay.tsx`, `R:pdf-view-store.ts`, `C:FilePills.tsx`, `M:pdf-reader.ts`. Docs: features/file-viewer.md, ADR-016, 017, 059, 14.6.
- Port: M.

### pdf-viewer: PDF with live refresh
- Does: pdf.js render, zoom buttons and Ctrl+Wheel, selectable text with flat selection colour, links open in browser. Live refresh: poll size+mtime (local 1.5 s, remote 3 s, skip when hidden); reload only after two equal stats different from baseline; keeps page, position, zoom; failed refresh shows clickable "Cannot refresh". Remote PDFs read over SFTP in 1 MiB chunks with header checks.
- Src: `C:PdfJsViewer.tsx`, `R:pdf-view-store.ts`, `M:pdf-reader.ts`. IPC `cmd:fs:read-pdf`, `cmd:fs:stat-file`. Docs: features/live-pdf-preview.md, ADR-017, 14.9.
- Port: L (needs a native PDF renderer, e.g. PDFium; Reactor branch ADR-046 used PDFium).

### pdf-slides: slides mode
- Does: Header switch Scroll | Slides. Slides: page fits pane on dark background, zoom hidden, click right half next / left half previous, one wheel notch per page, "3 / 24" with prev/next buttons, thumbnail strip at bottom (click jumps, current outlined and kept visible), text selectable, follows rebuilds on the same slide. Mode per window, persists across session switches; other files open in Scroll. No page shortcuts.
- Src: `C:PdfJsViewer.tsx`, `C:PdfThumbStrip.tsx`. Docs: features/pdf-slides-view.md.
- Port: M (on top of pdf-viewer).

### image-viewer: images with zoom
- Does: Fit to pane on open; zoom out/in/fit buttons, Ctrl+Wheel and pinch around the cursor; larger than pane scrolls and drag pans; new file resets to fit, refresh keeps zoom. Auto refresh on change.
- Src: `C:ImageView.tsx`. Docs: file-viewer.md, 14.6.
- Port: S/M.

### markdown-view: OnePage Markdown with KaTeX
- Does: md opens rendered first (markdown-it). OnePage look: warm white (light) or warm brown (dark) page, coloured headings/bold/italic, inline code pills, grid tables, floating quote bar, tighter spacing. Math via KaTeX: `$...$`, `$$...$$`, `\(...\)`, `\[...\]`, Pandoc `$` rules (prices stay text), single-formula inline code treated as math. Edit/Preview toggle; preview renders unsaved edits; a file with unsaved edits reopens in edit. Auto refresh. Local images not shown.
- Src: `C:PdfOverlay.tsx` (MarkdownView), `R:styles/markdown-onepage.css`, `S:markdown-math.ts`. Docs: features/onepage-markdown.md, ADR-028, ADR-064.
- Port: L (Markdown layout plus math typesetting natively).

### text-editing: txt, json, md, tex editing
- Does: Click opens txt/json/tex in the editor; md via Edit button. Save writes whole file or nothing (bytes outside the edit preserved: encoding, BOM, line endings). External change while editing -> conflict notice, no overwrite. Unsaved text survives lost connection and closed window (drafts). Light editor only.
- Src: `C:TextFileView.tsx`, `C:CodeEditor.tsx`, `M:text-writer.ts`, `S:text-file.ts`, `R:text-drafts.ts`. IPC `cmd:fs:write-text`. Docs: features/text-file-editing.md, ADR-016, ADR-028.
- Data: localStorage `ceteris.textDraft.v1:<key>`.
- Port: M/L (needs a native text editor widget; GPUI has an editor in Zed's crates but licence and size matter).

### code-files: code and data files with lint
- Does: CodeMirror 6 with theme colours, line numbers, no wrap for code. List: .py .R .Rmd .qmd .jl .do .ado (custom Stata tokenizer) .m .mod .sas .gms .f .f90 .cpp, .sql .hive, web and general languages (highlight only), config and scripts (.yaml .toml .ini .sh .ps1 .bat .bib ...), .csv .tsv .log as text. Files over 2 MB are read-only pages. Lint after Save only: ruff (PATH or `uvx ruff`), lintr via Rscript (PATH or R install dir), sqlfluff (PATH or `uvx`, Hive dialect for .hive unless config says otherwise). Wavy underlines with hover, problem panel under the editor (click jumps, Hide folds), project configs respected; missing tool -> one line with install command; never installs, never modifies files.
- Src: `S:code-files.ts`, `S:stata-mode.ts`, `R:code-languages.ts`, `C:CodeEditor.tsx`, `M:code-lint.ts`. IPC `cmd:code:lint`. Docs: features/code-files.md, ADR-040, ADR-058 (extra languages).
- Port: L (syntax highlighting for ~60 extensions; tree-sitter is natural in Rust).

### large-text-files: paged read-only view
- Does: Text and JSON over 2 MB open as read-only pages, one page loaded at a time, slider to move; multi-GB files open at once.
- Src: `C:TextFileView.tsx`, `S:text-file.ts`, `M:pdf-reader.ts`. Docs: features/large-text-files.md, ADR-016.
- Port: M.

### formula-claude: Claude Code formula images extension
- Does: Off by default (Settings, Extensions). New terminals accept iTerm2 inline images, report iTerm2 via XTVERSION, blank Claude placeholder cells, and pass theme colours and cell aspect to the `latex-math` Claude Code plugin through env and `extensions/terminal-look.json`. Settings shows plugin install commands (local marketplace). Existing terminals need restart.
- Src: `M:claude-math-images.ts`, `S:claude-math-images.ts`, `R:inline-images.ts`, `M:placeholder-filter.ts`, `X:claude-latex-math/` (TypeScript hooks, `bin/render.sh`). IPC `cmd:extensions:report-terminal-look`, `cmd:extensions:get-marketplace-dir`. Docs: features/formula-images-claude-code.md, ADR-019.
- Data: settings.extensions.claudeMathImages, extensions/terminal-look.json.
- Port: L (inline image protocol in the terminal widget).

### formula-codex: Codex formula rendering extension
- Does: Off by default. Finds LaTeX written as text in visible terminal rows (`$$...$$`, `\(...\)`, `\[...\]`, single formula in inline code) and draws KaTeX over it in place. Button appends one instruction line to `~/.codex/AGENTS.md` asking Codex to put formulas in inline code.
- Src: `S:terminal-math.ts`, `R:terminal-math-overlay.ts`. Docs: features/formula-rendering-codex.md, ADR-022.
- Data: settings.extensions.terminalMath.
- Port: L (math typesetting overlay on the terminal grid).

### auto-open-written: files Claude writes open beside the tab
- Does: ceteris-tabs PostToolUse hook (Write, Edit, MultiEdit; Bash running latexmk, pdflatex, xelatex, lualatex, tectonic, typst, pandoc, quarto) sends `open-file`; files open like a tree click, PDFs refresh via live preview, join pills. Skips `~/.claude`, `~/.codex`, temp, `.git`, `.omc`. Async, never slows Claude. SSH folders unsupported.
- Src: `X:ceteris-tabs/hooks/open-written.mjs`. Docs: features/auto-open-written-files.md, ADR-058.
- Port: S on the app side (pipe op exists); plugin side see J.

## E. Remote: SSH, SFTP, tmux, Ceteris Link

### ssh-profiles: SSH servers
- Does: Settings, Remote: profile CRUD (host, port, user, auth agent / key file with picker / saved password encrypted), default remote cwd, ProxyJump chain (`-J a,b,c`), test connection. Optional merge of `~/.ssh/config` Host blocks (with Include, Match skipped) shown read-only with an "ssh_config" label. ssh-agent detection (`ssh-add -l`). known_hosts browser with fingerprint history; changed fingerprint highlighted. ControlMaster only on macOS/Linux (Windows OpenSSH breaks). Uses system `ssh.exe`.
- Src: `M:ssh-profile-manager.ts`, `M:ssh-config-parser.ts`, `M:ssh-agent.ts`, `M:known-hosts-manager.ts`, IPC `cmd:ssh-profile:*`, `cmd:ssh-config:list`, `cmd:ssh-agent:status`, `cmd:known-hosts:refresh`. Docs: features/ssh-remote-folders.md, ch. 14.
- Data: ssh-profiles.json, known-hosts-history.json, advanced.includeSshConfig, enableControlMaster.
- Port: M. Windows: OpenSSH client path, no ControlMaster.

### ssh-remote-folders: remote folders and tabs
- Does: Remote folders in the same list (label shows profile and path), Local/Remote segment. Add via SFTP folder picker (browse server dirs, shape loader while connecting) or type the path if unreachable. A tab there is `ssh` running a shell on the server. SSH reconnect button after the session exits (same folder and template). SSH terminals drop DA replies for the first seconds so they do not land in remote bash.
- Src: `C:RemoteFolderPicker.tsx`, `M:session-manager.ts`, IPC `cmd:remote-bookmark:add`. Docs: 14.3.
- Port: M.

### ssh-tmux: tmux attach or create
- Does: Per profile tmux mode (disabled / attach-or-create), session name from folder (smart naming) or fixed, policy reuse / new per launch, on missing fallback-shell / fail. Ceteris uses its own tmux server per channel (`tmux -L ceteris|ceteris-beta|ceteris-dev`). Leaving tmux returns to the remote shell instead of closing.
- Src: `M:session-manager.ts`, `S:channel.ts`. Docs: features/ssh-tmux.md.
- Port: S/M (command line building).

### sftp-tree: remote file tree over SFTP
- Does: Read-only browse and file reads via system `ssh -s sftp` plus a built-in SFTP v3 codec (not `sftp.exe`: buffers stdout on Windows). One persistent connection per profile, closed after 5 min idle (not when the user answered a prompt, to avoid a second Duo). Untrusted server limits (packet length, stderr, dir read time, bad names, DATA larger than asked). Failure cache: auth, host key, missing subsystem and login-required never auto retry; network retries after 30 s. Only read flags except image paste writes (mkdir, EXCL create, write, remove under `~/.cache/ceteris/paste`).
- Src: `M:sftp-client.ts`, `M:sftp-protocol.ts`. Docs: features/remote-file-tree.md, 14.9, ADR-017.
- Port: M/L (could use a Rust SSH lib, but must match ssh_config, agent, ProxyJump, known_hosts; the doc forbids libraries for that reason, so keep spawning ssh.exe).

### ssh-askpass: login prompts in a dialog
- Does: On Windows, ssh runs with `BatchMode=no`, `SSH_ASKPASS` = small helper exe compiled at first use with the system csc.exe (.NET Framework), `SSH_ASKPASS_REQUIRE=force`; helper talks to main over `\\.\pipe\ceteris-askpass-<pid>-<random>` with a per connection token. Policy: saved password auto-filled once (only via pipe); user-initiated connections (`interactive`/`fresh`: mounting tree, retry, file click, picker) show a modal in that window (password, Duo, host key); background polls disconnect as `login-required` ("Sign-in needed"). No csc.exe -> BatchMode. Never a .cmd helper (server text would run in cmd.exe, CVE-2024-24576 shape); never Ceteris.exe itself (Electron writes a newline to stdout).
- Src: `M:askpass-server.ts`, `M:askpass-policy.ts`, `M:askpass-prompts.ts`, `M:platform/askpass*.ts`, `C:SshAskpassBridge.tsx`. IPC `cmd:ssh:askpass-answer`, `evt:ssh:askpass-prompt/closed`. Docs: features/ssh-login-prompts.md, ADR-017, 14.9.
- Data: askpass/<hash>.exe.
- Port: M. In Rust the app exe can be its own askpass helper (no Electron stdout newline problem), which removes csc.exe.

### link-core: Ceteris Link host and client
- Does: Take over all live tabs of another Ceteris. Host: toggle, bind address auto (Tailscale 100.x else 127.0.0.1; LAN only if chosen), port per channel default, 32 byte base64url token generated on first enable (regenerate), list and kick connected clients. Client: saved hosts {label, host, port, token, autoConnect}, connect/disconnect. Wire: uint32 BE length frames (4 KiB handshake cap, 8 MiB after), X25519 ephemeral + HKDF-SHA256 with token in IKM, AES-256-GCM per direction with receiver-kept counters, token never sent. Host registers each client as a virtual window and feeds its `cmd:*` into the normal IPC handlers; events written back. Renderer is unchanged: the remote window runs the same UI against forwarded IPC. Some commands always local (clipboard read, OS user name). Theme follows the local machine.
- Src: `M:link/*` (`link-server.ts`, `link-client.ts`, `link-crypto.ts`, `frame-codec.ts`, `link-manager.ts`, `link-message-codec.ts`), `S:link-protocol.ts`, `S:link-routing`, `S:link-theme.ts`, `C:LinkPanel.tsx`. IPC `cmd:link:*`, `evt:link:*`. Docs: features/ceteris-link.md, docs/ceteris-link-protocol.md, docs/远程访问指南.md.
- Data: settings.link (tokens in plaintext by design; stripped on export).
- Port: L. To interoperate with Electron hosts the GPUI app must speak the Electron IPC message set over Link; otherwise Link is a GPUI-only protocol and old/new cannot mix. Decide early.

### link-views: title bar badge and view switching
- Does: Title bar badge shows the machine this window shows (Local or a Host); menu lists Local, connected Hosts, Tailscale hosts to connect, SSH servers. One visible window switches between views. Banner at top while connecting/reconnecting or slow ("Link slow"), shape loader; tutorial seen flag.
- Src: `M:view-switcher.ts`, `S:view-menu.ts`, `C:ViewSwitchButton.tsx`, `C:LinkConnectionBanner.tsx`. IPC `cmd:view:get-state/switch`, `evt:view:state-changed`.
- Port: M.

### link-resume: reconnect in place
- Does: Heartbeat 5 s; slow after 3 s without reply to ping or 1 s after input ("Link slow" bar, "Slow" in settings); lost after 15 s silence; reconnect backoff 0.5 s doubling to 30 s with ±20% jitter. Host keeps ~1 MiB output ring per session; client reports last seq per session in auth; host replies resume snapshot, missing output, then queued events in one block; client injects `evt:app:resync`, no window reload; sessions beyond the ring rebuild alone; split panes restored. Dev/beta `CETERIS_LINK_DELAY_MS` adds latency.
- Src: `M:link/link-liveness.ts`, `M:output-ring.ts`, IPC `cmd:session:output-since`. Docs: ADR-050.
- Port: L.

### type-ahead: local typing on remote agent tabs
- Does: On Link windows, in Claude Code/Codex tabs: typed text stays local, drawn at the agent's input cursor (input anchor found from the screen, works with fullscreen TUI and no footer hint) with a caret, wrapped on cells (CJK aware), grows upward in narrow panes. Enter sends the whole text as one message then Enter after 150 ms. Shift+Enter newline; Backspace, Ctrl+U, Ctrl+W edit; Ctrl+C clears; paste, drops, next prompt chip join in order; paste over 3 lines goes at once as one block ("[Pasted text #1 +N lines]") with a "Sending N lines" pill until the agent draws it; `/`, `!`, `#` at start or `@` anywhere switch the rest of the message to per-key; arrows, Tab, Home, End flush then act; Esc goes through, Esc Esc clears; approval/choice prompts get keys at once while text waits hidden. Text survives reconnect; failed send restores text. Shell tabs, vim and local tabs unaffected.
- Src: `S:type-ahead.ts`, `S:type-ahead-layout.ts`, `R:type-ahead-view.ts`, `R:input-anchor.ts`, `S:paste-landing.ts`. Docs: features/remote-type-ahead.md, ADR-047.
- Port: L.

### link-local-ui: local echo, local selection, wheel batching
- Does: Link shell tabs show predicted keystrokes locally until the Host echoes (`S:local-echo-model.ts`, `R:local-echo.ts`). Selection in Link windows is local (plain drag selects even when the agent tracks the mouse; Alt passes clicks to the agent). Wheel steps that arrive while one is in flight are batched into one message.
- Src: `S:local-echo-model.ts`, `R:local-echo.ts`, `S:wheel-batch.ts`. Docs: remote-type-ahead.md, ADR-047 item 11.
- Port: M.

### link-test: connection test and compression
- Does: Settings, Remote access: Test per saved host. Connected: ~5 s; path direct vs relay (local `tailscale status` CLI), round trip median and p95 of 20 pings, jitter and loss, 1 MB download, upload, compression on/off; table of remote tabs with most output in last 5 min (total, largest burst, full redraws, replays; flag burst > 100 KB or > 5 redraws), plain suggestions. Not connected: port check plus Tailscale path. Messages `probe`, `probe-data`, `probe-end`, `probe-ack`. Deflate: both sides declare `deflate` in `auth.features`; messages >= 512 bytes deflated before encryption (first byte 0x01), output carried as latin1 in compressed frames.
- Src: `M:link/link-test-runner.ts`, `M:link/link-output-stats.ts`, `M:link/tailscale-path.ts`, `S:link-test.ts`, `C:LinkTestResult.tsx`. IPC `cmd:link:test`. Docs: features/link-connection-test.md, ADR-055, ADR-056.
- Port: M.

### image-paste: screenshots into remote agents
- Does: Clipboard with image and no text, Ctrl+V or right click paste in SSH, WSL or Link tabs: image saved as a file and its path typed as a paste (no Enter). SSH: SFTP upload to `~/.cache/ceteris/paste/<tab>/` (dir 0700, file 0600, EXCL). WSL: `%TEMP%\ceteris-paste\<tab>\`, path typed `/mnt/c/...`. Link: image sent to Host (feature `paste-image`), Host saves or uploads and returns its path; older host -> message. Local Windows tabs unchanged (Claude Alt+V). Max 5 MB (PNG over -> JPEG q90); 128 MiB per tab, oldest deleted; deleted on tab close and 2 min after the turn that consumed it ends. Pill "Uploading the image" after 150 ms.
- Src: `M:paste-image.ts`, `M:paste-image-store.ts`, `S:paste-image.ts`. IPC `cmd:session:paste-image`, `cmd:system:clipboard-read-image`. Docs: features/image-paste-remote.md, ADR-062.
- Port: M.

### remote-setup-guide: agent guided remote setup
- Does: When nothing remote is configured, clicking the Local badge (bubble) or opening Settings, Remote asks once whether the user's AI agent should set it up; pick host or client; Ceteris opens a tab with the main agent and pastes a one-line prompt pointing to shipped `guides/remote-setup-host.md` or `remote-setup-client.md` (OpenSSH, Tailscale, tmux, sshpass, keys, Ceteris settings, troubleshooting). Afterwards a menu entry and a settings card remain.
- Src: `S:remote-setup-guide.ts`, `C:RemoteSetupGuide.tsx`, `M:guides.ts`, `guides/*.md`. IPC `cmd:guides:remote-setup-paths`. Docs: ADR-032 (no feature page).
- Data: behavior.remoteSetupGuideSeen.
- Port: S. Ship `guides/` beside the exe.

### link-notify-local: notifications for Link tabs
- Does: Done notifications for tabs shown through Link fire on the client machine, following the local switch; cute voice uses names only.
- Src: `M:done-notifier.ts`. Docs: ADR-048. Port: S.

### link-host-prereqs: version gating
- Does: Both ends need the same Link protocol version (2); optional features negotiated (`deflate`, `paste-image`, probes).
- Src: `S:link-protocol.ts`. Port: part of link-core.

## F. Themes, look and animations

### theme-engine: built-in themes
- Does: 95 themes plus custom; window and terminal coloured together, change applies to all windows at once. Default Legado MD3 Hidden Sea in the GPUI build (Electron: Ceteris Dark, MD3 from seed #006a6a), Ceteris Light; Rose Pine x3, Catppuccin x2, Tokyo Night x2, Dracula, One Dark Pro, Cutie, Light Pink, Fairyfloss, Business, Ubuntu, Windows Terminal, 7 pearl (Lapis, Sapphire, Rose Dew, Ember, Jade, Moonlight, Frost), 6 Beamer (Metropolis, Metropolis Dark, Madrid, CambridgeUS, AnnArbor, Spruce), Meizi, Legado MD3 22 fixed + 4 live, Pili 38. 14/15 semantic tokens (`--base`, `--surface`, `--overlay`, `--highlight-{low,med,high}`, `--muted`, `--subtle`, `--text`, `--love`, `--gold`, `--rose`, `--pine`, `--foam`, `--iris`) plus MD3 roles and xterm palettes. Theme picker: MD3 dropdown, series collapsed, filter chips pick variants. No follow system theme.
- Src: `R:styles/global.css`, `material.css`, `pearl-themes.css`, `beamer-themes.css`, `meizi-theme.css`, `legado-themes.css`, `pili-themes.css`; `S:beamer-themes.ts`, `S:meizi-theme.ts`, `S:legado-themes.ts`, `S:pili-themes.ts`; `C:TerminalView.tsx` (`XTERM_THEMES`); `C:ThemePicker.tsx`. Docs: features/built-in-themes.md, 5.1.9.
- Data: appearance.theme.
- Port: L (convert all CSS palettes to Rust data; generator scripts `scripts/gen-legado-themes.mjs`, `gen-pili-themes.mts` can emit Rust).

### legado-live: Legado MD3 seed and accent themes
- Does: 11 Legado palettes light/dark; live Custom (seed colour) and Windows Accent (follows accent, updates live), each light and dark; 9 palette styles, 3 contrast levels; terminal colours derived too. Uses `@material/material-color-utilities` 0.4.0.
- Src: `S:legado-dynamic.ts`, `S:legado-dynamic-ids.ts`, `S:legado-palette.ts`, `R:legado-dynamic.ts`, `C:LegadoDynamicControls.tsx`, IPC `cmd:theme:accent-color`, `evt:theme:accent-color-changed`. Docs: features/legado-themes.md, ADR-030.
- Data: appearance.legadoSeedColor, legadoPaletteStyle, legadoContrast.
- Port: M (Rust port of material color utilities exists in spirit; Windows accent via UISettings / registry DWM colour).

### pili-themes: Pili series
- Does: 38 MD3 themes from 19 PiliPlus seed colours (flex_seed_scheme material3Legacy, chroma 48, tones 99/10), dark tabs use tinted card colours.
- Src: `S:pili-scheme.ts`, `S:pili-themes.ts`, `pili-themes.css`. Docs: features/pili-themes.md, ADR-031.
- Port: S once generated as data.

### custom-themes: CSS theme files
- Does: `<data>/themes/*.css`, id `custom:<slug>`; `:root {}` with 15 layer-2 colour vars, `color-scheme`, optional 21 `--terminal-*`; other CSS rules apply only while selected. Folder watched; save updates every window. Theme menu: "New from current theme" (commented template, opens default editor), edit file, open folder; `_template.css` documents every variable.
- Src: `S:custom-themes.ts`, `M:custom-theme-store.ts`, `R:custom-themes.ts`. IPC `cmd:theme:list-custom/create-custom/open-folder/open-file`, `evt:theme:custom-updated`. Docs: features/custom-themes.md, ADR-026.
- Port: M. Parse the variables; arbitrary extra CSS rules cannot apply in GPUI (state that loss or define an equivalent).

### md3-look: Material Design 3 shell and motion
- Does: One shell with rounded content card; pill active items in sidebar and settings nav; MD3 switches, fields, dialogs; vendored Material Symbols Rounded icons; Segoe UI default UI font; unified block radius (`--block-radius`, 8 px, split button corner); 13 px titles. Motion: dialogs and notices fade out, context menus grow from the click, content fades in on settings page switch and file open; never touches the terminal or delays its focus; reduced motion turns all off.
- Src: `R:styles/material.css`, `R:motion.ts`, `C:material-symbols.tsx`, `C:icons.tsx`, `C:Modal.tsx`, `C:ContextMenu.tsx`. Docs: features/material-design-look.md.
- Port: L (whole UI restyle; icon font can be embedded).

### shape-loader: morphing loader
- Does: MD3 Expressive loading indicator: one shape morphing through 7 Material shapes while rotating, optional filled circle, theme colours. Used: file opening, new tab before first output (centered, click-through), SSH folder picker, SFTP tree connect, Link banner/status (immediately), model switch veil, file tree loading, long paste and image upload pills. Nothing for waits under 300 ms. Static with reduced motion.
- Src: `C:ShapeLoader.tsx`, `R:styles/shape-loader.css`. Docs: features/shape-loader.md, ADR-054.
- Port: M (shape morph math).

### window-chrome: custom title bar
- Does: Frameless window with own title bar; `windowStyle` windows (controls right, square hit areas) or macos (traffic lights left, optional hover symbols); maximized removes outer rounding; no app menu (Alt does nothing). Title shows app name (channel label) and Window N; Local/Link badge; optional pebble. Easter egg: clicking the app name makes it hop with stars and hearts and a bubble "You found me!" with rotating lines.
- Src: `C:WindowChrome.tsx`, `C:TitlebarAppName.tsx`, `C:TitlebarPebble.tsx`. Docs: ADR-010.
- Data: appearance.windowStyle, macOSTrafficLightHoverSymbols.
- Port: M. Windows: snap layouts on maximize button need WM_NCHITTEST HTMAXBUTTON.

### fonts-zoom: fonts and UI zoom
- Does: Terminal font dropdown from installed fonts (monospace filtered by canvas probe) with recommended group on top (Cascadia Mono, JetBrains Mono, Consolas, LXGW WenKai Mono; missing marked), custom family field; UI font dropdown; UI zoom 75..150%.
- Src: `C:font-detection.ts`, `C:SettingsView.tsx`. Docs: 6.6.2.
- Port: M (DirectWrite font enumeration).

## G. Notifications

### toasts: in-app notices
- Does: Toast system (info, success, warn, error) for IPC errors and feedback; notice cards for agent updates, Ceteris update, choice notice; theme surfaces; fade out; named notices end with the user name.
- Src: `C:Toast.tsx`, `C:use-named-notice.ts`. Port: M.

### done-notify: system notification when a belled tab finishes
- Does: Bell button next to model/effort in the split row, per tab, off by default, restored at launch. When the agent goes working -> done and stays 1.5 s, and the user had sent it a message, show an OS notification: title = tab name, body "Claude Code finished in <folder>, <name>". Not shown while the window that last showed that tab is in front. Click brings that window up and selects the tab (even behind a remote view). Settings, Notifications: master switch (default on) and Send a test notification. Link tabs notify on the client.
- Src: `M:done-notifier.ts`, `C:NotificationClickBridge.tsx`, IPC `cmd:session:set-notify`, `cmd:notify:test`. Docs: features/done-notifications.md, ADR-048.
- Data: settings.notifications.enabled, SessionInfo.notifyOnDone.
- Port: M. Windows: toast with AppUserModelID and activation callback.

### cute-notify: AI-written notifications
- Does: Off by default. Uses the OpenRouter key from Settings, AI. Five voices with cards and two real examples each (A Mascot 团子, B Last bite 最后一口, C Cat 小猫, D Quest 副本, E Sticker book 贴纸本 with a sticker count kept by Ceteris). "Send a real one in this voice" sample. Input: names only (agent, tab, folder, duration, user name) or plus last 600 chars of the answer (default). Stuck turn always reads as needs you. 5 s timeout or bad reply -> plain text; long text cut. Default model `z-ai/glm-5.3-flash`, editable.
- Src: `S:push-voice.ts`, `M:push-voice-client.ts`, `C:PushVoiceSettings.tsx`. Docs: features/cute-notifications.md, ADR-057.
- Data: settings.notifications.ai.
- Port: S/M.

## H. Settings and data

### settings-model: live settings
- Does: Settings view replaces the main area (not a separate window); categories Appearance, Shell, Behavior, Notifications, Data, Remote, System integration, AI, Extensions, Advanced, About. Every change applies at once and is written (debounced 500 ms); all windows sync via `evt:settings:changed`; deep merge partial updates with validation; Reset all (confirm). No Save button.
- Src: `M:settings-manager.ts`, `C:SettingsView.tsx`. Docs: 6.6, ADR-007.
- Port: M.

### persistence: atomic JSON stores
- Does: Temp write, fsync, rename, `.bak`, corruption recovery, version check (see Data folder layout).
- Src: `M:persistence.ts`. Docs: 11.3. Port: S.

### settings-archive: export and import
- Does: Export all settings, folders, templates, profiles to one JSON archive; choose to include or redact secrets (env values, Link tokens are always stripped); import asks to confirm and replaces in memory (no restart, running sessions untouched, all windows refresh).
- Src: `M:ipc.ts` (`cmd:settings:export/import`), `S:protocol.ts` (`SettingsArchiveV1`). Docs: features/settings-export-import.md, ADR-009.
- Port: S/M. Must read `ceteris-archive` and `easyterm-archive` v1.

### data-bundle: move a setup to another PC
- Does: Export a folder with Ceteris data (archive, open tabs) and optionally Claude Code and Codex chats per agent (allowlist only; never credentials `.credentials.json`, `auth.json`); measure sizes first; import only adds files, never deletes; Codex sqlite index copied only if absent.
- Src: `M:data-bundle.ts`. IPC `cmd:data:measure-agents/export-bundle/pick-bundle/import-bundle`. Docs: 远程访问指南 (no feature page).
- Port: M.

### secrets: encrypted secrets
- Does: OpenRouter key and SSH passwords encrypted with OS protection (Electron safeStorage = DPAPI wrapped key); renderer never sees them (only `keySaved`, `hasSavedPassword`).
- Src: `M:secret-store.ts`, `M:ssh-profile-manager.ts`. Docs: ADR-025.
- Port: M. Windows: DPAPI directly; migration needs Chromium os_crypt decode.

### logs: persistent logs
- Does: `logs/<channel>-YYYY-MM-DD.log`, daily roll, 7 days; INFO or DEBUG (DEBUG logs IPC and PTY bytes); open data dir and logs dir buttons; data dir path shown.
- Src: `M:logger.ts`. IPC `cmd:system:open-data-dir/open-logs-dir/get-data-dir`. Port: S.

### data-folder-info: About and data
- Does: About shows version, commit, build time, GitHub link, license, acknowledgments (one line for Marina), update status and download.
- Src: `C:SettingsView.tsx`. Port: S.

## I. Updates and release

### ceteris-update-check: new version notice
- Does: Stable only: check GitHub Releases shortly after start and every 6 h (setting, Check now). New version -> dot on the sidebar settings button, in-app toast "Ceteris X.Y.Z is available" with Download (installer for this OS and CPU) and Details (About); once per version per window, not while in Settings. Never downloads or installs, never an OS notification.
- Src: `M:update-checker.ts`, `S:update-check.ts`, `R:hooks/useUpdateStatus.ts`, `C:CeterisUpdateNoticeBridge.tsx`. IPC `cmd:update:*`, `evt:update:status-changed`. Docs: features/update-checks.md, ADR-018.
- Data: behavior.autoCheckUpdates.
- Port: S.

### release-channels: stable, beta, dev side by side
- Does: Separate data dir, single instance lock, app id, exe name, title/taskbar/tray label, Link default port (+1 beta, +2 dev) and remote tmux socket per channel; beta and dev never check for updates. Table only in `S:channel.ts`.
- Src: `S:channel.ts`, `M:build-type.ts`, `electron-builder.beta.yml`, `scripts/build-channel.mjs`, `scripts/open-beta.mjs`. Docs: features/release-channels.md, 打包发布流程.md.
- Port: S. Keep the same socket names so remote tmux sessions stay reachable.

### agent-updates: agent CLI updates
- Does: Checks installed built-in agents at start and every 6 h (stable; registry latest only for installed ones). Notice: Update, Skip this version (and Full reload when tabs are open). Update runs in a visible terminal that closes on success; done/failed notice. Updates with the tool that installed it (npm, Homebrew, winget, scoop, bun, pnpm), else the agent's own update command (omp update, kiro-cli update). Settings, Shell: check on/off, Check now, automatic updates (off; 30 s countdown with cancel; waits for tabs to close). Yellow dot on new tab page buttons.
- Src: `M:agent-auto-update.ts`, `M:agent-versions.ts`, `C:AgentUpdateNoticeBridge.tsx`. IPC `cmd:agent:list-versions/upgrade/check-now/notice-action/notices-ready`, `evt:agent:update-notice`. Docs: features/agent-updates.md.
- Data: behavior.autoCheckAgents, autoUpdateAgents.
- Port: M.

### agent-full-reload: close, update, reopen
- Does: Click an agent's yellow dot (or Full reload on its notices) while it has tabs: dialog Full reload / Update only / Cancel. Full reload closes only tabs started from that agent's template (warns about shell tabs running it by hand, which can lock the exe on Windows), runs the update in a terminal, re-checks the version, reopens each tab in order in its folder with resume flags (Claude `--continue`, Codex `resume --last`, OpenCode `--continue`, Gemini `--resume latest`, omp `--continue`, kiro-cli `chat --resume`; others fresh, told beforehand). Tabs that were working get `continue` once their prompt is back and quiet; blocked ones do not. Names and roles restored; final notice says the version and has a button to the first continued tab. Failed update reopens on the old version.
- Src: `M:agent-reload.ts`. IPC `cmd:agent:reload-plan`, `cmd:agent:reload`. Docs: features/agent-full-reload.md, ADR-037.
- Port: M. Windows: exe locking is the reason this exists.

## J. Plugins, MCP and hooks

### tab-control-pipe: control pipe server
- Does: Named pipe `\\.\pipe\ceteris-control-<pid>-<random>`; one request per connection; line JSON `{v:1, token, op, args}` max 256 KB, 30 s timeout; reply `{ok:true,result}` or `{ok:false,code,message}` (bad-request, unknown-token, not-coordinator, not-found, ambiguous, self, failed). Ops: list, get, templates, create, close, input, read, rename (coordinator only, own folder, cannot close or type into itself), open-file, agent-session, add-prompt, agent-state (any live tab). Tab addressed by id, 4+ char unique prefix or unique name. Input = text, named keys (`TAB_CONTROL_KEYS`), 150 ms, Enter; multi-line bracketed when the program enabled it. New tabs from `create` have no owner window and caller's size; not in SSH folders. Env vars not inherited by child tabs.
- Src: `M:tab-control-server.ts`, `S:tab-control.ts`. Docs: ipc-protocol appendix D, ADR-024, 033, 036, 059, 060, 063.
- Port: M. Keep the wire byte compatible with the shipped plugin.

### ceteris-tabs-mcp: MCP server for Claude Code and Codex
- Does: Dependency-free MCP stdio server with tools `list_tabs`, `list_templates`, `open_tab` (optional prompt, waits until agent ready), `send_input`, `read_tab`, `wait_for_tab` (polls 1 s until done/blocked/quiet/exit), `rename_tab`, `close_tab`, `open_file` (path or up to 20 paths, any tab), `add_prompt` (any tab). Outside Ceteris it offers no tools. Server instructions tell agents when to call open_file. Plugin version 0.4.1.
- Src: `X:ceteris-tabs/server/ceteris-tabs-mcp.mjs`, `X:ceteris-tabs/.mcp.json`, `X:ceteris-tabs/.claude-plugin/plugin.json`, `X:.claude-plugin/marketplace.json`. Docs: features/tab-control-plugin.md, features/open-file-tool.md, `X:ceteris-tabs/README.md`.
- Ext: runs as `${CETERIS_CONTROL_NODE:-node}` with `ELECTRON_RUN_AS_NODE=1`.
- Port: L for runtime: the GPUI app has no Node. Options: ship a node.exe and point `CETERIS_CONTROL_NODE` at it; or reimplement server and hooks as a subcommand of the Rust exe and publish plugin 0.5 with new command lines (installed 0.4.x plugins would then break unless `CETERIS_CONTROL_NODE` still runs `.mjs`).

### plugin-hooks: Claude Code hooks shipped in ceteris-tabs
- Does: `announce-session.mjs` (SessionStart, sync, reports session id as `agent-session` for shelf/restore/last answer); `open-written.mjs` (PostToolUse Write|Edit|MultiEdit|Bash, async, `open-file`); `agent-state.mjs` (SessionStart, SessionEnd, UserPromptSubmit, PreToolUse AskUserQuestion, PostToolUse/PostToolUseFailure for permission tools, PermissionRequest, Notification types, Elicitation, ElicitationResult, Stop, StopFailure; async; sends only event name, session id, notification type, tool name, source, `at`). Never write to stdout; exit at once outside Ceteris.
- Src: `X:ceteris-tabs/hooks/*`. Docs: ADR-036, 058, 063.
- Port: same runtime question as the MCP server.

### codex-mcp-config: Codex config writer
- Does: Writes or replaces `[mcp_servers.ceteris-tabs]` in `<CODEX_HOME or ~/.codex>/config.toml` (command = Ceteris exe, args = server script, `env_vars = ["CETERIS_CONTROL_PIPE","CETERIS_CONTROL_TOKEN"]`, env `ELECTRON_RUN_AS_NODE=1`), preserving other content, atomic. Status reports configPath, configured, codexInstalled.
- Src: `S:codex-mcp.ts`, IPC `cmd:extensions:codex-mcp-status/install`. Docs: ADR-033.
- Port: S (but the written command changes with the runtime decision).

### extension-setup-card: first start extension checklist
- Does: One card after install or update: Claude Code group (ceteris-tabs plugin, formula images), Codex group (ceteris-tabs server, formula rendering); pre-ticked by which agents exist (`~/.claude`, Codex home). Set up selected: flips switches, writes Codex config, joins shell commands into one line typed into a new terminal without Enter. Later closes; never returns by itself; Settings, Extensions, Open the list. Other first run hints wait for it. Plugin installed check via `~/.claude/plugins/installed_plugins.json` (`ceteris-tabs@ceteris`).
- Src: `S:extension-setup.ts`, `C:ExtensionSetupCard.tsx`, `C:type-into-terminal.ts`, IPC `cmd:extensions:tab-control-status`, `cmd:extensions:get-marketplace-dir`. Docs: features/extension-setup.md, ADR-041.
- Data: settings.extensions.setupSeen.
- Port: S.

### local-marketplace: shipped extensions folder
- Does: Installer ships `resources/extensions` (marketplace `ceteris` with plugins `latex-math` and `ceteris-tabs`) and `resources/guides`; install commands `claude plugin marketplace add "<install>\resources\extensions"` and `claude plugin install ceteris-tabs@ceteris`; update `claude plugin update ceteris-tabs@ceteris`.
- Src: `M:guides.ts`, electron-builder extraResources. Port: S (packaging).

## K. Misc and system integration

### explorer-menu: Explorer context menu
- Does: Settings, System integration: classic menu entry "Open in Ceteris terminal" on folders and folder background (HKCU registry, status read live, not a setting) and Win11 modern menu via a Rust `IExplorerCommand` COM DLL in an MSIX sparse package (dev only so far). Already running: open in new window or recent window tab (`explorerOpenIn`); cold start always new window. PowerShell commands shown for manual install.
- Src: `M:explorer-integration.ts`, `M:platform/windows.ts`, `native/context-menu/` (Rust), `scripts/install-context-menu.ps1`. IPC `cmd:explorer-integration:*`. Docs: 6.6.2, docs/win11-新菜单-验证与UX指南-20260512.md.
- Port: M. Windows only. The Rust DLL can be reused directly.

### autostart-startup: autostart and tray-only start
- Does: Start with Windows (Run key) and startup behaviour open-window / tray-only.
- Src: `M:platform/windows.ts` (`setAutoStart`). Port: S.

### i18n: Chinese and English UI
- Does: Own i18n layer (~400 strings), language system / zh-CN / en-US, system picks zh for zh-* locales; coordinator prompts and last answer notes per language. Some menu labels are hardcoded Chinese.
- Src: `S:i18n.ts`, `R:i18n/`, `C:LanguageProvider.tsx`. Port: M (string tables can be extracted).

### clipboard: clipboard bridge
- Does: All copy/paste through one module; main reads/writes text (`cmd:system:clipboard-read-text/write-text`), image read local only. Copy feedback toast.
- Src: `R:clipboard.ts`, `R:hooks/useCopyToClipboard.ts`. Port: S.

### security-shell: page and IPC hardening
- Does: Window shows only app pages (navigation blocked, links to system browser, http(s) only); IPC from non-app frames rejected; CSP. In GPUI most of this disappears; keep "links open only http(s) in the system browser".
- Src: `M:ipc-sender.ts`, `M:index.ts`. Docs: 14.9. Port: S.

### dev-tooling: dev only helpers (note only)
- Does: Dev CDP debug port, interactive smoke harness (`CETERIS_SMOKE_INTERACTIVE`), perf baseline, devq merge queue, dev window sweeper. Not user features.
- Src: `M:dev-debug-port.ts`, `M:smoke-interactive.ts`, `scripts/*`. Port: skip or replace.

---

## ADR index (dev-build)

001 Electron; 002 Electron IPC over daemon; 003 OSC 1337 cwd; 004 sessions disposable (relaxed by 039); 005 single owner window; 006 equal windows; 007 live settings; 008 path and cwd decoupled, no tombstone; 009 in-memory import, no follow system theme; 010 custom title bar; 011 M1 engineering; 012 rename EasyTerm to Ceteris; 013 Linux last window confirm; 014 name; 015 one folder list with tags; 016 txt/json edit, large files; 017 pdf.js live preview, askpass relay; 018 update check; 019 Claude formula images; 020 name: commands; 021 agent state animations; 022 Codex formula rendering; 023 status filters, coordinator row; 024 tab control (switch removed 2026-11-22); 025 next prompt OpenRouter OAuth; 026 custom themes; 027 celebrations; 028 md and tex editing, OnePage; 029 agent titles; 030 Legado live; 031 Pili; 032 remote setup guide; 033 open_file from any tab; 034 installed agents only, frequent animation; 035 choice notice; 036 tab shelf; 037 full reload; 038 model and effort; 039 restore tabs; 040 code files and lint; 041 extension setup card; 042 main agent; 043 to 046 Reactor rewrite (not on dev-build); 047 type ahead; 048 done notifications; 049 back chip; 050 Link resume; 051 output flow control; 052 user name; 053 skills panel; 054 shape loader; 055 Link test; 056 Link deflate; 057 cute notifications; 058 auto open written files; 059 multi file open, pills; 060 preset prompts; 061 bundled ConPTY, idle cursor; 062 image paste; 063 hook driven agent state; 064 show last answer; 065 and 066 pending (Mica, glyph/font options).
