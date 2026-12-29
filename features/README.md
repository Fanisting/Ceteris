# Ceteris features

One page per user-facing feature. Each page says what the feature does, where to find it, and which settings control it.

The Version column shows the first release that contains the feature. "Next" means it is merged but not yet released. Add a row here, and a page next to this file, in the same pull request as every new feature.

## Terminal

| Feature                                                               | Summary                                                                                                    | Version |
| --------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- | ------- |
| [The new Windows app](ceteris-next.md) | Native Rust app with a GPU terminal, smooth motion and a built-in PDF engine; Windows only | 0.5.0 |
| [Terminal tabs and windows](terminal-tabs-and-windows.md)             | Tabs grouped by folder, equal windows, terminals that outlive their windows                                | 0.1.0   |
| [Resize split panes](split-pane-resize.md)                            | Drag the line between split terminals; double-click resets it                                              | 0.4.5   |
| [Reopen tabs at launch](reopen-tabs-at-launch.md)                     | Tabs and agent conversations come back after a quit, update or crash                                       | 0.4.3   |
| [Tab shelf](tab-shelf.md)                                             | Idle tabs move to a shelf and come back with their conversation                                            | 0.4.3   |
| [Launch templates](launch-templates.md)                               | Start Shell or one of 22 agents (only installed ones show), or your own command                            | 0.1.0   |
| [Terminal search and paste guard](terminal-search-and-paste-guard.md) | Ctrl+F search, multi-line paste confirmation, folder drop                                                  | 0.1.0   |
| [Ghost tab quick launch](ghost-tab-quick-launch.md)                   | A dashed tab with one-click agent icons                                                                    | 0.4.1   |
| [One folder list with tags](folder-list-and-tags.md)                  | A single folder list with coloured tag filters                                                             | 0.3.0   |
| [Folder blocks](folder-blocks.md)                                     | Show sidebar folders as pebbles with status dots                                                           | 0.4.1   |
| [Status filters](status-filters.md)                                   | Running and Needs you filters across all folders                                                           | 0.4.1   |
| [Back to the last session](back-to-last-session.md)                   | A chip left of Running returns to the session you were just on                                             | 0.4.4   |
| [Settings export and import](settings-export-import.md)               | Move your settings between machines                                                                        | 0.1.0   |
| [Responsive terminals under heavy output](output-flow-control.md)     | Ctrl+C and typing stay quick while a program floods output, without slowing it; agent redraws arrive whole | 0.4.4   |

## Files

| Feature                                                           | Summary                                                                  | Version |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------ | ------- |
| [File viewer](file-viewer.md)                                     | PDFs, images and Markdown beside the terminal                            | 0.3.0   |
| [Live PDF preview](live-pdf-preview.md)                           | PDFs refresh when rebuilt, keeping page and zoom                         | 0.4.1   |
| [PDF slides view](pdf-slides-view.md)                             | One page at a time with a thumbnail strip, for Beamer and other decks    | 0.4.6   |
| [Text file editing](text-file-editing.md)                         | Edit txt, json, md and tex in place                                      | 0.3.0   |
| [Code and data files](code-files.md)                              | R, Python, Julia, Stata, SQL and more, highlighted, with lint after save | 0.4.3   |
| [Large text files](large-text-files.md)                           | Multi-gigabyte files open at once as read-only pages                     | 0.3.0   |
| [OnePage Markdown look](onepage-markdown.md)                      | A paper-like reading style for Markdown                                  | 0.4.1   |
| [New file in the file tree](file-tree-new-file.md)                | Create an empty file from the tree                                       | 0.4.1   |
| [Pinned folders in the file tree](file-tree-pins.md)              | Pin folders as small blocks atop the tree                                | 0.4.1   |
| [Open in File Explorer and delete](file-tree-open-in-explorer.md) | Open a local folder in File Explorer, or move an item to the Recycle Bin | 0.4.3   |
| [Formula images for Claude Code](formula-images-claude-code.md)   | Typeset formulas in Claude Code replies                                  | 0.4.1   |
| [Formula rendering for Codex](formula-rendering-codex.md)         | Typeset formulas in Codex output                                         | 0.4.1   |

## Remote

| Feature                                                  | Summary                                                          | Version |
| -------------------------------------------------------- | ---------------------------------------------------------------- | ------- |
| [SSH profiles and remote folders](ssh-remote-folders.md) | Saved servers and remote folders in the sidebar                  | 0.2.0   |
| [SSH with tmux](ssh-tmux.md)                             | Attach or create a tmux session on launch                        | 0.1.0   |
| [Remote file tree](remote-file-tree.md)                  | Browse server folders read-only over SFTP                        | 0.3.0   |
| [Open server files](open-server-files.md)                | Claude Code on a server shows its files in your Ceteris          | Next    |
| [SSH login prompts](ssh-login-prompts.md)                | Answer password, Duo and host key prompts in a dialog            | 0.4.1   |
| [Kerberos login for SSH](ssh-kerberos.md)                | Log in to hosts that need a Kerberos ticket and Duo (macOS)      | Next    |
| [Ceteris Link](ceteris-link.md)                          | Open the live terminal tabs of another computer                  | 0.3.0   |
| [Type ahead on remote agent tabs](remote-type-ahead.md)  | Type a prompt locally, Enter sends it to the host in one message | 0.4.4   |
| [Link connection test](link-connection-test.md)          | Test a host: path, speed, heavy tabs; Link traffic compressed    | 0.4.6   |

