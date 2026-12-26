<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/hero-dark.svg">
  <img src="docs/readme/hero-light.svg" alt="Ceteris" width="100%">
</picture>

<h3 align="center">给编码 agent 一个简单、优雅的家。</h3>

<p align="center">
  <a href="https://github.com/Fanisting/ceteris/releases/download/v0.5.0/Ceteris-v0.5.0-windows-x64-setup.exe"><img src="docs/readme/download.zh-CN.svg" height="48" alt="下载 Windows 版"></a>
</p>

<p align="center">
  <a href="features/README.md">功能</a> · <a href="CHANGELOG.md">更新日志</a> · <a href="README.md">English</a>
</p>

<img src="docs/readme/app.png" alt="Ceteris:左边三个文件夹,中间打开一篇 PDF 论文,右边是正在审阅它的 Claude Code" width="100%">

agent 工具越做越大:看板、浏览器、机器人,再加一个聊天窗口。Ceteris 反过来做。你看到的是文件夹、agent 和文件,别的很少。

<table>
<tr>
<td width="33%" valign="top">

<img src="docs/readme/folders.svg" width="56" alt="">

**你的文件夹**

每个文件夹点一下就到,标签跟着文件夹走。不用建项目,也不需要 git。

</td>
<td width="33%" valign="top">

<img src="docs/readme/agents.svg" width="56" alt="">

**你的 agent**

Claude Code、Codex 等在各自的终端界面里运行,原样不变。小圆点告诉你谁在忙、谁在等你。

</td>
<td width="33%" valign="top">

<img src="docs/readme/files.svg" width="56" alt="">

**你的文件**

PDF、笔记、代码和数据,就在写出它们的 agent 旁边打开。

</td>
</tr>
</table>

关掉窗口,agent 在托盘里继续跑。

## 设计

Ceteris 遵循 [Material 3](https://m3.material.io):柔和的色调、圆润的形状、平滑的动画。自带 81 套深浅主题。应用用 Rust 编写,由 GPU 绘制。

## 安装

| 系统 | 下载 |
|---|---|
| Windows 10 和 11 | [Ceteris 0.5.0](https://github.com/Fanisting/ceteris/releases/download/v0.5.0/Ceteris-v0.5.0-windows-x64-setup.exe) |
| macOS | 0.4.8:[Apple 芯片](https://github.com/Fanisting/ceteris/releases/download/v0.4.8/Ceteris-0.4.8-arm64.dmg)、[Intel](https://github.com/Fanisting/ceteris/releases/download/v0.4.8/Ceteris-0.4.8-x64.dmg) |
| Linux | 0.4.8:[AppImage](https://github.com/Fanisting/ceteris/releases/download/v0.4.8/Ceteris-0.4.8-x86_64.AppImage)、[deb](https://github.com/Fanisting/ceteris/releases/download/v0.4.8/Ceteris-0.4.8-amd64.deb) |

新版本只发布 Windows。安装程序还没有签名:SmartScreen 拦截时点**更多信息**,再点**仍要运行**。开始菜单里的名字是 **Ceteris Next**。

从 0.4.x 过来?[把文件夹和设置一起带走](features/ceteris-next.md#coming-from-04x)。

## Ceteris、Orca 还是 T3 Code?

[Orca](https://github.com/stablyai/orca) 和 [T3 Code](https://github.com/pingdotgg/t3code) 功能更多。Ceteris 有意做得更少。

| | Orca | T3 Code | **Ceteris** |
|---|---|---|---|
| 从哪里出发 | git worktree | 聊天对话 | **你的文件夹** |
| agent 运行在 | 聊天界面或终端 | 聊天界面 | **它自己的终端** |
| Pull request | ✅ | ✅ | 不做 |
| 手机应用 | ✅ | ✅ | 不做 |
| 技术 | Electron | Electron | **Rust 和 GPU** |
| 系统 | Windows、macOS、Linux | Windows、macOS、Linux | **Windows** |

要从很多 worktree 提交 pull request,选 Orca。想用聊天或手机指挥 agent,选 T3 Code。只想给常用的终端 agent 一个安静的窗口,选 Ceteris。

<sub>2026-12-26 对照 Orca 1.4.323 和 T3 Code 0.1.18 核对。</sub>

## 编译

需要 Windows、Rust 和 Visual Studio C++ 工具。详见 [gpui/INSTALL.md](gpui/INSTALL.md)。

```powershell
git clone --recurse-submodules https://github.com/Fanisting/Ceteris.git
cd Ceteris/gpui
cargo build --release -p pebrel --bin ceteris
```

## 许可和致谢

Windows 版使用 [AGPL-3.0-or-later](gpui/NOTICE-CETERIS.md)。0.4.8 及以前的 Electron 版使用 MIT。

Ceteris 建立在 [Pebrel](https://github.com/Kuddev/pebrel)、[GPUI](https://github.com/zed-industries/zed)、[MuPDF](https://mupdf.com) 和 [Marina](https://github.com/Liyue-Cheng/marina) 之上。配色借鉴了 [legado-with-MD3](https://github.com/HapeLee/legado-with-MD3)、[PiliPlus](https://github.com/bggRGjQaUbCoE/PiliPlus) 和 [Rose Pine](https://rosepinetheme.com),Markdown 外观来自 [OnePage](https://github.com/ivaneye/OnePage) 和 [Cupertino](https://github.com/aaaaalexis/Obsidian-Cupertino)。
