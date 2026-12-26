# Progress: files (file tree, viewer, editors)

Branch `gpui/files`, worktree `D:/cgpui/files`. Status values: done, partial, todo.

| Feature | Status | Notes | Verified |
| --- | --- | --- | --- |
| viewer-shell | partial | Sandbox screenshots D:/cgpui/shots/files-viewer-*.png. Files open beside the focused terminal pane: left half beside a lone pane, covering its pane in splits, Pebrel doc tab when no terminal tab is active. Header pills (click switches, click current copies name, x or middle click removes, "+N" menu), copy name, copy contents (unsaved edits included, refused for large files), close, live refresh (1.5 s poll, reload after two equal changed stamps, never over unsaved edits). PDF slot `gpui_shell/ceteris/viewer.rs::PDF_VIEW`: w3-pdf's factory `pdf_view` flips it at merge (whoever merges second); per window Slides memory (PdfViewEvent::ModeChanged / set_mode) not wired yet. Enter motion (slide and fade, MotionRole::Enter). Plain spinner with "Opening…" after 300 ms while text loads (shape loader comes from the look agent). | unit tests `ceteris::file_viewer`, GPUI tests `gpui_shell::ceteris::viewer::tests` |
| auto-open-written | done (app side) | `tabctl.open_file` (and the open-written hook through it) calls `tab.open` with `beside_pane` and `also`, which shows the files beside the caller's pane; PDFs keep `tab.open` as document tabs until the PDF view registers. | `runtime_api::tab_control` tests |
| file-tree | partial | One click opens a supported file beside the terminal. Tree stays in Pebrel's right drawer; placing it in the sidebar bottom card belongs to `sidebar-bottom-panel`. Rename from the context menu (inline name row; follows into viewer pills and pins); no slow double click rename; no 300 ms loader. | |
| file-tree-new-file | partial | Sandbox: draft.md created and opened (files-tree-new-file2.png). + in the header and New file in the context menu (folder: inside, file: beside); inline name row, Enter creates, Esc or empty cancels, taken names refused and never truncated; txt/json/md open at once. | unit tests `ceteris::file_tree_ops` |
| file-tree-pins | partial | Pin to top in the folder menu, blocks under the header, click shows the folder (Pebrel custom root), click again or switching tab returns, x unpins. Stored in `ceteris_file_tree_pins.json` in the data dir (shared by windows). Pins follow renames made in the tree; no remote pins. | unit tests `ceteris::file_tree_pins` |
| file-tree-explorer | done | Folder: Open in File Explorer; file: Pebrel's Reveal (selects it). Delete goes to the Recycle Bin without a confirm (`SHFileOperationW` with `FOF_ALLOWUNDO`). | |
| image-viewer | done | Fit whole picture on open, zoom buttons and fit in the header, Ctrl+wheel zoom at the pointer, plain wheel scrolls a zoomed picture, drag pan, reload keeps zoom. SVG not shown (no rasterizer). | `display::image_viewer` tests |
| markdown-view | partial | Pebrel's reader: opens rendered, native math, source toggle, outline hidden in the viewer. OnePage colours in our code: warm page and text per light/dark, one colour per heading level (`gpui_shell/ceteris/onepage.rs`, hook in `file_editor/preview.rs`). Not ported: bold and italic colours, quote bar, grid tables (the pinned `TextViewStyle` has no hooks). | sandbox screenshot D:/cgpui/shots/files-onepage.png |
| text-editing | done | Pebrel editor reused. Unsaved edits are kept as drafts in `ceteris_drafts/` (debounced 400 ms, flushed on viewer, tab and window close) and restored on the next open with a notice; undo returns to the file. Pebrel's save/discard prompt on close is removed. While a file has unsaved edits and changes on disk, the viewer says so and never reloads; Pebrel's save already refuses to overwrite it. | GPUI test `unsaved_edits_come_back_as_a_draft`, unit tests `ceteris::text_drafts` |
| code-files | partial | Extension table of the Electron build. Highlighting: the component library's grammars, plus R (`tree-sitter-r` 1.3.0), SAS (`tree-sitter-sas` 0.4.2) and MATLAB/Dynare (`tree-sitter-matlab` 1.3.4) with vendored queries in `res/ceteris/grammars/` (capture names mapped to library names, `gpui_shell/ceteris/grammars.rs`), and Stata through a ported tokenizer painted as editor decorations (`ceteris/stata_highlight.rs`). Julia, Fortran and GAMS stay plain text (not approved). Lint after save with ruff / lintr / sqlfluff: wavy underlines with hover, problem panel, install command when missing. | grammar tests per language (`gpui_shell::ceteris::grammars`), unit tests `ceteris::stata_highlight`, `ceteris::code_lint` |
| large-text-files | done | Text over 2 MB opens read only in 512 KiB pages with a slider; lines never split. | unit tests `ceteris::large_text` |
| formula-codex | covered by Pebrel | Pebrel's native terminal math overlay renders `$$..$$`, `\(..\)`, `\[..\]` in place, always on. The Codex AGENTS.md instruction button is not ported. | |
| formula-claude | covered by Pebrel | Coordinator decision: Pebrel's native terminal math renders Claude's TeX; the latex-math plugin path is not ported. | |

