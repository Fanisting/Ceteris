# The new Windows app (Ceteris Next)

From 0.5.0 on, Ceteris for Windows is a native app written in Rust and drawn on the GPU. It replaces the Electron app of 0.4.x. The window layout, folders, tags, themes and agent tools carry over.

It installs as **Ceteris Next**, beside an existing Ceteris 0.4.x, with its own data folder (`%APPDATA%\CeterisNext`). There is no macOS or Linux build yet; those systems stay on 0.4.8.

## What is new

- **Native terminal.** The terminal is drawn on the GPU instead of in a web page. It uses Maple Mono, which includes Chinese and icon glyphs, and tab titles use the same font.
- **Smooth motion.** The tab marker slides, lists fold, and highlights and menus fade in. Terminal text is never animated.
- **Built-in PDF engine.** PDFs open with MuPDF, as a scroll or as slides with thumbnails.
- **Effort line.** Pick the effort level of Claude Code on a line with stops. The model, effort and bell buttons sit in one row under the terminal.
- **Claude Code's input box stays at the bottom** of the pane.
- **Quick back list.** When you go back and forth between several tabs, they show up as quick buttons.
- **Drag a screenshot into the terminal** to paste its path.
- **Code block language.** Choose it from a searchable list.
- **Results in the margin.** The terminal marks how each command ended.

## Coming from 0.4.x

1. Install 0.5.0 and open **Ceteris Next**.
2. Open Settings and find **Import from Ceteris (Electron)**.
3. Pick your old data folder, `%APPDATA%\Ceteris`. Nothing is read until you do.

This copies folders and tags, templates, prompts, shelved and reopened tabs, and matching settings. SSH profiles, SSH passwords and the OpenRouter key are not copied; enter them again. You can uninstall Ceteris 0.4.x when you no longer need it.

## Different from 0.4.8

- Ceteris Link connects only to another Ceteris Next, not to 0.4.x.
- Agent hooks are off until you turn them on.
- The agent plugin is now `ceteris-next-tabs`; the 0.4.x plugin does not work with this app.
- Julia and Fortran files open without highlighting.

## Licence

The new app builds on [Pebrel](https://github.com/Kuddev/pebrel) and [MuPDF](https://mupdf.com) and is AGPL-3.0-or-later. See [NOTICE-CETERIS.md](../gpui/NOTICE-CETERIS.md).
