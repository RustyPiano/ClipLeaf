<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="ClipLeaf" width="112" />

# ClipLeaf

**免费开源的剪贴板工具，支持 macOS、Windows 和 Linux**

电脑和手机互传 · 复制和搜索图中文字 · 纯文本粘贴 · 拼音搜索剪贴板历史

[![最新版本](https://img.shields.io/github/v/release/RustyPiano/ClipLeaf)](https://github.com/RustyPiano/ClipLeaf/releases/latest)
[![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue.svg)](LICENSE)

[中文官网](https://clipleaf.app/) · [最新版本下载](https://github.com/RustyPiano/ClipLeaf/releases/latest) · **[English](README.md)**

<br />

<a href="https://clipleaf.app/#demo"><img src="docs/images/quickbar-zh.png" alt="ClipLeaf QuickBar：搜索剪贴板历史并预览选中的内容" width="820" /></a>

[看演示视频](https://clipleaf.app/#demo)

</div>

## 核心体验

- **跨电脑粘贴，和手机互传** — 在一台电脑上复制，到另一台电脑上粘贴。历史记录和收藏可以分别开启同步。手机扫码打开网页，就能和电脑互传文字、照片和文件，无需安装应用。
- **图片里的字也能复制和搜索** — 在预览里拖选图中文字，或直接搜到那张图（macOS、Windows）。还能画箭头、写字、遮住隐私信息，压缩或拼接后再粘贴。
- **按需保留格式** — 可以保留原格式，只在用 QuickBar 粘贴时去掉格式，或在复制时就转成纯文本。临时切换一次，Mac 按 `⌥Enter`，Windows 和 Linux 按 `Alt+Enter`。从 PDF 或网页复制段落时，还可以合并多余的换行。
- **用拼音或多个关键词搜索** — 用空格隔开关键词，支持按日期、来源应用或网址搜索，也可以按文本、图片、文件或链接筛选。在 macOS 上用拼音输入法时，按回车确认选词，再按一次回车粘贴。
- **收藏模板，填空就能用** — 在收藏夹里保存常用提示词、命令和回复，写上「{{姓名}}」这样的空位，取用时填好再粘贴。也可以临时改字，选「粘贴一次」保留原文。
- **合并、拆分或连续粘贴** — 多选后可批量收藏、删除或合并粘贴。填写表单时选「连续粘贴」，在每个输入框按一次 `⌘V` 或 `Ctrl+V`。表格和多行文字可以拆开，按格或按行依次粘贴。
- **色值、图片、文件，预览即所得** — 复制色号自动识别并提供 `HEX` / `RGB` / `HSL` 一键复制；透明 PNG 棋盘格清晰预览；链接一键打开或显示成二维码，图片里的二维码直接识别成文字；本地文件直达访达/文件夹；macOS 和 Windows 上显示来源应用图标，点一下只看这个应用复制的内容。
- **三套冷暖主题与托盘速取** — 内置「素纸」「墨夜」「落樱」三套主题，支持跟随系统，可切换单栏紧凑和双栏预览。菜单栏或托盘菜单中可快速复制最近记录和收藏。Windows 默认左键打开 QuickBar，右键打开菜单。
- **免登录，历史存在自己的电脑上** — 只有设置了同步或连接手机时才会传输内容，传输全程加密。默认跳过标记为敏感的内容，自动过滤常见私钥和 API 令牌。复制照片时可以去掉位置信息，开启后复制的链接会自动去掉跟踪参数。更新和统计的说明见[隐私政策](https://clipleaf.app/privacy/)。

<details>
<summary>更多贴心细节（自动更新、备份管理、首次引导、多语言）</summary>

- 首次打开可复制示例文字。欢迎页默认勾选「开机自启动」，可在开始使用前取消勾选。macOS 用户可选择「仅使用复制」，以后再开启自动粘贴
- 每条操作提示最多出现三次。使用该功能或点「知道了」后停止提醒。升级后可在 QuickBar 查看 3.0 新功能，也可以随时在「关于」里打开「新功能」和「完整更新记录」
- 右键点击记录即可编辑标签和内容，也可以根据记录类型复制路径、显示二维码或清理链接
- 托盘可隐藏最近记录。开启「收藏只显示标签」后，未命名的收藏和图片缩略图都会隐藏
- 后台自动检查更新并显示下载进度，装完由你决定何时重启
- 单条删除后 8 秒内可撤销。全新安装默认保留 5000 条未收藏记录，升级保留已有上限。可设置在 24 小时、7 天、1 个月或 1 年后自动清理未收藏的记录。
- 自定义存储位置、查看占用空间、导出/导入收藏、清理旧备份
- 设置修改后即时自动保存。默认发送匿名使用和故障统计，可在「关于」里关闭
- 支持简体中文与英文界面，自动跟随系统语言
- 诊断日志不含剪贴板内容，反馈问题更安心

</details>

## 安装

> **从 2.x 升级到 3.0 前，请先退出 ClipLeaf，[备份整个数据文件夹](https://clipleaf.app/backup/)。** 2.x 无法打开升级后的数据库。

### macOS（Apple Silicon / Intel，macOS 13.3+）

推荐使用 Homebrew 安装：

```bash
brew install --cask rustypiano/tap/clipleaf
```

也可从[官网](https://clipleaf.app/#get)下载 DMG。[GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest) 提供稳定版 `ClipLeaf_2.10.5_aarch64.dmg`（Apple 芯片）和 `ClipLeaf_2.10.5_x64.dmg`（Intel）。

> **macOS 首次打开与自动粘贴权限说明**
> - **首次打开：** Mac 版使用自签名证书，尚未通过 Apple 公证。若系统拦截，请到「系统设置 → 隐私与安全性」点「仍要打开」。
> - **回车自动粘贴：** 打开「系统设置 → 隐私与安全性」。macOS 27.3 及以上版本在「系统与 App 保护覆盖」中添加 ClipLeaf，选择「覆盖系统保护」。macOS 27.0 至 27.2 在「设备控制和数据访问」中启用 ClipLeaf，较早版本则在「辅助功能」中启用。也可以选「仅使用复制」，从 QuickBar 复制后按 `⌘V` 粘贴。

### Windows（Windows 10 / 11，64 位）

- 从[官网](https://clipleaf.app/#get)下载 EXE 安装包。如需 MSI，请到 [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest) 下载稳定版 `ClipLeaf_2.10.5_x64_en-US.msi`。
- **WinGet：** [软件包正在审核中](https://github.com/microsoft/winget-pkgs/pull/495870)。

### Linux（x86_64，X11 / XWayland）

- 从[官网](https://clipleaf.app/#get)下载 AppImage，或从 [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases/latest) 下载稳定版 `ClipLeaf_2.10.5_amd64.AppImage`。

> *从旧版 ClipMan 升级？* ClipLeaf 会自动迁移你的历史记录、收藏和设置，中断后下次启动也会继续完成。

## 常用操作速查

| 操作 | 快捷键 / 方式 |
| :--- | :--- |
| 呼出 / 收起 QuickBar | `Cmd+Shift+V`（macOS）/ `Ctrl+Shift+V`（Windows & Linux） |
| 粘贴选中条目 | `Enter` 或鼠标点击（关闭自动粘贴时为仅复制） |
| 单次临时切换纯文本 / 原格式 | Mac 按 `⌥Enter`，Windows / Linux 按 `Alt+Enter` |
| 多选并合并粘贴 | `⇧↑/↓`、`⇧`+点击或 `⌘`/`Ctrl`+点击，按 `Enter` 一次合并粘贴 |
| 连续粘贴 | 多选后点击「连续粘贴」，按 `⌘V` 或 `Ctrl+V` 粘贴下一条。全部粘贴完或按 `Esc` 后恢复普通粘贴 |
| 打开记录菜单 | 右键点击记录，或在 QuickBar 内按 `Cmd+K`（Mac）或 `Ctrl+K`（Windows / Linux） |
| 用 `Win+V` 打开（Windows） | 在设置的「快捷键」页开启 |
| 粘贴上一条 | 在设置的「快捷键」页设定快捷键 |
| 暂停或恢复记录 | 在 QuickBar 内按 `Cmd+Shift+P`（Mac）或 `Ctrl+Shift+P`（Windows / Linux） |
| 显示或隐藏预览 | 在 QuickBar 内按 `Cmd+Shift+I`（Mac）或 `Ctrl+Shift+I`（Windows / Linux） |
| 托盘速取（始终仅复制） | 在菜单栏或系统托盘中选择一条记录 |

## 常见问题

**支持跨设备同步吗？**
支持。在两台电脑的「设置 → 同步电脑」中用配对码连接。首次配对只预选「共享剪贴板」，两边点「完成」后即可在线互传文字和图片。历史记录和收藏可以分别开启。macOS、Windows 和 Linux 之间都能同步，每台电脑都需要 3.0 或更高版本。内容端到端加密，优先在电脑之间直接传，连不上时由服务器转发，服务器不保存内容。

**从 2.x 升级要注意什么？**
首次打开 3.0 时，ClipLeaf 会自动备份并升级历史数据库。回到 2.x 需要恢复升级前的备份，升级后新增的记录不会出现在旧库里。请先阅读[备份与恢复指南](https://clipleaf.app/backup/)。

**安装包有多大？**
Mac 安装包约 13–14 MB，Windows EXE 约 7 MB，Linux AppImage 约 88 MB。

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

检查命令和开发约定见 [CONTRIBUTING.md](CONTRIBUTING.md)，设计决策见 [docs/adr/](docs/adr/)。

</details>

## 路线图

- [ ] 规则过滤
- [ ] 插件系统
- [ ] 命令行工具

## 反馈与开源协议

欢迎通过 [Issues](https://github.com/RustyPiano/ClipLeaf/issues) 反馈 Bug 或提建议，也欢迎提交 Pull Request。安全问题请按[安全说明](SECURITY.md)私下反馈。

桌面端和手机网页采用 [GNU 通用公共许可证第 3 版](LICENSE)（仅限此版本，`GPL-3.0-only`）。允许商用和收费分发。分发修改版时，须标明改动，并按相同许可证分发受其保护的作品。分发安装包时，须按第 6 条提供对应源码。

发布自己的衍生产品时，请使用独立的名称和图标。详见[品牌和图标使用规则](BRANDING.md)与[在线服务条款](SERVICES.md)。

感谢 [Tauri](https://tauri.app/)、[Svelte](https://svelte.dev/)、[rusqlite](https://github.com/rusqlite/rusqlite) 与 [arboard](https://github.com/1Password/arboard)。

<div align="center">

**如果 ClipLeaf 帮到了你，欢迎点个 Star 支持！**

Made by [RustyPiano](https://github.com/RustyPiano)

</div>
