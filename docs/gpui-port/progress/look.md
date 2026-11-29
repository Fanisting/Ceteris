# Progress: look (shape loader, MD3 shape, window chrome, fonts, toasts)

Branch `gpui/look`, worktree `D:/cgpui/look`. Status values: done, partial, todo.

| Feature | Status | Notes | Verified |
| --- | --- | --- | --- |
| shape-loader | done | `gpui_shell/ceteris/shape_loader.rs`: `ShapeLoader::new(id, size).contained().label(text).delay(d)`, and `centered_overlay(loader)` for a click-through, layout-free overlay. Math in `ceteris/shape_loader.rs` (closed form spring, one clock for every loader in every window, 300 ms delay, 150 ms fade, still shape under reduced motion). Used for: new tab before first output (`terminal/view/ceteris_first_output.rs`), model switch veil, PDF opening, text file opening in the viewer. | unit tests `ceteris::shape_loader`, GPUI tests `gpui_shell::ceteris::shape_loader::tests` |
| md3-look | partial | `gpui_shell/ceteris/look.rs`: block radius 8 px on gpui-component widgets through `apply_shape` (hook in `theme.rs`), menus 12 px, Ceteris widgets read `BLOCK_RADIUS`. Pebrel widgets that hard code their radius (about 50 `rounded(px(6.0))`) and Pebrel motion are kept. | unit test `gpui_shell::ceteris::look` |
| window-chrome | partial | Pebrel's frameless title bar kept (snap layouts, drag, controls). App name "Ceteris" in Segoe Script after the settings button with the click easter egg (hop, sparkles, bubble with 5 lines). Sidebar layout only; top tabs layout unchanged. Window badge and Link view switch belong to w4-link. No macOS style option (Windows only port). | sparkle unit test, sandbox screenshot |
| fonts-zoom | partial | Pebrel's font family, terminal size (4 to 96), UI font and UI font size (10 to 24) and Ctrl+wheel zoom are kept. Added: terminal line height (1.0 to 2.0, Ceteris settings page, overrides the theme's) and cross window sync of terminal font changes (`workspace/ceteris_font_sync.rs`). UI zoom 75 to 150% maps to Pebrel's UI font size instead (decision listed below). | settings unit tests |
| toasts | done | Pebrel's toast layer kept (three cards, bottom right, slide motion). Every notice gets the block radius and 13 px text through `look::notice_shape` (hook in `toast.rs::push_with_duration`). Update notices are in-app toasts (`update_notice.rs`), never system notifications. | |

## Conflicts with Pebrel, kept Pebrel's

- Terminal font size range 4 to 96 (Ceteris 8 to 24) and Ctrl+wheel 4 to 64.
- UI zoom: Pebrel scales the UI by font size (10 to 24 px); there is no separate zoom factor.
- SSH connect: Pebrel's connect card with particles stays instead of the shape loader.
- Notice colours: Pebrel popover surface, not MD3 surface container high (colour tables belong to the themes port).
- Dialog radius stays Pebrel's 12 px (Ceteris 28 px).
