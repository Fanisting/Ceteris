# Progress: file tree polish (coverage package 5)

Branch `gpui/tree`, worktree `D:/cgpui/look`. Status values: done, partial, todo.

| Feature | Status | Notes | Verified |
| --- | --- | --- | --- |
| file-tree-new-file | done | Right click on the blank space under the rows (or in an empty folder): New file in the shown folder, the same name row as the + button. Not offered for WSL guest trees, like the + button. `workspace/file_tree/ceteris.rs` (`MenuSpot`, `spot_items`, `ceteris_open_spot_menu`). | unit tests `file_tree::ceteris::tests`; shots tree-4-blank-menu.png, tree-6-new-file-row.png (file created) |
| file-tree-pins | partial | Right click on the header: Pin to top or Unpin for the shown folder. Right click on a pin block: Unpin. Still missing: remote pins, import of Electron pins. | unit tests; shots tree-3-header-menu.png, tree-5-pin-menu.png |
| file-tree-explorer | done | Open in File Explorer on the header, the pin blocks and the blank space; it opens the folder itself. A WSL guest tree opens its `\\wsl.localhost` path. | unit tests; shots tree-3 to tree-5 |
| sidebar-bottom-panel | done | The files button opens the tree as the bottom card, one card at a time (`workspace/file_tree/card.rs`). The card keeps the window's single tree model open on Files and the right drawer hides; another drawer view (Git, document details) closes the card; the drawer button moves the tree to the right. SSH tabs show Pebrel's remote browser in the card, as in the drawer. The open card is not remembered across restarts (same as the prompts and skills cards). | GPUI tests `file_tree::card::tests` (4); shot tree-2-card.png |
| folder-blocks | done | Pebbles take drags like folder rows (`Folders::move_onto`, saved to bookmarks.json); width fits the name and is cut only at the sidebar width. | unit test `ceteris::folders::tests::a_folder_dropped_on_another_takes_its_place`; shots tree-8-pebbles.png, tree-9-pebble-dragged.png (bookmarks.json order checked) |
| file-tree (loader) | done | Already done by package 9 (shape loader while a folder is read). | |
