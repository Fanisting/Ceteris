# Open server files

Connect to an SSH server in Ceteris Next, and programs on that server can show you files in the viewer beside your tab. The file is copied to your computer over the connection you already have, and it is read-only.

There are three ways:

* **On its own.** When Claude Code on the server writes a Markdown or text file, or saves a PDF or a figure, the result opens. Source code and the agent's own notes do not. Nothing has to be installed.
* **By hand.** Type `ceteris-open report.pdf` in the server's shell. It takes up to 20 files.
* **By asking Claude Code.** Install the ceteris-remote plugin on the server, then ask "open the table in Ceteris":

  ```
  claude plugin marketplace add Fanisting/ceteris
  claude plugin install ceteris-remote@ceteris
  ```

The server needs Python 3.8 or later. Ceteris puts its small helper in `~/.local/share/pebrel/ai` on the server when you connect. Requests travel through the terminal itself, so no port is opened. A server can only ask to show a file; it never causes a login prompt.

Inside tmux, only Claude Code or Codex in the pane on screen can open files.

Related: [Remote file tree](remote-file-tree.md), [Open file tool](open-file-tool.md) and [Auto open written files](auto-open-written-files.md).
