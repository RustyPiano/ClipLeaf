# 0016 AppKit 线程与启动顺序

- 状态：已采纳

## 决定

- 窗口显示、激活等 AppKit 操作都派发回主线程执行。前端 IPC 命令和 single-instance 回调都可能运行在 Tokio worker 上。
- 最先注册 single-instance 插件，处理第二个进程的启动请求。macOS 通过 Spotlight 或访达再次打开运行中的应用时，系统直接向已有进程发送 `RunEvent::Reopen`。两个入口都在已有进程中打开 QuickBar。
- 在 `Info.plist` 中声明 `LSUIElement = true`，避免再次打开应用时图标留在程序坞。tao 启动时会将激活策略设为 `Regular`，因此仍要在 `setup()` 中设置 `Accessory`。
- macOS 可能在发送 `Reopen` 前激活 ClipLeaf。启动时和每次切换应用时记录最近的外部前台应用。打开 QuickBar 时若 ClipLeaf 已在前台，就用该应用作为粘贴目标。

## 已知问题

采集线程直接读取前台应用并绘制应用图标，没有回到主线程，见 #3。
