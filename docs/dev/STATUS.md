# 项目状态（活文档）

> 记录当前状态、待办和已知问题，保持全文 ≤ 100 行。代码或发布状态变化时更新，过时条目直接删除。

**最后更新：2026-12-18**

## 当前状态

- 2026-12-18 打磨界面细节。标注箭头改为尾细头粗的实心箭头，线条加粗一档，文字带对比色描边；工具图标统一为 18px，画笔换成铅笔，箭头和遮盖用自绘图标；悬停在形状上显示移动光标，有未保存修改时取消或 Esc 先确认。编辑器和结果页有进出动画，菜单关闭时淡出，分类标签和分段按钮的选中块滑动。图片预览只在图片下面显示棋盘格并淡入，提示条移到列表列底部，多选栏和结果页选项统一样式，预览底栏常用操作用短名称。设置侧栏去掉“更改会自动保存”，快捷键改为单行录制框，与 QuickBar 快捷键相同时拒绝（QuickBar 快捷键集中在 `src/lib/utils/quickbar-shortcuts.ts`）；关于页把检查更新放进版本卡片，存储占用条按主题配色，设备页开关改为“共享剪贴板”。实机需核对编辑器和菜单动画在 WKWebView 与 WebView2 上是否流畅。

- 2026-12-18 按外部审核和试用反馈修改。标注编辑器新增保存（⌘S），取消和 Esc 放弃改动，从图外起拖贴住图片边界，开着同步时选遮盖会提示其他电脑仍是原图。压缩图片三档并排、显示前后大小，小于 200 KB 不提供。拆分编辑器可用方向键和空格跳过格子。二维码识别结果存入 `image_qr` 表随详情返回，预览不再跳动。设置里切换主题从点击处圆形扩散（View Transitions，不支持时直接切换）。收藏次序以后端为准，历史窗口按复制时间插入，预览区用后端命中区间高亮，引号内不匹配拼音。收藏备份记录“仅本机”，不导出从其他电脑收到的文件。迁移失败会清理目标目录，删除原位置时一并删除旧备份。标注变化后刷新托盘图标，同步写剪贴板用原图，“粘贴上一条”在锁外检查文件。存储页分为图片、接收文件、导出缓存和其他。实机需核对主题动画在 WKWebView 和 WebView2 上的效果、网络盘无响应时的“粘贴上一条”、托盘遮盖后的刷新。

- 3.0 第 5 步已接入拆分粘贴和粘贴为一行、一列（[ADR 0034](../adr/0034-split-paste.md)）、收藏模板和“粘贴上一条”快捷键（[ADR 0035](../adr/0035-templates-and-previous.md)），以及钉住窗口（[ADR 0036](../adr/0036-keep-open.md)，Linux 不提供）。拆分表格改为固定行高、只渲染可见行。QuickBar 每条记录的全部操作在同一份菜单里（右键、⌘K 和“…”），按取用、内容、另存、整理、删除分组，转换结果先在预览区显示再复制或粘贴。每种内容最多两个常用操作直接显示：预览区显示时在预览区底部，隐藏时和复制、收藏、删除一起在选中行上，同一按钮只出现一处。跟踪参数的取用原文、反馈和清理在预览元信息里。收藏夹上下拖动排序，拖出窗口是文件（新增 `move_pinned` 命令）。多个文件的“在访达中显示”一次选中全部文件。窗口级操作在底栏齿轮。设置窗口统一了控件，存储页可以按最近使用时间清理本机未收藏的图片。表格测试用例按各应用的剪贴板格式构造，实机需核对 Excel、WPS 和 Google 表格的拆分与粘贴、前导零和长数字、中文输入法填写模板、两个系统上的粘贴上一条，钉住后跨应用连续取用、首次点击、拖动窗口和目标名称，以及收藏排序时拖出窗口能否在三个系统上接着拖出文件。

- 3.0 第 4 步已接入本机图片文字识别、图片文字搜索和预览选字（[ADR 0031](../adr/0031-image-text.md)），粘贴文件路径、复制和存储为文件、压缩、拼接和从列表拖出（[ADR 0032](../adr/0032-image-output.md)），以及图片标注（[ADR 0033](../adr/0033-image-annotation.md)）。有标注的图片，除电脑同步外的所有输出都用合成图。实机需核对识别首次加载、同步来图和大图坐标、4K 图片保存标注的耗时、中文输入法在标注里打字、拖到 Finder、资源管理器、微信和浏览器、保存对话框的焦点恢复，以及终端和聊天应用里的文件粘贴。

