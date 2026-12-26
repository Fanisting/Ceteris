# Progress: look (shape loader, MD3 shape, window chrome, fonts, toasts)

Branch `gpui/look`, worktree `D:/cgpui/look`. Status values: done, partial, todo.

| Feature | Status | Notes | Verified |
| --- | --- | --- | --- |
| shape-loader | done | `gpui_shell/ceteris/shape_loader.rs`: `ShapeLoader::new(id, size).contained().label(text).delay(d)`, and `centered_overlay(loader)` for a click-through, layout-free overlay. Math in `ceteris/shape_loader.rs` (closed form spring, one clock for every loader in every window, 300 ms delay, 150 ms fade, still shape under reduced motion). Used for: new tab before first output (`terminal/view/ceteris_first_output.rs`, output = any non blank cell, so ConPTY's start sequences do not count), model switch veil, PDF opening, file opening in the viewer (files agent's 300 ms gate kept). Not used for SSH connect (Pebrel's card kept) and the file tree (Pebrel's tree has no loading state to hook yet). | unit tests `ceteris::shape_loader`, GPUI tests `gpui_shell::ceteris::shape_loader::tests`, `terminal::view::ceteris_first_output::tests`; sandbox shot look-loader.png |
| md3-look | partial | `gpui_shell/ceteris/look.rs`: block radius 8 px on gpui-component widgets through `apply_shape` (hook in `theme.rs`), menus 12 px, Ceteris widgets read `BLOCK_RADIUS`. Window frame colour: a custom theme with explicit UI colours (every Ceteris theme) paints title bar, sidebar and tab strip with its `shell` anchor (`--color-bg-secondary`) through `look::frame_color` (hook in `theme.rs::apply_shell_opacity`); Pebrel themes keep panel over shell. Pebrel widgets that hard code their radius (about 50 `rounded(px(6.0))`) and Pebrel motion are kept. | unit tests `gpui_shell::ceteris::look`; sandbox shot look-pearl-lapis.png |
| window-chrome | partial | Pebrel's frameless title bar kept (snap layouts, drag, controls). App name "Ceteris" in Segoe Script after the settings button with the click easter egg (hop, sparkles, bubble with 5 lines). Sidebar layout only; top tabs layout unchanged. Window badge and Link view switch belong to w4-link. No macOS style option (Windows only port). | sparkle unit test; sandbox shots look-main.png, look-egg.png |
| fonts-zoom | partial | Pebrel's font family, terminal size (4 to 96), UI font and UI font size (10 to 24) and Ctrl+wheel zoom are kept. Added: terminal line height (1.0 to 2.0, Ceteris settings page, overrides the theme's) and cross window sync of terminal font changes (`workspace/ceteris_font_sync.rs`). UI zoom 75 to 150% maps to Pebrel's UI font size instead (decision listed below). | settings unit tests |
| toasts | done | Pebrel's toast layer kept (three cards, bottom right, slide motion). Every notice gets the block radius and 13 px text through `look::notice_shape` (hook in `toast.rs::push_with_duration`). Update notices are in-app toasts (`update_notice.rs`), never system notifications. | |

## Conflicts with Pebrel, kept Pebrel's

- Terminal font size range 4 to 96 (Ceteris 8 to 24) and Ctrl+wheel 4 to 64.
- UI zoom: Pebrel scales the UI by font size (10 to 24 px); there is no separate zoom factor.
- SSH connect: Pebrel's connect card with particles stays instead of the shape loader.
- Notice colours: Pebrel popover surface, not MD3 surface container high (colour tables belong to the themes port).
- Dialog radius stays Pebrel's 12 px (Ceteris 28 px).

## Coverage packages 9 and 10 (gpui/look2)

- security-shell: links from terminal output and the answer reader open only when http(s) (`ceteris/link_policy.rs`); other schemes get a toast. Local file links are unchanged. Unit tests.
- explorer-menu: Ceteris settings group "Explorer" with the live registry status (`platform/explorer_menu.rs`, same keys as the installer; development builds never write) and "Open Explorer folders in a new window" (`ceteris_explorer_new_window`, default on, honoured in `main.rs::try_hand_over_to_resident`). Shot look-explorer-row.png. Windows 11 modern menu not done (COM DLL).
- md3-look: every remaining 6 px radius is the 8 px block radius; dialogs keep 12 px (user decision). Context menus fade in (200 ms, emphasized decelerate) and settings pages fade (150 ms); reduced motion skips both. Dialogs keep gpui-component's own slide and fade.
- fonts-zoom: recommended group (Cascadia Mono, JetBrains Mono, Consolas, LXGW WenKai Mono) in the terminal font picker, missing ones marked. Shot look-font-recommended.png.
- legado-live: the Windows Accent themes follow accent changes (2 s registry poll, `workspace/ceteris_accent_watch.rs`). Not verified live: changing the real accent would touch the user's system settings.
- shape-loader: the file tree shows the loader while a folder is read (after 300 ms).
