# 0014 macOS QuickBar 保留原应用前台状态

- 状态：已采纳

## 决定

QuickBar 使用非激活面板。面板成为 key window 后，`WKWebView` 接收键盘和输入法事件，原应用留在前台。这样可以在访达改名时搜索并粘贴文件名。

- 启动时在主线程创建 `TaoWindow` 的子类 `ClipLeafQuickBarPanel`，用 `object_setClass` 换给隐藏的主窗口。子类没有实例变量，保留 tao 的窗口状态、方法、代理和 WebView。它让 `_isNonactivatingPanel` 返回 `YES`，并在初始化和每次设置样式后调用 `_setPreventsActivation:YES`。前者让窗口在应用未激活时接收键盘，后者避免鼠标点击激活应用。
- WebKit 会用 KVO 观察窗口，运行时的类可能是系统生成的 `NSKVONotifying_TaoWindow`，所以用 `-class` 取声明的类。类不符或私有方法缺失时记录错误，应用照常启动，保证用户仍能更新到修复后的版本。预览包工作流启动应用后检查面板配置成功的日志。
- 初始化时单独把 WebView 设为第一响应者。显示和重新聚焦只调用 `orderFrontRegardless` 和 `makeKeyWindow`。保留 `NSFloatingWindowLevel` 和 `Auxiliary | CanJoinAllSpaces | FullScreenAuxiliary | Transient | IgnoresCycle`，让面板可在其他应用的全屏 Space 上显示。显示器选择、阴影和淡入见 [ADR 0015](0015-quickbar-window-geometry-and-shadow.md)。
- tao 的 `is_focused` 查询 `isKeyWindow`。`windowDidResignKey:` 发出 `Focused(false)`，未钉住时收起。切换应用时监听 `NSWorkspace` 的激活通知，点击前台应用窗口时监听 `NSEvent` 全局鼠标按下事件。两种情况下，即使面板仍是 key 也收起。点击时按位置查窗口编号，只响应前台应用（不含 ClipLeaf）拥有的窗口，避免点击输入法候选窗、截屏界面、菜单栏或程序坞时误收起。忽略已隐藏窗口和重新聚焦后迟到的失焦事件。钉住时更新目标，配对、迁移、文件对话框和拖出期间保留窗口。
- 原生文件对话框可临时激活 ClipLeaf。选定或取消后，若 ClipLeaf 仍在前台，先恢复打开对话框前的应用，再让面板接收键盘。恢复失败不影响用户在对话框里的选择。拖出文件不激活 ClipLeaf。复制、收起和[自动粘贴](0012-copy-and-paste.md)都跳过对当前前台应用的重复激活。
- 系统把触控板捏合发给最前面的应用，不看指针在哪个窗口，QuickBar 自己收不到。`pinch.rs` 用只监听的 event tap 旁听，指针在 QuickBar 上时直接交给 WebView。它需要辅助功能授权，未授权时仍可用按钮、按键、双击和 ⌘ / Ctrl + 滚轮缩放。

## 取舍

- 不换成 `NSPanel` 的子类。`NSPanel` 不认识 tao 的窗口状态，需要转发 tao 重写的方法，还要核对实例大小和偏移。
- macOS 15.8 和 26.7 的独立实验中，两个私有方法缺一不可。缺少前者时窗口收不到键盘，缺少后者时点击会激活 ClipLeaf。在用 `NSPanel` 做的独立小样里，WKWebView 可以用系统拼音组字，访达改名框保持编辑状态。
- 换类依赖 tao 的类名和 AppKit 的私有接口。升级 tao 或系统后，需用实际构建复测输入法候选窗、鼠标点击、访达改名、全屏 Space、跨屏和原生文件对话框。