- 3.0 第 3 步已接入电脑配对、名单、历史与收藏同步、剪贴板写入和设备页事件，见 [ADR 0030](../adr/0030-device-sync.md)。控制消息和历史分开传输，复制时间按轮询区间判断。实机需核对跨平台配对、睡眠与锁屏、macOS 排除应用与通用剪贴板、慢速中转补齐时的新复制延迟，以及解码大图时取用 QuickBar。文件和文件夹按需接收，支持暂停、断线续传、托盘取用和数据目录迁移。实机需核对跨系统文件名、符号链接、磁盘写满及粘贴。首轮区间只能跳过对方已知的旧历史。

- 3.0 的范围和交互已确定，见[设计定稿](3.0/design.md)。第 1 步的高风险能力验证已得出结论：电脑互传、Windows 文字识别、不抢焦点与中文输入法、Win+V 和拖出在实机上可行，iPhone 网页在同一网络下直连、跨网络走中转均可行，Android 待测。正式功能在 `3.0` 分支开发，推送后由 CI 编译和测试。

- 3.0 第 2 步已实现数据库 v4（复制时间、来源网页、仅本机标记，规则见 [ADR 0002](../adr/0002-clipboard-capture.md) 和 [ADR 0008](../adr/0008-database-upgrade.md)）、⌘K / Ctrl+K 操作列表、精简右键菜单和文本转换（操作登记在 `src/lib/actions/`）、多词与拼音搜索（规则见 [ADR 0029](../adr/0029-search.md)）和「在历史中查看」（[ADR 0006](../adr/0006-history-ordering-and-pagination.md)）。复制时间列表支持双向翻页和 Esc 返回。来源网页的读取、原生输入法、粘贴焦点和 2.x 历史升级待实机验证。

