# Progress: files (file tree, viewer, editors)

Branch `gpui/files`, worktree `D:/cgpui/files`. Status values: done, partial, todo.

| Feature | Status | Notes | Verified |
| --- | --- | --- | --- |
| viewer-shell | partial | Files open beside the focused terminal pane (half beside a lone pane, card over its pane in splits, Pebrel doc tab when no terminal tab is active). Pills, copy name, copy contents, close, live refresh. PDF slot `viewer::PDF_VIEW`. No opening animation or 300 ms loader yet. | unit tests (`ceteris::file_viewer`) |
| file-tree | partial | Single click opens a supported file beside the terminal. Tree stays in Pebrel's right drawer; moving it into the sidebar bottom card belongs to `sidebar-bottom-panel`. No rename yet. | |
| file-tree-new-file | partial | + in the header and New file in the menu; inline name row, Enter creates, Esc or empty cancels, never truncates; txt/json/md open at once. | unit tests (`ceteris::file_tree_ops`) |
| file-tree-pins | partial | Pin to top (folder menu), blocks under the header, click shows the folder, click again returns; × unpins. Stored in `ceteris_file_tree_pins.json`. No rename following wired yet; no remote pins. | unit tests (`ceteris::file_tree_pins`) |
| file-tree-explorer | partial | Folder: Open in File Explorer; file: Pebrel's Reveal (selects it). Delete goes to the Recycle Bin without a confirm. | |
| markdown-view | todo | Pebrel's live Markdown reader with native math is reused as is (opens rendered); OnePage look not ported. | |
| text-editing | todo | Pebrel editor reused; drafts across closed windows and conflict notice not checked. | |
| code-files | todo | Ceteris extension table in `ceteris::file_viewer`; highlighting only where the component library has a grammar; no lint yet. | |
| large-text-files | todo | Pebrel truncates at 8 MB; no paged view. | |
| image-viewer | partial | Fit on open (contain), zoom buttons in the header, Ctrl+wheel zoom, wheel scroll, drag pan. | |
| auto-open-written | todo | Entry point `NebulaWorkspace::ceteris_show_files_beside(pane_id, paths, ...)` for tabsmcp's `tabctl.open_file`. | |
| formula-claude | todo | | |
| formula-codex | todo | | |

## Red line conflicts found in Pebrel's file features

- Pebrel asks before closing a window or tab with unsaved editor changes (`workspace/documents.rs::confirm_files_close`). Ceteris never confirms on close and keeps drafts instead.
- The file tree path bar can be edited by typing a path (`file_tree/path_bar.rs`). Ceteris never makes the user type a path.
- Pebrel's delete asked for confirmation; Ceteris deletes to the Recycle Bin at once (changed).
