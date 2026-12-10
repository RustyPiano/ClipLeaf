## ClipLeaf v2.8.0

### 新功能

- 清理链接跟踪参数：在设置里开启后，复制的链接会去掉来源、分享者等跟踪参数，只留下打开页面需要的部分。规则库会随每天的更新检查刷新。
- 链接转二维码：预览单个链接时可以显示二维码，用手机扫一下就能打开。
- 识别图片里的二维码：预览图片时会识别其中的二维码，内容可以复制，是链接时可以直接打开。
- 去掉位置信息后复制照片：选中 JPEG、PNG、WebP 照片（macOS 上还支持 HEIC）时，可以先去掉拍摄地点和相机信息再复制，原图保持不变。

### 改进

- 从托盘清除未收藏的记录前会先确认，默认选中“取消”。
- QuickBar 按自动粘贴设置显示“复制”或“粘贴”；选中的全是图片时不再提供合并粘贴。
- 富文本预览可以临时切换复制或粘贴的格式。
- 两个全局快捷键都可以直接按键录入，不带修饰键的普通按键不会被接受。
- 应用排除设置只在支持它的 macOS 上显示。
- 操作出错时显示中英文提示；诊断日志只记录错误类别，不写入剪贴板内容。
- 文本大小和图片尺寸上限超出范围时会提示允许的范围，不会保存无效值。

### 修复

- 调整 macOS 上粘贴文件时的剪贴板写入方式，排查 2.7.2 粘贴文件后偶尔崩溃的问题。

### New

- Clean tracking links: turn it on in Settings to strip tracking parameters such as source and sharer IDs from copied links, keeping only what the page needs. The rules refresh with the daily update check.
- Link to QR code: show a QR code for a single link in the preview and open it on your phone.
- QR codes in images: image previews read any QR code they contain. Copy the content, or open it when it is a link.
- Copy photos without location: when only JPEG, PNG or WebP photos are selected (plus HEIC on macOS), copy them without their location and camera details. The originals stay unchanged.

### Improvements

- Clearing unfavorited clips from the tray now asks for confirmation, with Cancel selected by default.
- QuickBar shows Copy or Paste to match the auto-paste setting, and no longer offers merge paste when only images are selected.
- Rich text previews can switch the copy or paste format for one use.
- Both global shortcuts can be recorded by pressing the keys. Plain keys without a modifier are rejected.
- The app exclusion setting only appears on macOS, where it is supported.
- Errors show a message in English or Chinese, and diagnostic logs record only the error category, never clipboard contents.
- Text size and image dimension limits show the allowed range for out-of-range values instead of saving them.

### Fixes

- Changed how files are written to the clipboard on macOS while investigating an occasional crash after pasting files in 2.7.2.
