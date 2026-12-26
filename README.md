<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/hero-dark.svg">
  <img src="docs/readme/hero-light.svg" alt="Ceteris" width="100%">
</picture>

<h3 align="center">A simple, elegant home for your coding agents.</h3>

<p align="center">
  <a href="https://github.com/Fanisting/ceteris/releases/download/v0.5.0/Ceteris-v0.5.0-windows-x64-setup.exe"><img src="docs/readme/download.svg" height="48" alt="Download for Windows"></a>
</p>

<p align="center">
  <a href="features/README.md">Features</a> · <a href="CHANGELOG.md">Changelog</a> · <a href="README.zh-CN.md">中文</a>
</p>

<img src="docs/readme/app.png" alt="Ceteris with three folders on the left, a paper open as a PDF in the middle, and Claude Code reviewing it on the right" width="100%">

Agent tools keep growing: boards, browsers, bots, one more chat window. Ceteris goes the other way. You see your folders, your agents and your files, and little else.

<table>
<tr>
<td width="33%" valign="top">

<img src="docs/readme/folders.svg" width="56" alt="">

**Your folders**

Every folder is one click away, and its tabs stay with it. No projects to set up, no git needed.

</td>
<td width="33%" valign="top">

<img src="docs/readme/agents.svg" width="56" alt="">

**Your agents**

Claude Code, Codex and others run in their own terminal, unchanged. A dot shows who is working and who needs you.

</td>
<td width="33%" valign="top">

<img src="docs/readme/files.svg" width="56" alt="">

**Your files**

PDFs, notes, code and data open beside the agent that made them.

</td>
</tr>
</table>

Close the window and your agents keep running in the tray.

## Design

Ceteris follows [Material 3](https://m3.material.io): tonal colour, round shapes and soft motion. It comes with 81 themes, light and dark. The app is written in Rust and drawn on the GPU.

## Install

| System | Download |
|---|---|
| Windows 10 and 11 | [Ceteris 0.5.0](https://github.com/Fanisting/ceteris/releases/download/v0.5.0/Ceteris-v0.5.0-windows-x64-setup.exe) |
| macOS | 0.4.8 for [Apple silicon](https://github.com/Fanisting/ceteris/releases/download/v0.4.8/Ceteris-0.4.8-arm64.dmg) or [Intel](https://github.com/Fanisting/ceteris/releases/download/v0.4.8/Ceteris-0.4.8-x64.dmg) |
| Linux | 0.4.8 as [AppImage](https://github.com/Fanisting/ceteris/releases/download/v0.4.8/Ceteris-0.4.8-x86_64.AppImage) or [deb](https://github.com/Fanisting/ceteris/releases/download/v0.4.8/Ceteris-0.4.8-amd64.deb) |

New versions are for Windows only. The installer is not signed yet: if SmartScreen warns you, choose **More info**, then **Run anyway**. The app appears in the Start menu as **Ceteris Next**.

Coming from 0.4.x? [Bring your folders and settings along](features/ceteris-next.md#coming-from-04x).

## Ceteris, Orca or T3 Code?

[Orca](https://github.com/stablyai/orca) and [T3 Code](https://github.com/pingdotgg/t3code) do more. Ceteris does less, on purpose.

| | Orca | T3 Code | **Ceteris** |
|---|---|---|---|
| Starts from | Git worktrees | Chat threads | **Your folders** |
| Agents run in | Chat or terminal | Chat | **Their own terminal** |
| Pull requests | ✅ | ✅ | Left out |
| Phone app | ✅ | ✅ | Left out |
| Built with | Electron | Electron | **Rust and GPU** |
| Systems | Windows, macOS, Linux | Windows, macOS, Linux | **Windows** |

Choose Orca to ship pull requests from many worktrees. Choose T3 Code to steer agents by chat or from your phone. Choose Ceteris for a quiet window around the terminal agents you already use.

<sub>Checked on 2026-12-26 with Orca 1.4.323 and T3 Code 0.1.18.</sub>

## Build

You need Windows, Rust, and the Visual Studio C++ tools. See [gpui/INSTALL.md](gpui/INSTALL.md) for details.

```powershell
git clone --recurse-submodules https://github.com/Fanisting/Ceteris.git
cd Ceteris/gpui
cargo build --release -p pebrel --bin ceteris
```

## Licence and thanks

The Windows app is [AGPL-3.0-or-later](gpui/NOTICE-CETERIS.md). The Electron app, up to 0.4.8, is MIT.

Ceteris stands on [Pebrel](https://github.com/Kuddev/pebrel), [GPUI](https://github.com/zed-industries/zed), [MuPDF](https://mupdf.com) and [Marina](https://github.com/Liyue-Cheng/marina). Its colours borrow from [legado-with-MD3](https://github.com/HapeLee/legado-with-MD3), [PiliPlus](https://github.com/bggRGjQaUbCoE/PiliPlus) and [Rose Pine](https://rosepinetheme.com), its Markdown look from [OnePage](https://github.com/ivaneye/OnePage) and [Cupertino](https://github.com/aaaaalexis/Obsidian-Cupertino).
