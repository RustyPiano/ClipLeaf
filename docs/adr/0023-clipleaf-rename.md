# 0023 更名为 ClipLeaf

- 状态：已采纳（v2.5.1 改产品名与仓库，v2.5.2 改其余标识）

## 决定

- 产品名、界面文字、安装包文件名、GitHub 仓库（`RustyPiano/ClipLeaf`）、bundle identifier（`app.clipleaf.desktop`）、可执行文件名（`clipleaf`）、Linux 包名（`clip-leaf`）、数据库文件名（`clipleaf.db`）和 macOS 签名证书（`ClipLeaf Code Signing`）全部使用 ClipLeaf。
- identifier 变化后数据目录随之变化。`src-tauri/src/identity.rs` 在 Tauri 创建窗口之前，把旧 identifier `com.clipman.manager` 下的应用数据目录、本地数据目录（Windows WebView2 数据）和 macOS `~/Library/WebKit` 目录移到新 identifier 下；应用数据目录在目标已存在时逐项合并，同名项冲突则报错退出、不覆盖任何文件；WebView 数据目录只保存主题等界面状态，目标已存在或移动失败时记录日志并保留旧目录，不阻止启动（macOS 的 WebKit 和系统偏好在应用启动时就可能按新 identifier 建好目录）。移动应用数据目录之前，先改写旧目录 `settings.json` 中位于旧目录内的自定义数据路径（写入临时文件后替换）；改写失败时不移动目录，下次启动重试。打开数据库前把 `clipman.db` 的 `-wal`/`-shm`/`-journal` 先改名为 `clipleaf.db` 对应文件，最后改名主库；上次改名中断时从剩余文件继续。两个主库同时存在、目标文件已存在，或只剩旧日志文件没有主库时报错，不打开数据库。
- macOS 辅助功能授权绑定 identifier 和签名证书，identifier 变更后无论如何都要重新授权一次，因此证书在同一版本一起更换。新证书与旧证书参数相同（RSA 2048、10 年、Code Signing EKU），生成参数和文件在仓库根目录被忽略的 `ClipLeaf-signing/`。
- macOS 应用在 `ClipMan.app` 中启动时，先把应用包改名为同目录下的 `ClipLeaf.app`，从新路径重新启动自身后退出。改名失败（例如目录无写权限）只记录日志，不影响使用。
- 启用开机自启时，macOS 和 Linux 在数据迁移后重新登记自启项，Windows 每次启动只在当前用户的 `Run` 中缺少自启插件所用名称的值时补写，保留任务管理器的禁用设置。确认新项存在后才删除已启用的 `ClipMan` 旧项，失败时记录日志。
- Windows MSI 固定 `upgradeCode` 为旧产品名推导出的 `37b0ab03-ac3b-5161-9116-4ffd3268dc29`，否则新 MSI 会与旧版并存。Windows NSIS 安装前通过 `src-tauri/windows/hooks.nsh` 静默卸载登记在 `Software\clipman\ClipMan` 和 `Software\clipman\ClipLeaf` 下的旧安装（保留应用数据）；旧卸载程序无法启动或退出码不为 0 时提示并中止安装，不删除旧卸载程序和注册表项。旧版启用了开机自启时为新安装写入 `Run` 项。
- Linux deb 声明 `Conflicts`/`Replaces: clip-man`，rpm 声明 `Obsoletes: clip-man`。两种包都保留 `/usr/bin/clipman` 转发脚本，旧版写入的自启项和更新后的重启仍能启动应用。
- 只有 identifier 为 `app.clipleaf.desktop` 的正式版执行迁移。ClipLeaf Preview 和 ClipLeaf QA 不移动旧数据，Preview 的 NSIS 安装包也不带卸载旧版的脚本。
- 应用图标在 macOS 26 及以上使用 Icon Composer 格式的 `src-tauri/icons/AppIcon.icon`：叶子是取自原图标的一层，深色底由 `icon.json` 的渐变填充生成。Tauri 打包时用 Xcode 26 以上的 actool 把它编译成 `Assets.car` 并写入 `CFBundleIconName`。只有 `icon.icns` 的应用在 macOS 26 上会被系统缩小并垫上一层灰底。`icon.icns` 保留，供更早的系统使用。
- 旧版本遗留的历史名称只在迁移代码中出现：`com.clipman.manager`、`clipman.db`、`.clipman.key`（v1 之前的加密密钥）、自启项名称 `ClipMan` 和 NSIS 注册表路径。
