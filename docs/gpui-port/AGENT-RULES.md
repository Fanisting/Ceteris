# Rules for agents porting Ceteris to GPUI

You are one of several agents working in parallel. A coordinator session merges your branch.

## Goal
Ceteris (terminal app for AI coding agents) rebuilt on Pebrel's Rust GPUI code in `gpui/`,
Windows only. Keep Pebrel's good features; keep every feature of the Electron build.
Specs: `docs/gpui-port/ceteris-features.md` (what Ceteris does, by feature id) and
`docs/gpui-port/pebrel-map.md` (how the code is laid out, extension recipes, hotspots).
The Electron source of truth for behaviour is the dev-build checkout at `D:/ceteris-wt-preview`
(read only).

## Where you work
* Your worktree and branch are given in your prompt. Commit only there. Never push, never
  touch other worktrees, never `git stash`, never force anything.
* Cargo: run from `<worktree>/gpui` with `CARGO_TARGET_DIR=D:/ceteris-gpui-target/<your name>`
  (given in your prompt; it is pre-seeded with a full debug build, so the first build is
  incremental). Toolchain comes from `gpui/rust-toolchain.toml` (1.97.1).
* Once per worktree, fetch the bundled ConPTY (Pebrel keeps it out of git):
  `pwsh -File gpui/scripts/prepare-windows-runtime.ps1 -Destination <absolute worktree path>/gpui/assets/windows/conhost`.
  Also init the MuPDF submodules as build.rs tells you, and set
  `CETERIS_MUPDF_CACHE_DIR=D:/ceteris-gpui-target/mupdf/ceteris-mupdf`.
* App build: `cargo build -p pebrel --bin pebrel --features pebrel/gpui-shell` (after the
  rebrand the binary may be `ceteris`; check `pebrel_app/Cargo.toml`). Tests:
  `cargo test -p <crate>` for crates you touched. Run every cargo build, check or test through
  `bash D:/cgpui/cargo-slot.sh <cargo args>` (same args as cargo): it allows 4 builds machine wide
  and sets `CARGO_BUILD_JOBS=6`, because many agents at once ran the machine out of memory and
  builds were killed. Run long builds in the foreground or wait for them; do not start two; run the whole `cargo test --workspace`
  once before your final commit if time allows, and report failures you did not cause.

## Safety (hard rules)
* Never read, write or delete `%APPDATA%\Ceteris` (the user's real Electron data),
  `%APPDATA%\Pebrel`, `~/.claude`, `~/.codex`, or any other real agent config.
* Every time you start the app, set these first, all pointing into a temp folder you made:
  `PEBREL_CONFIG_DIR` (or the renamed `CETERIS_CONFIG_DIR` once it exists),
  `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `XDG_CONFIG_HOME`, `PI_CODING_AGENT_DIR`,
  `KIMI_CODE_HOME`, `COPILOT_HOME`. The app installs agent hooks into those configs and a
  guard rewrites them; it must only ever see the temp copies.
* Set the same temp variables for `cargo test` too, not only for app runs: Pebrel's tests
  run real code paths (toasts registered an HKCU app id key and created
  %APPDATA%\CeterisNext once). Never write HKCU or HKLM from a test.
* Do not run the self-updater or installer. Do not start real agents (claude, codex) from
  a test; use a fake script on PATH if you need one.
* Never click an agent launch button (new tab page, quick launch, ghost row) in a sandbox run.
  Pebrel rebuilds PATH from the registry, so a fake `claude.cmd` on PATH is skipped and the real
  agent starts. Test launches with a Shell template, or through unit tests with a fake pane.
* Kill only processes you started, matched by PID and full exe path.
* Screenshots: capture only your own window (PrintWindow on your process), never the screen.
  Call user32 `SetProcessDPIAware()` before the first GetWindowRect: the display runs at 150%,
  and a DPI-unaware PowerShell gets a scaled-down rect, so the shot is a top-left crop that
  misses notices at the bottom right. Posted click coordinates are then full size. Example:
  D:/cgpui/look-tmp/look-run.ps1.

## Code style
* Fail loud. No swallowed errors, no fabricated defaults, no defensive null checks for
  things that cannot be null, no compat shims for Pebrel or Nebula. Errors carry the
  operation, key values and a next step.
* Follow Pebrel's conventions (gpui/AGENTS.md, architecture/file-budgets.txt, the
  scripts/check_*.py checks; run them without `--base`). The prohibited-names check is being
  removed for Ceteris; ignore it if it still exists.
* Every user-visible string goes through i18n with en-US and zh-CN both filled.
* New Ceteris code goes in new files/modules where possible; keep edits to hotspot files
  (listed in pebrel-map.md section 6) small and append-only to ease merges.
* Comments explain why, not what. File headers say purpose and what not to do there.

## Commits and report
* Conventional Commits, `<type>(<scope>): <subject>`, lower case, 50 chars or less.
  No em or en dashes and no " - " as punctuation in any prose, comments or messages.
  End every commit message with: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`
* One commit per finished piece. Commit early enough that work is never lost.
* Final reply to the coordinator: branch and head sha; what works and how you verified it
  (tests run, screenshots); what is missing or broken; any decision the user must make.
