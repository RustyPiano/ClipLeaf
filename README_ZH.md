<div align="center">

<img src="website/public/icon.png" alt="ClipLeaf" width="112" />

# ClipLeaf

**离线、轻量的跨平台本地剪贴板（macOS / Windows / Linux）**

一键纯文本粘贴，告别 Word / PPT 乱格式 · 万条历史秒搜 · 中文输入法不误触 · 免费开源

[![最新版本](https://img.shields.io/github/v/release/RustyPiano/ClipLeaf)](https://github.com/RustyPiano/ClipLeaf/releases/latest)
[![MIT 许可证](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[中文官网](https://clipleaf.app/) · [最新版本下载](https://github.com/RustyPiano/ClipLeaf/releases/latest) · **[English](README.md)**

<br />

<a href="https://clipleaf.app/#demo"><img src="docs/images/clipleaf-zh-plain-paste.gif" alt="ClipLeaf 纯文本粘贴演示：把网页文字贴进文档，去掉原来的字体和底色" width="820" /></a>

[看完整演示](https://clipleaf.app/#demo) · [查看 QuickBar 截图](docs/images/quickbar-zh.png)

</div>

## 核心体验

- **粘进 Word / PPT，不再带一堆乱格式** — 三种粘贴格式随你选：保留原格式、从悬浮窗取用时自动去格式、或复制富文本时全局直接转为纯文本；平时保留格式时，按 `⌥Enter` 即可临时去格式粘贴一次；PDF、网页里被折断的段落可以合并换行后再复制。
- **万条历史秒搜，中文输入法不误触** — 输入关键词即时高亮匹配，支持按文本、图片、文件、链接分类筛选。在 macOS 上用拼音输入法按回车选词，绝不会误触发粘贴。
- **收藏模板，临时改字** — 在收藏夹里保存常用提示词、命令和回复。在预览栏改好文字后，选「粘贴一次」即可保留模板原文。
- **合并或连续粘贴** — 多选后可批量收藏、删除或合并粘贴。填写表单时选「连续粘贴」，在每个输入框按一次 `⌘V` 或 `Ctrl+V`。浮窗会显示下一条和进度。
- **色值、图片、文件，预览即所得** — 复制色号自动识别并提供 `HEX` / `RGB` / `HSL` 一键复制；透明 PNG 棋盘格清晰预览；链接一键打开或显示成二维码，图片里的二维码直接识别成文字；本地文件直达访达/文件夹；macOS 上自动显示来源应用图标，点一下只看这个应用复制的内容。
- **三套冷暖主题与托盘速取** — 内置「素纸」「墨夜」「落樱」三套主题，支持跟随系统，单栏紧凑与双栏预览随时切换；菜单栏/系统托盘点开即可快速复制最近记录与常用收藏，也可以设置成点击图标直接打开 QuickBar。
- **离线使用，历史只留本机** — 免登录、无统计，复制、搜索和粘贴都在本机完成。默认跳过标记为敏感的内容，自动过滤常见私钥和 API 令牌。复制照片时可以去掉位置信息，开启后复制的链接会自动去掉跟踪参数。

<details>
<summary>更多贴心细节（自动更新、备份管理、首次引导、多语言）</summary>

- 第一次使用时可复制示例文字。macOS 用户可选择「仅使用复制」，以后再开启自动粘贴
- 操作提示最多出现三次，使用该功能或点「知道了」后停止提醒。升级后可在 QuickBar 或「关于」中查看自上次使用的版本以来新增的功能
- 右键点击记录即可编辑标签和内容，也可以根据记录类型复制路径、显示二维码或清理链接
- 托盘可隐藏最近记录。开启「收藏只显示标签」后，未命名的收藏和图片缩略图都会隐藏
- 后台自动检查更新并显示下载进度，装完由你决定何时重启
- 单条删除后 5 秒内可撤销。全新安装默认保留 500 条未收藏记录，升级保留已有上限。可另设 24 小时、7 天或 30 天后自动清理。
- 自定义存储位置、查看占用空间、导出/导入收藏、清理旧备份
- 开机自启动，设置修改后即时自动保存
- 支持简体中文与英文界面，自动跟随系统语言
- 诊断日志不含剪贴板内容，反馈问题更安心

</details>

## 安装

### macOS（Apple Silicon / Intel，macOS 13.3+）

推荐使用 Homebrew 安装：

```bash
brew install --cask rustypiano/tap/clipleaf
```

也可从 [中文官网](https://clipleaf.app/) 或 [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest) 直接下载 `ClipLeaf_2.10.1_aarch64.dmg`（Apple 芯片）或 `ClipLeaf_2.10.1_x64.dmg`（Intel）。

> **macOS 首次打开与自动粘贴权限说明**
> - **首次打开：** Mac 版使用自签名证书，尚未通过 Apple 公证。若系统拦截，请到「系统设置 → 隐私与安全性」点「仍要打开」。
> - **回车自动粘贴：** 在「系统设置 → 隐私与安全性 → 辅助功能」中启用 ClipLeaf，也可以在首次启动时选「仅使用复制」，从 QuickBar 复制后手动按 `⌘V` 粘贴。

### Windows（Windows 10 / 11，64 位）

- 从 [中文官网](https://clipleaf.app/) 或 [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest) 下载 `ClipLeaf_2.10.1_x64_en-US.msi`。
- **WinGet：** [软件包正在审核中](https://github.com/microsoft/winget-pkgs/pull/495870)。

### Linux（x86_64，X11 / XWayland）

- 从 [中文官网](https://clipleaf.app/) 或 [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest) 下载 `ClipLeaf_2.10.1_amd64.AppImage` 运行。

> *从旧版 ClipMan 升级？* ClipLeaf 会自动迁移你的历史记录、收藏和设置，中断后下次启动也会继续完成。

## 常用操作速查

| 操作 | 快捷键 / 方式 |
| :--- | :--- |
| 呼出 / 收起 QuickBar | `Cmd+Shift+V`（macOS）/ `Ctrl+Shift+V`（Windows & Linux） |
| 粘贴选中条目 | `Enter` 或鼠标点击（关闭自动粘贴时为仅复制） |
| 单次临时切换纯文本 / 原格式 | Mac 按 `⌥Enter`，Windows / Linux 按 `Alt+Enter` |
| 多选并合并粘贴 | `⇧↑/↓`、`⇧`+点击或 `⌘`/`Ctrl`+点击，按 `Enter` 一次合并粘贴 |
| 连续粘贴 | 多选后点击「连续粘贴」，按 `⌘V` 或 `Ctrl+V` 粘贴下一条。全部粘贴完或按 `Esc` 后恢复普通粘贴 |
| 打开记录菜单 | 右键点击记录或在 QuickBar 内按 `Shift+F10` |
| 暂停或恢复记录 | 在 QuickBar 内按 `Cmd+Shift+P`（Mac）或 `Ctrl+Shift+P`（Windows / Linux） |
| 显示或隐藏预览 | 在 QuickBar 内按 `Cmd+Shift+I`（Mac）或 `Ctrl+Shift+I`（Windows / Linux） |
| 托盘速取（始终仅复制） | 在菜单栏或系统托盘中选择一条记录 |

## 常见问题

**支持跨设备同步吗？**
历史保存在各自的电脑上。想把常用片段带到另一台电脑，可以导出收藏，再在新电脑上导入。

**安装包有多大？**
Mac 安装包约 6 MB，Windows MSI 约 4 MB，Linux AppImage 约 83 MB。

## 本地开发与构建

<details>
<summary>查看技术栈与源码编译步骤</summary>

- **技术栈：** Rust、Tauri 2.13、SQLite（FTS5）、Svelte 5、Tailwind CSS 4、Vite 8
- **环境要求：** Bun 1.3+、Rust 1.96.0（由 `rust-toolchain.toml` 固定）、Windows 10+（WebView2 111+）/ macOS 13.3+ / Linux（WebKitGTK 4.1）

```bash
git clone --branch 3.0 https://github.com/RustyPiano/ClipLeaf.git
cd ClipLeaf
bun install
bun tauri dev --config src-tauri/tauri.preview.conf.json
bun tauri build --config src-tauri/tauri.preview.conf.json
```

`3.0` 分支使用预览配置，开发版与正式版分开保存数据。用 3.0 打开 2.x 数据库会自动升级，升级后无法用 2.x 打开。

开发规范与设计决策详见 [AGENTS.md](AGENTS.md) 与 [docs/adr/](docs/adr/)。

</details>

## 路线图

- [ ] 智能图片压缩（AVIF / WebP / MozJPEG，可配置）
- [ ] 规则过滤
- [ ] 插件系统
- [ ] 命令行工具

## 反馈与开源协议

欢迎通过 [Issues](https://github.com/RustyPiano/ClipLeaf/issues) 反馈 Bug 或提建议，也欢迎提交 Pull Request。

本项目基于 [MIT License](LICENSE) 开源，感谢 [Tauri](https://tauri.app/)、[Svelte](https://svelte.dev/)、[rusqlite](https://github.com/rusqlite/rusqlite) 与 [arboard](https://github.com/1Password/arboard)。

<div align="center">

**如果 ClipLeaf 帮到了你，欢迎点个 Star 支持！**

Made by [RustyPiano](https://github.com/RustyPiano)

</div>
