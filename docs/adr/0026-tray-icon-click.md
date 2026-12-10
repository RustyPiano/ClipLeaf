# 0026 托盘图标的点击行为

- 状态：已采纳（2026-12-04）

## 背景

托盘菜单参考 Maccy，用鼠标点一下就能复制收藏和最近记录；QuickBar 用快捷键打开，方便键盘操作和直接粘贴。有 Windows 用户希望点击托盘图标打开 QuickBar（#12），这也是 Windows 托盘的常见做法。

## 决定

- 托盘的“清除未收藏记录…”打开 QuickBar 的清除确认框，默认聚焦取消。确认后才调用与设置页相同的清除命令。

- 设置项 `tray_click_opens_quickbar` 默认关闭，各平台默认都是点击图标弹出菜单。打开后左键点击图标打开或关闭 QuickBar，右键仍弹出菜单。设置保存后用 `TrayIcon::set_show_menu_on_left_click` 立即切换，不重建托盘。
- Linux 的 libappindicator 托盘不发出点击事件，Tauri 也不支持关闭左键菜单，设置页在 Linux 上不显示这个开关。
- 点击图标的行为与主快捷键相同（`toggle_quickbar_with_panel`，最近面板）。Windows 上按下鼠标时任务栏先成为前台，QuickBar 因失焦隐藏，抬起时的点击事件看到的是已隐藏的窗口。所以失焦隐藏时记录时间，500 ms 内到达的托盘点击视为关闭操作，直接忽略。
- Windows 上记录粘贴目标时，前台窗口如果是任务栏（`Shell_TrayWnd`、`Shell_SecondaryTrayWnd`）、托盘溢出区（Windows 10 的 `NotifyIconOverflowWindow`、Windows 11 的 `TopLevelWindowForOverflowXamlIsland`）或 ClipLeaf 自己的窗口，就改用最近一个外部前台窗口。点击托盘图标会让任务栏成为前台；tray-icon 弹出菜单前会把 ClipLeaf 的隐藏窗口设为前台，从菜单打开 QuickBar 时前台是 ClipLeaf 自己。最近的外部前台窗口由启动时注册的 `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` 跟踪，回调跳过本进程和上述任务栏窗口。
- macOS 上点击菜单栏图标不会改变前台应用，粘贴目标沿用原有的记录方式。
- macOS 上需要 tray-icon 0.25.1 及以上（Tauri 2.12 起）。更早的版本把菜单常驻挂在 `NSStatusItem` 上，AppKit 遇到这种状态栏项时任何点击都弹出菜单，`show_menu_on_left_click(false)` 不起作用。v2.7.0 用的 Tauri 2.11.2 带 tray-icon 0.23.1，所以这个开关在 macOS 上无效。
