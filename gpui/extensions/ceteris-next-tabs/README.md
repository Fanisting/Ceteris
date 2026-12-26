# ceteris-next-tabs 0.5

The Claude Code plugin that ships with Ceteris Next, the GPUI build of Ceteris. It lets Claude Code in any Ceteris tab show the files it writes and the PDFs it builds, save prompts into the prompts card, and lets Claude Code in a coordinator tab manage the other tabs of the same folder.

It has the same tools, parameters and answers as `ceteris-tabs` 0.4.1, the plugin of the Electron build. Two things differ:

1. The runtime. The GPUI build has no Node.js, so the server and the hook are one native program, `ceteris-mcp.exe`, installed next to `ceteris.exe`. Ceteris puts that folder on the `PATH` of every tab, so the plugin calls it by name.
2. The names. The plugin is `ceteris-next-tabs` in the marketplace `ceteris-next`, so it installs beside `ceteris-tabs@ceteris` of the Electron build on the same machine. In an Electron tab the Electron plugin answers; in a Ceteris Next tab this one does. The other plugin offers no tools there.

## Tools

| Tool | Does |
| --- | --- |
| `list_tabs` | Lists the folder's tabs with state and agent phase (working, blocked, done) |
| `list_templates` | Lists the launch templates, for example `shell`, `claude-code`, `codex` |
| `open_tab` | Opens a tab in the background; with `prompt`, waits until the agent is ready and sends it |
| `send_input` | Types text, presses named keys (`escape`, `down`, `enter`, `ctrl-c`, ...), then Enter |
| `read_tab` | Returns the last lines of a tab's screen |
| `wait_for_tab` | Waits until an agent is done or blocked, a shell goes quiet, or the tab exits |
| `rename_tab` | Renames a tab |
| `close_tab` | Closes a tab and ends its process |
| `open_file` | Shows one file (`path`) or up to 20 (`paths`) in Ceteris beside a tab. Works from any tab |
| `add_prompt` | Saves a prompt into your preset prompts. Only adds. Works from any tab |

The hook runs after every Write, Edit or MultiEdit, and after a Bash command that builds a document (latexmk, pdflatex, typst, pandoc, quarto and a few more). It shows the file or the finished PDF beside the tab. It skips the agents' own config folders, the temp folder, `.git` and `.omc`. It runs in the background and never slows Claude Code down.

Agent state (working, waiting for you, done) and the session id for the shelf do not need this plugin: Ceteris Next installs its own hooks for them.

## Who may use it

`open_file` and `add_prompt` work from every Ceteris tab. The tab tools work only from a tab marked Coordinator (right-click the tab, Coordinator). Ceteris checks the role on every call, so unmarking the tab cuts it off at once. A coordinator sees only the tabs of its own folder and cannot close or type into itself.

## Install

```
claude plugin marketplace add "<Ceteris install folder>\extensions"
claude plugin install ceteris-next-tabs@ceteris-next
```

## Codex

`codex-config.toml` in this folder is the block for `~/.codex/config.toml`. Ceteris writes it with the real path of `ceteris-mcp.exe`. Its table is `[mcp_servers.ceteris-next-tabs]`, so it sits beside the Electron build's `[mcp_servers.ceteris-tabs]`. Its `env_vars` line matters, because Codex hands an MCP server only the variables named there.

## How it works

Every tab gets three variables: `CETERIS_PANE_ID` (which tab this is), `CETERIS_RUNTIME_ENDPOINT` and `CETERIS_RUNTIME_PORT_FILE` (where the app listens). `ceteris-mcp` sends each tool call to the app's Runtime Control API as a `tabctl.*` request on loopback TCP, with the bearer token from the port file and the calling pane id. The app checks the role and the folder on every request. Outside Ceteris Next the server offers no tools and the hook exits at once.

The methods are described in `docs/runtime-control-api.md`, section "Ceteris tab control".
