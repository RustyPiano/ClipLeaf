# 0024 首次启动引导、自动更新、即时保存的设置与诊断日志

- 状态：已采纳（2026-11-27）

## 决定

- `settings.onboarding_completed` 记录是否看过欢迎页。`settings.json` 不存在或为空、默认数据目录里也没有历史数据库（`clipleaf.db` 或 `clipman.db`）时才是首次启动，取值为 `false`，并立即写入 `settings.json`，用户没点“开始使用”就退出时下次仍显示欢迎页。旧版本一直使用默认设置时不会写 `settings.json`，所以要同时看数据库；旧版本保存的设置缺少这个字段时也按已完成处理，升级用户不会看到欢迎页。`Settings::default()` 取 `true`，恢复默认设置不会重新触发引导。这个字段只由 `complete_onboarding` 修改，`update_settings` 和重置都保留现值。
- 欢迎页叠在 QuickBar 上（`Onboarding.svelte`），页面加载后自己调用 `show_quickbar`。macOS 首次打开和授权后返回都通过[非激活面板](0014-quickbar-macos-window.md)接收键盘输入。用户点击“开始使用”或选择“仅使用复制”后完成引导。按 Esc 只隐藏窗口，下次打开仍显示欢迎页。欢迎页背后的控件设为 `inert`。“更改快捷键”在同一窗口打开快捷键录入框，返回时恢复欢迎页和开始按钮的焦点。
- macOS 的欢迎页、权限提示条、“常规”页和粘贴失败弹窗共用 `request_access`。后端按系统版本选择权限名称。26 及更早为“辅助功能”，可拖入当前应用包。27.0–27.2 为“设备控制和数据访问”，可打开开关或点 + 添加。27.3 起为“系统与 App 保护覆盖”，从 + 添加后选“覆盖系统保护”。三个版本都通过 `Privacy_Accessibility` 打开系统设置。
- 按 macOS 27.4 SDK 的 `AXUIElement.h`，用 `dlsym` 读取 `kAXTrustedCheckOptionTargetBundleIdentifier` 和 `kAXTrustedCheckTargetAllApplications`。任一常量不可用时沿用 `AXIsProcessTrusted`，申请时保持静默。两个常量可用时，[AXIsProcessTrustedWithOptions](https://developer.apple.com/documentation/applicationservices/1459186-axisprocesstrustedwithoptions) 检查全部应用，只有主动申请时设置 `prompt = true`，让 ClipLeaf 短暂出现在“最近请求”中。升级后已有授权仍有效。
- 全部应用检查失败时，`AXIsProcessTrusted` 为真表示部分授权，为假表示未授权。授权结果不缓存。[自动粘贴](0012-copy-and-paste.md)按目标检查。部分授权可以开始使用，设置页和提示条说明可用范围，仅复制模式不提示。
- 申请时收起 QuickBar，浮窗不抢焦点。后端用 `CGWindowListCopyWindowInfo` 查找 `com.apple.systempreferences` 的主窗口。按右侧、左侧、所在屏幕右上角的顺序选位置，避开列表下方的 +。找不到时沿用光标所在屏幕左侧的位置，启动后前 6 秒内继续查找。首次定位或用户移动后不再调整。
- 后端每 500 毫秒检查授权，最长 180 秒。部分授权时浮窗提示先移除再添加，继续等待。只有全部授权才关闭浮窗、显示 QuickBar 并发送 `accessibility-permission-granted`。引导未完成时返回欢迎页。手动关闭或超时停止等待，再次申请让旧请求失效。QuickBar 获得焦点时按需重新检查，忽略过期结果。
- 首次使用可复制地址、链接或图片。示例沿用剪贴板写锁、自身写入标记和采集流程。欢迎页显示时按主快捷键会触发 `onboarding-open`，练习时使用完整的 QuickBar 选择记录。单条取用通过 `copy_to_system_clipboard` 写入系统剪贴板，文字片段使用 `copy_plain_text`。成功后回到欢迎页显示结果，不向其他应用发送粘贴按键。每次打开 QuickBar 最多展示一项提示。连续显示两秒才计一次，每项最多三次，使用该功能或点“知道了”后停止。旧版的提示标记无法区分看过和用过，按一次展示计。
- QuickBar 在本机保存上次运行版本和升级起点。升级时显示“新功能”入口，首次安装不提示。未读入口跨重启保留，可从“关于”重看。
- “新功能”弹窗和“关于”页的折叠内容共用 `WhatsNew.svelte`，文案在 `guide.ts`。页面只介绍连接手机、同步电脑、图中文字与标注、拆分粘贴和粘贴上一条，其余功能通过“完整更新记录”查看。每项最多一个按钮，由 QuickBar 打开对应功能。拆分粘贴需要先选记录，不提供按钮。Linux 只介绍图片标注。
- 介绍配图是界面的局部截图，放在 `src/assets/whats-new/`，中英文和深浅主题各一张。示例内容均为虚构。
- 历史上限低于 5000 时，介绍末尾提供“改为 5000 条”，通过 `update_settings` 只提交 `maxHistoryItems`。保存成功后才显示已修改，失败时在原处显示错误。
- 更新检查在 Rust 端完成（`updates.rs`）：启动 30 秒后检查一次，之后每 24 小时检查一次，可在“关于”页关闭（`auto_check_updates`）。已经发现新版本也继续检查，用户暂缓安装期间又发布修复版时提示会换成最新版本；只在安装中和安装完成等待重启时停止检查。找到的 `Update` 保存在 `UpdateState` 里，安装时复用，界面显示的版本就是实际安装的版本。托盘的“设置”和“安装新版本”先显示 QuickBar，再通过 `settings-open-tab` 分别打开“常规”和“关于”。QuickBar 搜索框旁的“更新”也打开“关于”。
- 安装分两步：`install_update` 下载并安装，后端用 `progress` 是否存在表示正在安装，安装开始时即写入初始进度，通过 `update-progress` 事件报告变化，未知总量时使用不定进度条；完成后由用户点击“立即重启”（`restart_app`）。Windows 安装程序会在安装步骤自动退出应用。“已安装、等待重启”由后端保存（`UpdateInfo.readyToRestart`），设置页切换标签或重新打开后仍显示重启按钮，托盘菜单换成直接重启的“重启以完成更新”，再次调用 `install_update` 会被拒绝。
- 开关和选项立即提交改动字段。文本、数字和滑块在 `change` 时提交，数字不合法时显示错误。缩短历史上限或保留期限前先查询受影响的记录数，有记录要删除时请用户确认。
- 界面立即显示新值。保存和重置按操作顺序执行，最后一个请求完成后采用后端返回值。保存失败时提示错误并重新读取设置。收到 `settings-changed` 后刷新，保留输入中的内容。快捷键录入后等待保存完成再恢复注册。
- 日志使用 `tauri-plugin-log`，同时写到 stdout 和系统日志目录下的 `clipleaf.log`，单个文件上限 2 MB，保留 3 个。插件在 single-instance 之后注册，`tauri::Builder` 之前的日志不会写入文件。panic hook 在 `panic = "abort"` 终止进程前把 panic 信息和 backtrace 写进日志。前端错误只记录预定义的错误类别，原始异常可能包含剪贴板中的文本、链接和文件路径。日志不记录剪贴板内容。
- 收藏导出先写入同目录的临时文件，写完并 `sync_all` 后再替换目标文件，磁盘写满时原有的备份不受影响。导入前校验每一项：文件列表必须是 JSON 字符串数组，图片和缩略图必须能解码，任何一项不合格整个文件都不导入。内容与已有收藏相同的跳过；与未收藏的历史记录相同时把那一行设为收藏，并补上它缺少的 HTML、缩略图和标签。
- “关于”页的“复制诊断信息”只包含版本、系统、条目数量、数据库大小和设置摘要，不包含剪贴板内容、忽略的应用名称和数据路径。点击“反馈问题”会先复制诊断信息，再打开 GitHub 反馈页，用户自行决定是否粘贴和提交。
- 点击返回、按 Esc 或在空搜索框按退格键退出设置。搜索框有内容时，Esc 先清空搜索。搜索定位见 [ADR 0011](0011-settings.md)。托盘选项在“常规”页展开，历史数量和内容大小在“记录”页的“容量限制”中设置。
