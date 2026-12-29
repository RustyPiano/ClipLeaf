# 0022 发布与 CI 流水线

- 状态：已采纳

## 决定

### 测试版通道

- 测试版 `X.Y.Z-beta.N`（N 从 1 起，无前导零）和正式版 `X.Y.Z` 共用 `app.clipleaf.desktop` 和数据目录。用户手动安装测试版后，应用按当前版本选择更新地址，无需另存通道选项。版本按 SemVer 排序，`beta.2` 早于 `beta.10`，同版本的正式版排在所有测试版之后。转正后自动回到正式版通道。
- GitHub 的 `releases/latest` 不包含预发布版本。测试版读取 `beta-channel`，正式版读取 `releases/latest`。检查失败时改读官网镜像对应通道的清单。清单保留 GitHub 直链，客户端只将本仓库、同一版本的安装包映射到镜像。镜像下载发生网络错误时改用原链接，验签失败立即终止。
- 测试版和正式版公开后，`beta-channel.yml` 串行执行，用该标签下的脚本校验公开附件、直链、签名和公钥。公钥与更早的最近一个公开正式版比较。只有版本更高才替换频道清单，避免重跑或旧版修复导致回退。测试版不更新 Homebrew、官网和 README 下载文件名。
- 测试版 Windows 只提供 NSIS，因为 MSI 不接受带字母的预发布号。Linux 只提供 AppImage，因为 deb 和 rpm 会把这种带连字符的测试版排在同版本正式版之后。macOS 仍提供两个架构的 DMG 和更新包。
- Preview 和 QA 使用独立标识，保留检查请求，版本比较始终返回 false。`3.0.0-preview` 低于 `3.0.0`，按默认规则更新会把预览包替换为正式包，破坏数据隔离。

### 构建与发布

