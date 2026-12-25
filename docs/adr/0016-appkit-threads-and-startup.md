# 0016 AppKit 线程与启动顺序

- 状态：已采纳

## 决定

- 窗口显示、激活等 AppKit 操作都派发回主线程执行。前端 IPC 命令和 single-instance 回调都可能运行在 Tokio worker 上。
- 最先注册 single-instance 插件，处理第二个进程的启动请求。macOS 通过 Spotlight 或 `open` 再次打开运行中的应用时，系统直接向已有进程发送 `RunEvent::Reopen`。两个入口都在已有进程中打开 QuickBar。
- 启动时设置 `activate_ignoring_other_apps(false)`。macOS 将主窗口的 `focus` 设为 `false`，避免 Wry 创建 WebView 时主动激活应用。第一响应者由[面板初始化](0014-quickbar-macos-window.md)设置。
- 在 `Info.plist` 中声明 `LSUIElement = true`，避免 LaunchServices 再次打开应用时让图标留在程序坞。tao 启动时会将激活策略设为 `Regular`，因此在 `setup()` 中设置 `Accessory`。
- macOS 可能在发送 `Reopen` 前激活 ClipLeaf。启动时和每次切换应用时记录最近的外部前台应用。打开 QuickBar 时若 ClipLeaf 已在前台，就用该应用作为粘贴目标。

## 已知问题

采集线程直接读取前台应用并绘制应用图标，没有回到主线程，见 #3。
