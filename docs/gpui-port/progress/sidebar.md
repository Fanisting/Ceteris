# Sidebar, folders and launcher (agent: sidebar, branch gpui/sidebar)

One line per feature id from `ceteris-features.md`. Status: done / partial / todo.

| Feature | Status | Notes and verification |
| --- | --- | --- |
| folder-list | partial | FOLDERS section above Pebrel's TABS list; `bookmarks.json` v1 compatible store with .bak and unreadable-file keep; add by + (native picker) or Explorer drop; rename, drag reorder, default template, remove, temporary folders, unreachable scan, parent suffix names. Missing: Local/Remote segment, tabs of other windows. Unit tests `ceteris::folders`. |
| session-row-behaviour | partial | Tab rows under an open folder reuse Pebrel's status glyphs, tab menu, inline rename, middle click close. Missing: rows for tabs held by other windows (focus owner), drag a folder onto the terminal area. |
| status-filters | done | Running / Needs you chips mapped from Pebrel's `SidebarActivity`; combine with tags. Unit tests `status_filter`, `folder_sidebar::tests`. |
| folder-tags | partial | Tag chips filter (multi select narrows), colour from the Electron hash or a picked palette id, right click colour / rename (merge) / delete, folder menu tag toggles and New tag. Unit tests `ceteris::folder_tags`, `folders_tests`. |
| new-tab-page | partial | Main area page for a folder with no tab: greeting (profile user name), shells, installed agents with the main agent as a full width card, refresh, frequent hop and favourite star, click counts in `template-usage.json`. Missing: main agent Change button, update dots (agent-updates). |
| launch-templates | partial | 22 built-in agents plus Shell with Electron ids and commands, `templates.json` overrides and custom templates, installed scan off the UI thread. Missing: template editor in Settings, Admin Shell, env per template. |
| ghost-tab | partial | Dashed quick launch row under the selected folder, right click picks agents (setting `ceteris_quick_launch`), first run tip with Got it. Lives in the sidebar, not in the top tab strip. |
| back-chip | done | Chip before the filters, toggles between the last two tabs, skips closed tabs. Unit tests `ceteris::recent_sessions`. |
| folder-blocks | partial | List or pebbles switch in the header (setting `ceteris_folder_layout`); pebbles open a folder's tabs under a back row. |
| sidebar-bottom-panel | partial | 32 px button row at the sidebar bottom: one button per registered panel (`panels::specs()`, e.g. preset prompts) opens it as a card in the sidebar, one at a time; file tree toggles Pebrel's Files drawer. Card height fixed (no drag resize yet). |
| folder-agent-defaults-row | todo | Hook point `FOLDER_EXTRAS` in `folder_sidebar/rows.rs` for the model-effort feature. |

`ceteris::tab_folders` delegates to `tab_control` (merged); split panes inherit their tab's folder; launches record the template id.

Sandbox run 2026-11-28 (debug build, temp CETERIS_CONFIG_DIR and agent config dirs, clicks posted to my own window): shots D:/cgpui/shots/sidebar-1-start.png (folders, tags, unreachable folder, ghost row and tip), sidebar-2-new-tab-page.png, sidebar-3-launched.png (a launch from the page lands under its folder), sidebar-4-pebbles.png, sidebar-5-pebble-open.png, sidebar-6-folder-menu.png, sidebar-8-renamed.png (inline rename saved to bookmarks.json).

Verified so far: `cargo test -p pebrel --bin ceteris --features pebrel/gpui-shell ceteris` 42 passed (before the last merge), `cargo test -p pebrel-settings ceteris` passed. No screenshots yet.