- 搜索摘录按需映射全角标点和中英文混排文本，规则见 [ADR 0029](../adr/0029-search.md)。[CI 基准](https://github.com/RustyPiano/ClipLeaf/actions/runs/50025517159)中，5000 条的 p50 多为 10–70 ms，命中超过 1000 条且位于长文末尾时为 114 ms。CI 机器的耗时波动可达两倍，实机延迟和打开速度待核对。

- 推送到 `3.0` 时，`preview-package.yml` 构建 macOS 和 Windows 的 ClipLeaf Preview 安装包。测试包使用独立的 `app.clipleaf.preview` 标识，数据与正式版分开。上传前先在构建机上启动一次，确认进程存活并已开始监听剪贴板。

- QuickBar 的列表、筛选与多选工具栏、底栏提示和菜单位于 `src/lib/components/quickbar/`。各类预览和文本编辑器位于 `src/lib/components/preview/`。历史、选择、取用与详情的状态分工见 [ADR 0020](../adr/0020-frontend-history-refresh.md)。

- 未发布。QuickBar 重新打开正文草稿时会滚到正在编辑的记录。窗口快捷键和多选计数由 QuickBar 统一管理。搜索中切换筛选后，清空搜索再按回车会等待当前列表。收藏仅在未搜索、未筛选且未多选时允许排序。历史淘汰按数据库返回的 ID 更新。列表和浮窗沿用完整内容的链接判断，预览和操作列表共用详情请求。连续粘贴结束时统一刷新 QuickBar 历史。

- v2.10.1 连续粘贴临时使用 ⌘V 或 Ctrl+V，Esc 结束。浮窗与 QuickBar 共用主题和类型图标，显示下一条摘要和已粘贴数量，鼠标移入时变淡，完成时收成提示条。升级介绍按上次运行版本筛选，操作提示最多展示三次，实际使用或确认后停止。原生按键、跨屏浮窗和焦点恢复待实机验证。

- v2.10.0 支持鼠标斜移到预览区时保留选中项。QuickBar 新增右键菜单和窄屏详情，滚动时保留标签草稿，多选按选择顺序编号。搜索期间禁用旧记录操作，清空搜索会取消多选，鼠标静止时保持选中首条。QuickBar 内用 Cmd/Ctrl+Shift+P 暂停或恢复记录，Cmd/Ctrl+Shift+I 切换预览，Cmd/Ctrl+, 打开设置。
- 删除返回时保留新搜索与筛选结果。关闭 QuickBar 或执行其他复制会取消等待中的二维码复制。菜单和预览共用文件状态，常见网络挂载不在预览时检查。托盘刷新串行执行，收紧隐私后若重建失败，改用不含剪贴板内容的菜单并报错。
- 首次使用可复制示例，macOS 可选仅复制。全新安装默认保留 500 条未收藏记录，升级和重置保留原上限。设置新增数量预设、macOS 应用选择、托盘隐私和反馈入口。更新下载进度由后端保存，升级亮点可从「关于」重看。连续粘贴进度显示在菜单栏或托盘。

- v2.9.0 支持单条删除后撤销、取消收藏回到历史顶部、编辑后仅粘贴一次、F8 连续粘贴、按时间清理未收藏记录。恢复默认设置保留历史上限。搜索、导入收藏、链接清理、HTML 密钥过滤和全文索引删除已补充回归检查。
- 发布草稿由单个作业生成并校验公开直链清单。正式发布后检查公开链接和签名，再更新 Homebrew。仓库尚未配置 `VERCEL_DEPLOY_HOOK`，需在正式版公开后通过 `main` 推送或手动重建官网刷新下载链接，详见[发布指南](../../.github/RELEASE_GUIDE.md)。

- v2.8.0：托盘清除未收藏记录会打开确认框，删除操作默认选中取消。QuickBar 会按自动粘贴设置显示复制或粘贴，全选图片时禁用合并。两个全局快捷键均可直接录入，应用排除仅在 macOS 显示。操作错误提供中英文提示，日志只记错误类别。快捷键录入拒绝未加修饰键的普通按键。富文本预览可临时切换复制或粘贴格式。图片尺寸上限接受 0 或 512～16384 的整数，数值错误提示跟随应用语言。

- v2.8.0 调整了 macOS 文件粘贴的写入方式，见 [ADR 0013](../adr/0013-macos-file-write-nspasteboard.md)。2.7.2 曾在文件粘贴后清理后台线程时崩溃，具体出错对象尚未确定，需观察新版是否仍有崩溃报告。
- Windows 正式构建会裁剪静态权限清单之外的插件命令，使用 16 个代码生成单元。冷编译耗时和 MSI、NSIS 大小见[同机对照](https://github.com/RustyPiano/ClipLeaf/actions/runs/47469815096)。开发测试包可用 `python3 -B scripts/windows-package.py <远端分支或标签>` 获取。
- 仓库首页为英文，中文入口为 [`README_ZH.md`](../../README_ZH.md)。官网下载区提供 Homebrew 安装命令和 WinGet 审核链接。
- QuickBar 支持搜索命中定位、单个文件路径复制、多选顺序编号和按来源应用筛选。文本预览可合并段内换行并复制，保留空行、列表和历史原文。macOS 菜单栏图标已换成叶子造型，源文件为 `src-tauri/icons/tray-icon.svg`，叶子约占 18pt 中的 12.5pt。macOS 26 起应用图标由 `src-tauri/icons/AppIcon.icon` 编译，旧系统沿用 icns（ADR 0023）。设置里新增“点击图标打开 QuickBar”（默认关闭，Linux 不显示，ADR 0026），回应 #12；macOS 上需要 Tauri 2.13.0（tray-icon 0.27.0）才能让左键打开 QuickBar，v2.7.1 起生效。
- v2.8.0 新增：清理链接跟踪参数（设置项默认关闭，规则库每天随更新检查刷新，ADR 0027）、链接转二维码、识别图片里的二维码、仅含支持格式的照片时可去掉位置信息后复制（ADR 0028）。规则库 v2 保留 YouTube 评论与时间参数，分享文案保留正文排版。规则文件随官网部署远程更新。
- 最新正式版为 [v2.10.1](https://github.com/RustyPiano/ClipLeaf/releases/tag/v2.10.1)。历版更新说明见 [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases)。
- macOS 可用 `brew install --cask rustypiano/tap/clipleaf` 安装。v2.10.1 的 Homebrew [自动推送再次返回 403](https://github.com/RustyPiano/ClipLeaf/actions/runs/49058684016/job/150905099759)，已[手动同步版本和两份 DMG 的 SHA-256](https://github.com/RustyPiano/homebrew-tap/commit/1f4f8349dab71707b679794ca4444eb6e620087a)。下次发布前仍需核查 `HOMEBREW_TAP_TOKEN` 的写权限。[WinGet 首次提交](https://github.com/microsoft/winget-pkgs/pull/495870) 使用 Windows x64 MSI，等待审核。
- [v2.10.1 发布构建](https://github.com/RustyPiano/ClipLeaf/actions/runs/49058064331)及[公开下载验证](https://github.com/RustyPiano/ClipLeaf/actions/runs/49058684016/job/150904859151)已通过。已核对 17 个附件的 SHA-256、更新清单的 11 个平台条目、7 份更新包签名和两份 macOS 安装包内的应用签名。
- 从 ClipMan 升级到 ClipLeaf 时，数据迁移和 macOS 辅助功能重新授权见 [ADR 0023](../adr/0023-clipleaf-rename.md)。
- **产品页**：[clipleaf.app](https://clipleaf.app) 使用本仓库 `website/`，Vercel 项目 `clipleaf-page` 跟随 `main` 部署。构建时读取最新公开更新清单生成下载链接，并预渲染中文 `/` 和英文 `/en/` 两个页面，附带 hreflang、JSON-LD、`sitemap.xml` 和 `llms.txt`（ADR 0025）。首屏演示会自动演示一次复制，访客在页面上复制的文字会进入演示面板；滑过后右下角有跟随浮窗。
- 产品页使用本地字体。中英文标题共用 15.5 KB 的字体文件，正文和等宽字体各用一个可变字重文件。网页演示中的粘贴和定位文件标为模拟操作。
- 官网[中文演示](https://clipleaf.app/#demo)和[英文演示](https://clipleaf.app/en/#demo)默认展示 35.5 秒宣传片，可切换到 56.1 秒完整演示，两片均有独立封面和可选字幕。宣传片沿用 `/demo/clipleaf-{zh,en}.mp4`，完整演示在 `/demo/clipleaf-full-{zh,en}.mp4`。
- `bun run promo:render --film` 默认生成中文横版，加 `--lang zh,en --format 16x9,9x16,3x4` 生成六版宣传片。竖版单独编排了聊天、搜索、文档和主题镜头。`bun run promo:render` 生成六版完整演示。
- 中英文 README 的动图和[科技爱好者周刊](https://github.com/ruanyf/weekly/issues/14258)、[Reddit](https://www.reddit.com/r/macapps/comments/1y9u1dz/comment/19tlu38l2g5hg/) 的链接指向官网演示区。[小众软件](https://meta.appinn.net/t/topic/97712)直接嵌入中文 MP4。[HelloGitHub](https://hellogithub.com/user/Q7uYKLHZe3DhGSo/repo) 投稿使用中文演示链接，公开状态未确认。

## 待办

1. 实机核对：全新安装时欢迎页出现并在授权辅助功能后自动回到欢迎页（`show_onboarding_when_trusted`）；从 2.6.0 升级到 2.6.1，验证后台更新提示、下载进度和“立即重启”，以及新图标在 Dock、任务栏中的显示；Linux X11 密码标记和 XFixes 剪贴板序号只在容器里验证过，需在真实 KDE + KeePassXC 上确认。
2. Windows 代码签名：申请 SignPath Foundation 开源项目免费证书，通过后在 `release.yml` 接入签名步骤。
3. 用 `v2.5.3` 正式包实机核对：macOS 从 ClipMan 2.5.x 自动更新后的数据迁移、`ClipLeaf.app` 改名、开机自启与辅助功能重新授权；Windows（MSI 与 NSIS 旧安装）和 Linux deb/rpm 的替换升级与自启迁移。
4. 实机核对 Windows 旧版卸载失败时安装中止、Linux X11（无剪贴板管理器）取用历史后粘贴。
5. 在隔离测试环境执行[桌面回归检查](NATIVE_QA.md)，核对连续粘贴和普通粘贴切换、托盘隐私、应用排除、外接盘恢复、跨屏缩放、唤醒和升级。
6. 实机核对“点击图标打开 QuickBar”：Windows 10/11 上从托盘图标和溢出区打开后自动粘贴回原窗口、再点图标能关闭；macOS 上再点图标能关闭、右键仍弹出菜单。
7. 实机核对链接清理：浏览器、微信、小红书、B 站等 App 复制的链接在采集后被改写；“始终纯文本”以外的模式下富文本复制保持原样；Finder 粘贴“去掉位置信息”的 HEIC 副本。
8. 产品页收录：在 Google Search Console、Bing Webmaster Tools 和百度搜索资源平台验证 clipleaf.app 并提交 `https://clipleaf.app/sitemap.xml`。

## 已知问题 / 注意事项

- `3.0` 分支的 README 和 AGENTS.md 开发命令带预览配置，合并到 `main` 发布前改回默认配置。
- 2026-12 上旬的预览包建的 `sync_peers` 表缺 `favorites` 列，不做迁移。装过这些包的电脑同步连不上时，删除预览版数据目录后重新配对。
- 打开 QuickBar 会短暂激活 ClipLeaf，导致 Finder 文件重命名等失焦即退出的临时编辑框中断（详见 `docs/adr/0014-quickbar-macos-window.md`）。
- Linux 纯 Wayland（无 XWayland）下剪贴板监听无法启动。
- `tauri::Builder` 创建之前的日志（ClipMan 身份迁移的信息日志）不写入日志文件；迁移失败的错误在 `setup()` 里记录，会写入。
- 自定义数据目录启动时若数据库损坏会隔离备份为 `.corrupt-*` 并重建空库；若目录或数据库缺失，可重新选择已有 ClipLeaf 数据目录。取消后退出，保留原配置。
- 搜索最多展示 1000 条；应用排除目前仅支持 macOS；图文混选时合并粘贴跳过图片；原图预览上限 16 MiB，文本/文件预览与在线编辑上限 1 MiB（复制/粘贴始终使用完整内容）。