## Red line conflicts in Pebrel's file features

- Pebrel asked before closing a window or tab with unsaved editor changes. Removed: drafts keep the edits (coordinator decision).
- The file tree path bar could be edited by typing a path. Removed: the current crumb no longer opens a path field and the "choose a path" button is gone; crumbs still navigate by click (coordinator decision).
- Pebrel's delete asked for confirmation; Ceteris deletes to the Recycle Bin at once (changed).

## Grammar crates for code-files (user approved R, SAS, MATLAB and a Stata tokenizer on 2026-11-29; Julia and Fortran not added)

All from crates.io, all depend only on `tree-sitter-language` 0.1 (works with the `tree-sitter` 0.26 already in Cargo.lock). Sizes are the generated parser sources compiled into the binary.

| Language | Crate | Licence | .crate download | parser.c | Queries shipped |
| --- | --- | --- | --- | --- | --- |
| R | `tree-sitter-r` 1.3.0 | MIT | 0.2 MB | 3.9 MB | highlights, locals, tags |
| Julia | `tree-sitter-julia` 0.23.1 | MIT | 2.6 MB | 53 MB | highlights |
| SAS | `tree-sitter-sas` 0.4.2 | MIT | 0.1 MB | 1.6 MB | highlights, tags |
| Fortran | `tree-sitter-fortran` 0.6.0 | MIT | 1.5 MB | 35 MB | highlights, locals, folds |
| MATLAB (.m, .mod) | `tree-sitter-matlab` 1.3.4 | MIT | 0.2 MB | 3.6 MB | editor specific folders (helix, neovim) |
| Stata | none on crates.io | | | | would need a vendored grammar or a small hand written tokenizer like the Electron `stata-mode.ts` |

Julia and Fortran have very large generated parsers (slower clean builds, a few MB more binary). Each grammar also needs registering with the component library's highlighter registry.

## Known failure not caused by this branch

`cargo test -p pebrel --test i18n_contract`: `embedded_translations_stay_within_the_initial_payload_budget` fails because all translations together exceed Pebrel's 256 KiB budget. rewrite/gpui a805b0a alone is at 265436 bytes and d8ceac0 at 267743; this branch adds about 400 bytes on top. Raising the budget or trimming strings is a coordinator decision.

## 2026-11-29 round

- PDF Scroll | Slides is remembered per file beside a pane (`viewer/pdf_mode.rs`).
- PDF links: `ceteris_mupdf` reads links (`fz_load_links`, rect plus URI or page) into `PageText`; a plain click opens http(s) in the browser or shows the linked page (mupdf crate test `links_give_uri_or_page_and_hit_in_display_points`).
- SVG pictures open in the image viewer (resvg, 2048 px long side).
- Slow second click on the selected tree row renames it (0.5 to 1.5 s).
- Sandbox screenshots in D:/cgpui/shots: files-pdf-scroll.png, files-pdf-slides.png (via CETERIS_DEV_PDF=slides,page=2), files-code-r.png, files-code-stata.png, files-svg.png.
- Known: in the default dark theme the highlight theme's comment colour is close to the text colour, so R and Stata comments read as plain text; that is the theme, not the grammars. Links were tested in the engine, not clicked in the sandbox (clicks need the foreground).

## 2026-12-01 round: remote files in the viewer (on w4-remote's gpui/remote e48a00b)

- Remote copies open read only (no typing, block or object edits, no save) with a "Remote, read only" chip whose tooltip is server:path (`viewer/remote.rs`, `file_editor/ceteris.rs`).
- A failed background refresh shows "Cannot refresh: reason. Click to retry."; a refused login shows "Sign-in needed ... Click to sign in." and never prompts from the background; the click retries with the user present (`remote_view::retry`).
- A recopied remote PDF keeps its view entity, so the PDF view keeps page and zoom through its own swap (GPUI test).
- tabctl.open_file and the open-written hook work for panes in SSH folders: paths resolve against the remote folder, a background stat checks each file, and `tab.open` gets `remote` so files open through `remote_view`.
- Debug stub `CETERIS_DEV_REMOTE=<local>|<server>|<path>|<state>` for screenshots without a server: D:/cgpui/shots/files-remote-cannot.png, files-remote-signin.png.
