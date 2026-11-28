# Progress: files (file tree, viewer, editors)

Branch `gpui/files`, worktree `D:/cgpui/files`. Status values: done, partial, todo.

| Feature | Status | Notes | Verified |
| --- | --- | --- | --- |
| viewer-shell | partial | Sandbox screenshots D:/cgpui/shots/files-viewer-*.png. Files open beside the focused terminal pane: left half beside a lone pane, covering its pane in splits, Pebrel doc tab when no terminal tab is active. Header pills (click switches, click current copies name, x or middle click removes, "+N" menu), copy name, copy contents (unsaved edits included, refused for large files), close, live refresh (1.5 s poll, reload after two equal changed stamps, never over unsaved edits). PDF slot `gpui_shell/ceteris/viewer.rs::PDF_VIEW`: w3-pdf's factory `pdf_view` flips it at merge (whoever merges second); per window Slides memory (PdfViewEvent::ModeChanged / set_mode) not wired yet. Enter motion (slide and fade, MotionRole::Enter). Missing: 300 ms "Opening" loader. | unit tests `ceteris::file_viewer`, GPUI tests `gpui_shell::ceteris::viewer::tests` |
| auto-open-written | done (app side) | `tabctl.open_file` (and the open-written hook through it) calls `tab.open` with `beside_pane` and `also`, which shows the files beside the caller's pane; PDFs keep `tab.open` as document tabs until the PDF view registers. | `runtime_api::tab_control` tests |
| file-tree | partial | One click opens a supported file beside the terminal. Tree stays in Pebrel's right drawer; placing it in the sidebar bottom card belongs to `sidebar-bottom-panel`. Rename from the context menu (inline name row; follows into viewer pills and pins); no slow double click rename; no 300 ms loader. | |
| file-tree-new-file | partial | Sandbox: draft.md created and opened (files-tree-new-file2.png). + in the header and New file in the context menu (folder: inside, file: beside); inline name row, Enter creates, Esc or empty cancels, taken names refused and never truncated; txt/json/md open at once. | unit tests `ceteris::file_tree_ops` |
| file-tree-pins | partial | Pin to top in the folder menu, blocks under the header, click shows the folder (Pebrel custom root), click again or switching tab returns, x unpins. Stored in `ceteris_file_tree_pins.json` in the data dir (shared by windows). Pins follow renames made in the tree; no remote pins. | unit tests `ceteris::file_tree_pins` |
| file-tree-explorer | done | Folder: Open in File Explorer; file: Pebrel's Reveal (selects it). Delete goes to the Recycle Bin without a confirm (`SHFileOperationW` with `FOF_ALLOWUNDO`). | |
| image-viewer | done | Fit whole picture on open, zoom buttons and fit in the header, Ctrl+wheel zoom at the pointer, plain wheel scrolls a zoomed picture, drag pan, reload keeps zoom. SVG not shown (no rasterizer). | `display::image_viewer` tests |
| markdown-view | partial | Pebrel's reader: opens rendered, native math, source toggle. OnePage look (coloured headings, warm page) not ported: `TextViewStyle` in the gpui-component fork has no heading or emphasis colours. | |
| text-editing | partial | Pebrel editor reused (save, undo). Ceteris drafts that survive a closed window and the external change conflict notice are not ported. | |
| code-files | partial | Sandbox: ruff via uvx listed 3 problems after Ctrl+S (files-viewer-lint.png). Extension table of the Electron build; highlighting where the component library has a grammar (no R, Julia, Stata, SAS, Fortran, GAMS, MATLAB grammars: plain text). Lint after save with ruff / lintr / sqlfluff: wavy underlines with hover, problem panel (click jumps, Hide folds), install command when missing; never installs or fixes. | unit tests `ceteris::code_lint` |
| large-text-files | done | Text over 2 MB opens read only in 512 KiB pages with a slider; lines never split. | unit tests `ceteris::large_text` |
| formula-codex | covered by Pebrel | Pebrel's native terminal math overlay renders `$$..$$`, `\(..\)`, `\[..\]` in place, always on. The Codex AGENTS.md instruction button is not ported. | |
| formula-claude | open question | Pebrel renders Claude's TeX natively and shows OSC 1337 images; the Electron latex-math plugin path (XTVERSION, placeholder blanking, terminal-look.json) is not ported. | |

## Red line conflicts in Pebrel's file features

- Pebrel asks before closing a window or tab with unsaved editor changes (`workspace/documents.rs::confirm_files_close`). Ceteris never confirms on close and keeps drafts instead. Not changed yet.
- The file tree path bar can be edited by typing a path (`file_tree/path_bar.rs`). Ceteris never makes the user type a path. Not changed yet.
- Pebrel's delete asked for confirmation; Ceteris deletes to the Recycle Bin at once (changed).