- macOS 的 Beta 和正式版只给 ClipLeaf.app 签名。每次发布使用同一张自签名证书，保持签名要求（Designated Requirement）一致，避免升级后重新授予辅助功能权限。应用未经公证，首次打开时仍可能出现 Gatekeeper 提示。
- 在 tauri-action 上传前，使用 hdiutil 将安装磁盘映像转换为无签名的 DMG，检查映像完整性、应用签名和安装窗口资源。自动更新仍使用 Tauri 生成的应用归档和更新签名。
- 工作流自己建立 keychain，并把证书信任为代码签名根，不交给 tauri-action 导入：自签名证书默认不受信任，会被 `security find-identity -v -p codesigning` 过滤掉，Tauri bundler 因此报 "failed to resolve signing identity"。tauri-action 不设置 `APPLE_CERTIFICATE`，bundler 从默认 keychain 取得签名身份。
- tauri-action 固定在 `dev` 分支 2026-07-07 的提交 SHA，冻结发布使用的 action 代码。新版本在这条发布流程上验证后再有意升级，最好升级到正式 tag。
- Release 工作流的 concurrency 不取消进行中的构建：重新推送同一标签时让已有构建完成；不同标签的 ref 不同，不会共用一组。
- `releaseName` 只用版本号，保持 Tauri updater 兼容。
- 草稿 Release 由 `draft-release` 作业在打包前创建一次（重跑时复用已有草稿，同一标签存在多个草稿则失败），四个打包作业通过 `releaseId` 上传到同一草稿。各作业各自用 `tagName` 查找或创建草稿时，几乎同时完成的作业会各建一个草稿（v2.5.1 出现过），附件和 `latest.json` 被拆散。
- Prepare Release 用 `RELEASE_PAT` 推送：内置 `GITHUB_TOKEN` 推送的标签不会触发 Release 工作流。没有 PAT 时在修改仓库前停止。发布说明必须事先提交，工作流不生成模板，避免发出空说明。
- 发布脚本等待版本提交通过分支 CI 后推送标签。检查失败时可以继续修复同一版本。Release 只接受本仓库 `main` 或 `3.0` 上同一提交的成功推送检查，避免重复运行 CI。四个打包任务完成后，`verify-release` 统一校验草稿产物。
- Windows 的两个窗口使用 `src-tauri/capabilities/default.json` 声明权限。Tauri 打包时按静态权限清单裁剪插件命令。如需从前端新增插件调用，应在对应窗口的权限清单中声明。应用自己的 IPC 命令由 `invoke_handler` 注册。Windows 发布与缓存预热使用 16 个代码生成单元，关闭 LTO，用 LLVM 的 `lld-link` 链接，保留 `opt-level = "z"`。MSI 和 NSIS 压缩前端资源，更新器使用系统 Schannel。[同机冷构建实验](https://github.com/RustyPiano/ClipLeaf/actions/runs/47469815096)记录了两种安装包的大小和 Cargo 计时。
- Windows 构建输入推送到 `main` 后，Windows package 工作流为测试版生成 NSIS 安装包，为正式版生成 NSIS 和 MSI 安装包，按完整提交 SHA 保存 14 天。`scripts/windows-package.py` 查找成功工作流的工件，未命中时等待已有作业或通过 Release cache 请求打包。`--verify` 按目标提交的版本核对安装包名称和数量，同时校验 GitHub 归档摘要、清单中的提交和每个文件的 SHA-256。发布工作流负责签名和验签。
- `preview-package.yml` 在两个系统上都关闭 LTO，使用 16 个代码生成单元，包体积比正式版大。macOS 和 Linux 发布保留 fat LTO 和单个代码生成单元。此前本机的 ThinLTO 实验使构建时间减半，可执行文件从 6.3 MB 增至 8.7 MB，gzip 后从 3.5 MB 增至 4.4 MB。
- macOS 安装窗口用 `bundle.macOS.dmg` 设置背景和图标位置，箭头指向叶形底托上的“应用程序”文件夹，不写安装说明。背景源文件是 `src-tauri/macos/dmg-background.svg`，按 1 倍和 2 倍渲染后用 `tiffutil -cathidpicheck` 合成 `dmg-background.tiff`，在 Retina 屏上保持清晰。Tauri 在 CI 中默认跳过 Finder 排版，预览包和正式发布都设置 `TAURI_BUNDLER_DMG_IGNORE_CI=true`，预览包另检查 DMG 里的 `.DS_Store` 和背景文件。
- 标签运行只能读取默认分支和本标签创建的缓存，读不到上一个标签的缓存，以前每次发布都从零编译依赖。macOS/Linux 由 `release-cache.yml` 预热，Windows 由 `windows-package.yml` 共用发布的依赖缓存。预热构建运行 `tauri build --no-bundle`（与 tauri-action 相同的特性和环境，直接 `cargo build` 会让部分 crate 重新编译），用 `shared-key` 保存缓存；Release 用同一个 key 恢复且不保存。Cargo 清单或工具链变化时触发，另每 5 天运行一次，避免缓存因 7 天未访问被清除。
- CI 不生成调试信息（`CARGO_PROFILE_DEV_DEBUG=0`、`CARGO_PROFILE_TEST_DEBUG=0`），缩小 target 目录，减少缓存恢复和链接时间。浏览器回归测试把 Chromium 拆成两个作业，较慢的 WebKit 拆成三个，各自只安装一个浏览器。默认的两个并发已用满 CI 机器的 CPU，增加并发不会更快。
- `cargo test` 和 `cargo clippy` 会构建 Tauri 应用，需要 `dist/` 存在，CI 的 Rust 作业先构建前端。
- macOS 的 Rust 作业不编译 `#[cfg(windows)]` 的剪贴板和窗口 FFI，所以单独在 Windows runner 上运行 clippy 和测试。MSVC 目标无法从 macOS 交叉编译，因为 rusqlite 内置的 SQLite（C 代码）需要 MSVC 工具链。
- 开发和测试构建单独优化 `image` 与内置 SQLite，缩短图片编码和数据库测试的运行时间。
- GitHub 的缓存总量默认上限为 10 GB，超出后会淘汰较早使用的缓存。`phone.yml` 只读取 CI 的 `rust-linux` 缓存，不另存一份 `src-tauri` 依赖。
- 依赖不生成调试信息（`[profile.dev.package."*"] debug = false`），`target/debug` 约减小一半；本 crate 保留完整调试信息，便于断点调试。
- `scripts/release.sh` 用锚定的正则改版本号：package.json 和 tauri.conf.json 只改两格缩进的顶层 `"version"`，Cargo.toml 只改从第 0 列开始的 `version =`，Cargo.lock 只改 clipleaf 包名的下一行，不碰依赖的版本。README 下载文件名里的版本整体重写，README 和清单已经不一致时也能修正；版本徽章是动态的，不需要修改。原地修改文件的 sed 写法同时兼容 GNU 和 BSD。
- `scripts/check-versions.sh` 只用 grep 和 sed，在 macOS 和 Ubuntu runner 上行为一致。
- `scripts/verify-release.py` 对每个附件只验签一次，默认平台条目和安装格式条目可能指向同一个附件。附件被替换后 ID 会改变，已下载的内容仍要经过验签。
- 四个打包任务设置 `uploadUpdaterJson: false`。全部完成后，`verify-release` 从同一草稿的附件和签名生成清单。正式版有 11 个平台条目，Windows 默认选 MSI。测试版有 8 个条目，Windows 默认选 NSIS。生成时直接使用标签对应的公开下载地址。安装包和签名校验通过后只上传一次 `latest.json`，再下载核验。
- 正式版公开后，`homebrew-tap.yml` 验证最新版本、匿名下载直链和签名，再同步 Homebrew，并通过 `VERCEL_DEPLOY_HOOK` 请求重建官网。部署状态以 Vercel 为准。
- 发布说明写在 `.github/release-notes/<版本号>.md`，中文在前、英文在后，用单独一行 `---` 分隔。`release.yml` 在打标签后要求该文件存在。草稿 Release 的正文由 `scripts/release-body.sh` 生成，在说明前加一张按系统排列的下载表，正式版再加 Homebrew 命令。每种语言第一个 `###` 之前的内容直接显示，其余折进 `<details>`，没有开头内容时不折叠。`X.0.0` 正式版在折叠部分前放 QuickBar 截图，链接到官网演示。折叠标签和截图只由脚本添加，因为「关于」页不显示 HTML 和图片。`latest.json` 只带说明原文，「关于」页按界面语言显示其中一段。
- 发布者填 `ClipLeaf`。NSIS 用发布者拼注册表路径，此前默认取标识中的 `clipleaf`，注册表不分大小写，已有安装能继续识别。换成其他名称需要在 `hooks.nsh` 里增加迁移。NSIS 安装界面按系统语言显示英文或简体中文。MSI 保持 `en-US`，因为文件名带语言，官网、README 和 WinGet 都引用它。
- 打包作业用 GitHub 的构建来源证明记录安装包和更新包的摘要，用户可用 `gh attestation verify` 核对。
- 依赖的许可全文放在 `src-tauri/licenses/third-party.html`，随安装包分发，从「关于」页打开。文件由 `scripts/third-party-licenses.sh` 生成并提交，CI 重新生成后比对。这样本机构建不需要安装 cargo-about。手机网页的依赖许可由 `phone.yml` 用同一脚本加 `phone` 参数在构建时生成，并入网页的 `license.txt`，不提交到仓库。
