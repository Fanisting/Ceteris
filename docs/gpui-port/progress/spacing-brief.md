# Brief: apply option B shapes and spacing to one area

Goal: every corner and gap in your area follows `docs/gpui-port/shape-spacing.md` (read it
first, whole). The tokens are already set on branch `gpui/spacing`: `display/ui/tokens.rs`
(radius, space) and `gpui_shell/ceteris/look.rs` (BLOCK_RADIUS 10, MENU_RADIUS 12,
CARD_RADIUS 16, ITEM_RADIUS 8, CARD_PAD 20, TITLE_GAP 12, BLOCK_GAP 16, notice helpers).
gpui-component's `theme.radius` is 10 and `theme.radius_lg` is 12.

What to do in your files:
1. Replace every literal corner (`rounded(px(5.0))`, `rounded_sm()`, `rounded_lg()`,
   `rounded_md()`, numbers in consts) with the token the table assigns to that kind of thing.
   Keep `rounded_full()` for dots, switches, scrollbars, pills that are meant to be pills.
2. Fix gaps: equal padding on all sides of a card, a 4 px grid, the values in the spacing
   table, icon centred on the first text line, a reserved icon column in menus and lists.
   Where a screen is visibly cramped, give it the table's values; do not invent new ones.
3. Do not change colours, fonts, behaviour, or text. Do not refactor beyond what the change
   needs. Comments: say why a non-token value stays (for example a 2 px bar).
4. Before you finish, grep your area for `rounded(px(` and `rounded_(sm|md|lg|xl)\(`: what is
   left must be justified in a comment.

Build and check (rules in `docs/gpui-port/AGENT-RULES.md`, read the Safety section):
* Work in your own worktree and target named in your prompt; run cargo only through
  `bash D:/cgpui/cargo-slot.sh` from `<worktree>/gpui`, with
  `CETERIS_MUPDF_CACHE_DIR=D:/ceteris-gpui-target/mupdf/ceteris-mupdf`.
  Build: `build -p pebrel --bin ceteris --features pebrel/gpui-shell`.
* Tests: `test -p pebrel --features gpui-test-support <filter>` for modules you touched (set the
  sandbox env vars from the Safety section for tests too). Golden or layout tests that pin an
  old number: update the expectation when the new value is the spec value, and say so.
* Look at your screens before and after. Scripts (copy them, do not edit the originals):
  `C:/Users/Xuhang/AppData/Local/Temp/claude/s/230776606952/scratchpad/launch.ps1 -Exe <exe>
  -Data <your temp folder>` prints the pid of a sandboxed window; `shot.ps1 -ProcessId <pid>
  -Out <png>` captures it (150% scale: image px = 1.5 x logical px); `click.ps1 -ProcessId <pid>
  -X -Y [-Right]` posts a click at image coordinates. Never click agent launch buttons
  (new tab page agent cards, the quick launch box right of the tabs, ghost rows): they start
  the real agent. Kill only the pid you started, after checking its command line.
* Commit on your branch in small commits, Conventional Commits, subject lower case, scope
  `gpui`, ending with the Co-Authored-By line from your instructions. Do not merge, push or
  touch other worktrees.

Report back: what you changed per screen, before and after screenshot paths, values you could
not fit to the table and why, test results.