## Agents

| Feature                                                                   | Summary                                                                        | Version |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------ | ------- |
| [Agent state animations](agent-state-animations.md)                       | Tab waves that show what the agent is doing                                    | 0.4.1   |
| [Celebrations](celebrations.md)                                           | A small burst when an agent finishes, and an optional title bar pebble         | 0.4.1   |
| [Next prompt suggestions](next-prompt-suggestions.md)                     | A suggested next message that learns your habits                               | 0.3.0   |
| [Agent tab titles](agent-tab-titles.md)                                   | Short, readable titles, optionally written by a model                          | 0.4.1   |
| [Model and effort](agent-model-effort.md)                                 | Folder defaults and per tab switching for Claude Code and Codex                | 0.4.3   |
| [Skills panel](agent-skills-panel.md)                                     | See the skills of the agent in this tab, open a SKILL.md with one click        | 0.4.6   |
| [Choice notice](agent-choice-notice.md)                                   | A notice points to the tab waiting for your decision, and answers it           | 0.4.3   |
| [Done notifications](done-notifications.md)                               | A system notification when a belled agent tab finishes; click to go back       | 0.4.4   |
| [Cute notifications written by AI](cute-notifications.md)                 | Done notifications in one of five cute voices, with examples to pick from      | 0.4.8   |
| [Main agent](main-agent.md)                                               | Pick the agent you use most once; quick launch, guides and setup start from it | 0.4.4   |
| [Your name](user-name.md)                                                 | Asked once; notices end with your name and the new tab page greets you         | 0.4.5   |
| [name: commands](name-commands.md)                                        | Type compact: and get /compact in Claude Code or Codex                         | 0.4.3   |
| [Automatic compact](auto-compact.md) | Sends /compact when a tab passes the context size you set | Unreleased |
| [Coordinator, worker and fintuner roles](coordinator-and-worker-roles.md) | Give tabs a role and a row above the tab bar                                   | 0.4.1   |
| [Coordinator tour](coordinator-tour.md)                                   | An animated guide to roles and tab control                                     | 0.4.1   |
| [Tab control plugin](tab-control-plugin.md)                               | A Coordinator opens, reads and drives other tabs                               | 0.4.1   |
| [Open file tool](open-file-tool.md)                                       | Your agent shows you a file beside its tab; Codex since 0.4.3                  | 0.4.2   |
| [Auto open written files](auto-open-written-files.md)                     | Files Claude Code writes and PDFs it builds open beside its tab                | 0.4.8   |

## Appearance

| Feature                                           | Summary                                                                   | Version |
| ------------------------------------------------- | ------------------------------------------------------------------------- | ------- |
| [Built-in themes](built-in-themes.md)             | More than 90 themes, including pearl and Beamer                           | 0.4.1   |
| [Legado MD3 themes](legado-themes.md)             | Material 3 colour sets plus live seed and Windows accent themes           | 0.4.1   |
| [Pili themes](pili-themes.md)                     | 38 Material 3 themes from PiliPlus seed colours                           | 0.4.2   |
| [Custom themes](custom-themes.md)                 | A theme is one CSS file in the themes folder                              | 0.4.1   |
| [Material 3 sheets](material-3-sheets.md) | Round floating sheets, pill controls and the Material Light and Dark themes; Windows only | Next |
| [Material Design 3 look](material-design-look.md) | Material shapes and motion across the app                                 | 0.3.0   |
| [Shape loader](shape-loader.md)                   | A morphing Material shape shows while files, tabs and remote folders load | 0.4.6   |
| [Brick word](brick-word.md)                       | The dot of the "i" in "ceteris" is a firework on the new tab page         | Next    |

## Setup

| Feature                                              | Summary                                                                | Version |
| ---------------------------------------------------- | ---------------------------------------------------------------------- | ------- |
| [Windows, macOS and Linux](platforms.md)             | One app on three systems                                               | 0.1.0   |
| [Update checks](update-checks.md)                    | A dot and a download link when a new version exists                    | 0.4.1   |
| [Agent updates](agent-updates.md)                    | Notices and updates for the agents you use                             | 0.4.1   |
| [Extension setup card](extension-setup.md)           | One checklist on first start sets up the agent extensions              | 0.4.3   |
| [Full reload on agent update](agent-full-reload.md)  | Close an agent's tabs, update it, reopen them with their conversations | 0.4.2   |
| [Stable, beta and dev channels](release-channels.md) | Run several builds side by side                                        | 0.3.0   |
