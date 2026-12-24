# 0014 macOS QuickBar 保留原应用前台状态

- 状态：已采纳

## 决定

QuickBar 使用非激活的 `NSPanel`。面板成为 key window 后，`WKWebView` 接收键盘和输入法事件，原应用留在前台。这样可以在访达改名时搜索并粘贴文件名。

- 在主线程用 `object_setClass` 将隐藏的 `TaoWindow` 换成无新增实例变量的 `ClipLeafQuickBarPanel`，保留原窗口、代理和 WebView。WebKit 会用 KVO 观察窗口，运行时的类可能是系统生成的 `NSKVONotifying_TaoWindow`，所以用 `-class` 取声明的类。换类前核对这个类及其父类、实例大小和 tao 的 `ivars` 偏移。面板必须完全放在 tao 的状态区之前。
- tao 0.38.0 把 `focusable` 和 `maximizable` 放在 `WindowState` 中，代理仍会直接读写。四个重写方法从 `TaoWindow` 开始查找实现，沿用 `canBecomeKeyWindow`、`canBecomeMainWindow` 的聚焦判断、`sendEvent:` 的背景拖动和 `setStyleMask:` 的缩放按钮处理。每次设置样式都加上 `NonactivatingPanel`，再调用 `_setPreventsActivation:YES` 同步 WindowServer 的点击激活标记。布局不兼容、私有方法缺失或签名不符、样式设置失败时记录错误，应用照常启动，保证用户仍能更新到修复后的版本。预览包工作流启动应用后检查面板配置成功的日志。
- 初始化时单独把 WebView 设为第一响应者。显示和重新聚焦只调用 `orderFrontRegardless` 和 `makeKeyWindow`。保留 `NSFloatingWindowLevel` 和 `Auxiliary | CanJoinAllSpaces | FullScreenAuxiliary | Transient | IgnoresCycle`，让面板可在其他应用的全屏 Space 上显示。显示器选择、阴影和淡入见 [ADR 0015](0015-quickbar-window-geometry-and-shadow.md)。
- tao 的 `is_focused` 查询 `isKeyWindow`。`windowDidResignKey:` 发出 `Focused(false)`，未钉住时收起。切换应用时，另用 `NSWorkspace` 的激活通知处理新应用已到前台、面板尚未失去 key 的情况。忽略已隐藏窗口和重新聚焦后迟到的失焦事件。钉住时更新目标，配对、迁移、文件对话框和拖出期间保留窗口。
- 原生文件对话框可临时激活 ClipLeaf。选定或取消后，若 ClipLeaf 仍在前台，先恢复打开对话框前的应用，再让面板接收键盘。恢复失败不影响用户在对话框里的选择。拖出文件不激活 ClipLeaf。复制、收起和[自动粘贴](0012-copy-and-paste.md)都跳过对当前前台应用的重复激活。

## 取舍

macOS 15.8 和 26.7 的独立实验中，非激活面板内的 WKWebView 可以用系统拼音组字，访达改名框保持编辑状态。对已经创建的窗口换类后，仅设置样式可以避免键盘聚焦时激活应用，鼠标点击仍会激活。加上私有方法后，两种操作都保留了原应用的前台状态。

运行时换类依赖 tao 和 objc2 的实例布局，也依赖 AppKit 的私有接口。升级这些依赖或系统后，需用实际构建复测输入法候选窗、鼠标点击、访达改名、全屏 Space、跨屏和原生文件对话框。
