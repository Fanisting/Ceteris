# File viewer beside the terminal

Ceteris can show a file next to your terminal, so you do not have to switch apps. It opens PDFs, images, Markdown, text, JSON and LaTeX files.

Turn on the file panel, then click a file in the tree. With one terminal open, the file appears on the left and the terminal stays on the right. Images and Markdown are read-only. Text, JSON, Markdown and LaTeX can be edited, see [Text file editing](text-file-editing.md).

Drag the line between the file and the terminal to give one of them more room. A double click makes them even again. Each side keeps at least 200 pixels, and both take their new width when you let go. The tab remembers the width until you quit Ceteris, also for the next file you open there.

Images open fitted to the pane. Use the zoom buttons in the header, or hold Ctrl and turn the wheel (or pinch on a touchpad), to make a picture bigger or smaller. A picture larger than the pane scrolls, and you can drag it to move around. The fit button shows the whole picture again.

PDFs, images and Markdown refresh by themselves when the file changes. This suits a LaTeX workflow where you change a line and compile again. See [Live PDF preview](live-pdf-preview.md).

Click the file name at the top of the viewer to copy the name. For text, code and Markdown files, the copy button right after the name copies the whole contents, including edits you have not saved yet. Files too large to edit are not copied. For a file on an SSH server, the arrow next to it downloads the file to your computer.

Open a second file beside the same tab and the name turns into a row of small pills, one per file, the shown one filled. Click a pill to switch to that file; click the filled one to copy its name. The × on a pill, or a middle click, takes it off the row. Files that do not fit the header fold into a "+N" pill that opens a list. Closing the viewer clears the row.

The same viewer works for local folders and, read-only, for folders on SSH servers.

Related: [ADR-016](../docs/软件定义书.md), [ADR-017](../docs/软件定义书.md) and [ADR-059](../docs/软件定义书.md).
