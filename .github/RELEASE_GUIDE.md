# ClipLeaf 发布指南

| 版本 | 构建与用途 | 数据 | 自动更新 |
| --- | --- | --- | --- |
| 预览版 Preview | 向 `3.0` 推送应用改动时自动构建，供自用 | 独立 | 不更新 |
| 测试版 Beta | 标签 `vX.Y.Z-beta.N`，供用户手动安装试用 | 与正式版共用 | 更新到更高的测试版或正式版 |
| 正式版 | 标签 `vX.Y.Z`，面向所有用户 | 与测试版共用 | 只更新到正式版 |

大版本先测试一到两周，最后一个测试版没有严重问题才发布正式版。小修复可以直接发正式版。

3.0 正式发布前，从 `3.0` 分支打测试版标签。正式发布后，日常开发、预览版构建和测试版发布都回到 `main`。只有修复旧版本时才临时开维护分支。

## 发布 3.0 测试版

1. 在 `3.0` 分支按下方路径 A 准备 `3.0.0-beta.1`，后续依次使用 `beta.2`、`beta.3` 等。要在 Actions 手动指定标签重跑，默认分支也需要包含 [`beta-channel.yml`](workflows/beta-channel.yml)。
2. 发布说明中文在前、英文在后，中间用单独一行 `---` 分隔，应用按界面语言显示其中一段。每段第一个 `###` 之前写主要变化和升级提醒，在 Release 页直接显示，其余内容折叠。没有这段开头时全部直接显示。每段开头都要写明「**3.0 会升级现有数据库，升级后无法再用 2.x 打开。请在安装前备份数据。**」列出测试重点和已知问题。
3. 按步骤 3–5 核对草稿、公开发布并检查 Beta channel。把对应标签的 Release 链接给测试者。Windows 安装 EXE，Linux 使用 AppImage。
4. 达到转正条件后，将测试通过的代码合入 `main`，以 `3.0.0` 重新构建和发布。保留原测试版标签和预发布标记。

## 发布步骤

### 1. 准备发布

确认当前分支正确，所有待发布的更改已提交并推送。

```bash
BRANCH=$(git symbolic-ref --short HEAD)
git pull --ff-only origin "$BRANCH"
git status            # 工作区应干净
```

版本号写在四个文件里（`package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`）。**不要手动逐个改** —— 用脚本一次性同步，避免漏改导致的版本漂移（CI 的 `versions` 作业和 release 的 `preflight` 作业都会因此失败）。

### 2. 升级版本号 + 创建标签

脚本接收 `X.Y.Z` 或 `X.Y.Z-beta.N`，各段都不带前导零，N 从 1 起。脚本在修改文件前检查格式、版本顺序和已有标签。没有打标签时可重复准备同一版本。发布 `X.Y.Z` 后不能退回同版本的测试版。

**路径 A —— 本地脚本（需要 Bash 和 Git，无需 Rust/Bun）**

```bash
VERSION=3.0.0-beta.1
git fetch origin --tags
scripts/release.sh "$VERSION"
$EDITOR ".github/release-notes/${VERSION}.md"
git add package.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock \
  README.md README_ZH.md ".github/release-notes/${VERSION}.md"
git commit -m "release: v${VERSION}"
git tag "v${VERSION}"
git push --atomic origin "HEAD:$BRANCH" "refs/tags/v${VERSION}"
```

**路径 B —— GitHub「Prepare Release」工作流（仅限 `main`）**

1. 先把填好的 `.github/release-notes/<版本号>.md` 提交到 `main`（工作流不会替你生成，避免发出空说明）。
2. Actions → **Prepare Release** → 从 `main` 运行 → 填入不带 `v` 的版本号。流程检查输入后同步版本，仅暂存发布相关文件，在本地创建提交和标签，再一次性推送两者；任一推送被拒绝时，远端两者都保持原状。同一时间只运行一个发布准备任务。
3. **前置条件：** 必须配置 `RELEASE_PAT` secret（具有仓库 `contents: write` 权限的 Personal Access Token）。内置 `GITHUB_TOKEN` 推送标签不会触发下游 Release 工作流；没有 PAT 时，Prepare Release 在修改仓库前停止。
4. 已有标签的版本直接在对应 **Release** 运行中重试。构建或上传失败时使用 **Re-run failed jobs**；最终检查发现附件或更新清单不完整时使用 **Re-run all jobs**，重新生成并验证产物。需要修改源码或配置时使用新版本号。Prepare Release 会拒绝再次修改已有标签的版本。

> README 始终指向正式版。版本徽章动态生成，`scripts/release.sh` 只在准备正式版时更新下载文件名。

### 3. 等待构建完成

1. 访问 GitHub Actions: `https://github.com/RustyPiano/ClipLeaf/actions`
2. 查看 "Release" workflow 运行状态
3. `preflight` 核对版本、发布说明和上一个公开正式版的更新公钥。`draft-release` 为该标签创建或复用唯一的草稿 Release。
4. `quality` 调用 CI，与四个打包任务同时运行。打包只上传到草稿；`verify-release` 要等 `quality` 和打包都通过才运行。
5. 等待 `verify-release` 通过。该作业用 `--generate-manifest` 生成带公开直链的 `latest.json`，验签后上传到草稿并重新下载核验。失败时保留草稿，排除原因后重新运行 Release。

构建产物（具体的 updater 压缩包/签名后缀随 Tauri 版本变化，以 Draft Release 为准）：

- **macOS (Apple Silicon / Intel)**: `.dmg`, `.app.tar.gz` 及签名
- **Windows** 提供 NSIS `.exe` 及签名，正式版另有 `.msi` 及签名
- **Linux** 提供 `.AppImage` 及签名，正式版另有 `.deb`、`.rpm` 及签名
- **Updater**: `latest.json`

### 4. 编辑 Release 说明

`Release` 的全部作业通过后：

1. 进入 Releases: `https://github.com/RustyPiano/ClipLeaf/releases`
2. 找到当前标签对应的 Draft release
3. 点击 "Edit draft"
4. 检查自动生成的下载表和 `.github/release-notes/<版本号>.md` 的内容是否正确
5. 可选: 添加截图或演示 GIF
6. 核对工作流已按版本自动设置 “Set as a pre-release”。测试版勾选，正式版不勾选。
7. 点击 “Publish release”。公开后，对应通道的已安装用户会收到更新。
8. **检查 Beta channel**。工作流用发布标签的代码校验公开直链和签名。若版本更高，核对 [测试版清单](https://github.com/RustyPiano/ClipLeaf/releases/download/beta-channel/latest.json) 的版本和下载地址。失败时重跑该作业，或在 Actions → Beta channel → Run workflow 填入完整标签。测试版跳过第 9、10 项，直接进入第 5 节。
9. **检查官网下载版本**。在仓库 Actions secrets 中配置 `VERCEL_DEPLOY_HOOK`，值为 Vercel 项目 `clipleaf-page` 的 Deploy Hook。官网代码不在本仓库，`clipleaf-page` 从官网仓库的 `main` 构建。公开检查通过后 `website` 作业请求重建。未配置时工作流会发出警告，可用 `vercel redeploy <URL> --target production` 重建官网。部署完成后核对中英文下载区的版本和四个链接。
10. **Homebrew tap 自动同步**：Release 公开后，`homebrew-tap.yml` 从 GitHub API 读取两个 DMG 的 sha256，更新 `RustyPiano/homebrew-tap` 的 `Casks/clipleaf.rb` 并推送。推送使用 secret `HOMEBREW_TAP_TOKEN`（只授权 `homebrew-tap` 仓库 Contents 读写的 fine-grained token）。预发布版本跳过；标签不是最新正式版时作业失败，避免降级。失败后在 Actions → **Homebrew tap** → Run workflow 填入标签重跑。

`verify-release` 的通过记录是公开草稿前的必要检查。GitHub 的手动发布按钮不会自动受到工作流结果限制。

### 5. 验证发布

发布后检查:

```bash
# 下载并测试安装包
# macOS
VERSION=2.2.1 # 示例：替换为刚发布的版本
curl -fL "https://github.com/RustyPiano/ClipLeaf/releases/download/v${VERSION}/ClipLeaf_${VERSION}_aarch64.dmg" -o ClipLeaf.dmg

# 打开 dmg，将 ClipLeaf 拖入 Applications 后验证签名
open ClipLeaf.dmg
codesign -dv --verbose=2 /Applications/ClipLeaf.app
codesign --verify --strict /Applications/ClipLeaf.app

# 验证签名（自签名证书；spctl 因未公证会判为 rejected，属正常现象）
# 应显示 Authority=ClipLeaf Code Signing，且严格验证成功
```

历史更新说明保存在 [GitHub Releases](https://github.com/RustyPiano/ClipLeaf/releases)。正式版公开后，可从 `main` 移除该版说明文件；重新运行发布时，工作流从对应标签读取文件。

## 发布前人工检查

- [ ] `.github/release-notes/<版本>.md` 内容写实、准确
- [ ] README 的**功能列表**已随新特性更新（版本号是自动的，特性描述不是）
- [ ] 安装包在目标平台实测通过
- [ ] 发布 3.0 前，确认「设置 → 关于」里的官网、支持 ClipLeaf 和使用指南，「同步电脑」里的同步教程，「存储」里的备份教程均可打开对应语言的页面，检查更新说明里的链接
- [ ] 如已通过[远程配置](../config/README.md)邀请 2.x 用户试用 Beta，转正前撤下邀请
- [ ] 已知 bug 已在团队当前的跟踪渠道登记

正式版公开并通过 `verify-public` 后，在官网仓库运行 `bun run website:mirror-stable --dry-run` 核对下载文件，再用 `bun run website:mirror-stable` 同步到镜像。若官网已提前重建，镜像就绪后重新部署，检查中英文首页的四个主下载链接和 GitHub 备用链接。

## 本地发布构建

`bun tauri build` 会生成 updater artifact。因为 `src-tauri/tauri.conf.json` 配置了 updater 公钥，本地完整发布构建需要设置：

```bash
export TAURI_SIGNING_PRIVATE_KEY="..."
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="..."
bun tauri build
```

GitHub Actions secrets 已配置时，GitHub 只能列出 secret 名称，不能读回 secret 值。可用下面命令确认仓库里是否存在对应 secret：

```bash
gh secret list --repo RustyPiano/ClipLeaf
```

本机缺少更新私钥，而 GitHub Secrets 仍保存原私钥时，继续通过 Actions 发布，并从独立备份恢复本机所需的原私钥。更新私钥、密码和对应公钥需要妥善备份。

原私钥彻底丢失时，新密钥签名的更新无法通过既有客户端中的旧公钥验证，旧用户需要手动安装新版本。常规发布会拒绝与上一个公开正式版不同的公钥；有意更换密钥需要明确安排升级迁移，不能直接覆盖 Secrets 和配置后继续发布。首次发布没有历史公钥可供比较，最终产物仍须通过当前公钥验签。参见 [Tauri 更新签名说明](https://v2.tauri.app/plugin/updater/#signing-updates)。

### 单独验证发布产物

本机安装 `gh`、Python 3 和 `minisign` 后，可以只读验证已经构建的草稿或公开版本。校验草稿时，`gh` 登录账户需要该仓库的推送权限：

```bash
python3 scripts/verify-release.py --repo RustyPiano/ClipLeaf --tag v2.3.0
```

本地四份版本清单应与指定标签一致。下载和验签文件保存在已忽略的 `src-tauri/target/release-verification/`，脚本不会修改 Release。仅核对与上一个公开正式版的公钥是否一致时，增加 `--check-key-only`。验证公开直链时加 `--public`，脚本会读取标签中的配置。

如果只验证代码是否能编译，使用：

```bash
bun run build
cd src-tauri && cargo build
```

### 常见问题

**Q: Workflow 构建失败怎么办?**

A: 检查失败作业的 Actions 日志，并在对应 Release 运行中重新运行失败作业。已有标签保持不变。常见原因：

- Rust 依赖问题: 更新 `Cargo.toml`
- Node/Bun 依赖: 运行 `bun install`
- 平台特定问题: 检查对应平台的构建日志
- Updater 签名问题: 确认 `TAURI_SIGNING_PRIVATE_KEY` 和 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` 已配置为 GitHub Secrets

**Q: 如何删除错误的 Release?**

A:

```bash
# 删除远程标签
git push --delete origin v1.0.0

# 删除本地标签
git tag -d v1.0.0

# 在 GitHub 上手动删除 Release
```

**Q: 如何配置代码签名?**

A:

- **macOS**: 已配置。Release 构建用**自签名证书**签名（无需 Apple Developer 账号）。目的是让 app 的签名要求（Designated Requirement）在各版本间保持稳定——用户只需授予一次辅助功能权限，更新后也不会失效（ad-hoc 签名每次构建哈希都变，会反复要求重新授权）。涉及：
  - GitHub Secrets：`APPLE_CERTIFICATE`（`.p12` 的 base64）、`APPLE_CERTIFICATE_PASSWORD`；`release.yml` 中写死 `APPLE_SIGNING_IDENTITY: 'ClipLeaf Code Signing'`。
  - 证书、私钥和 p12 密码保存在仓库根目录被忽略的 `ClipLeaf-signing/`（`cert.cnf` 是生成参数，`password.txt` 是 p12 密码），**必须永久复用同一张**；一旦更换，所有用户在下次更新后都要重新授权辅助功能。务必另行备份该目录。v2.5.2 起使用这张证书，`ClipMan-signing/` 是此前的旧证书，仅作存档。
  - **未做公证（notarization）**：用户首次打开仍会遇到 Gatekeeper“无法验证开发者”提示（右键打开 / “仍要打开”一次即可）。要彻底消除该提示，需付费的 Apple Developer ID + 公证。
- **Windows**: 需要 Code Signing 证书（未配置）。
- **Linux**: 通常不需要。

参考: https://tauri.app/distribute/

## 发布流程涉及的文件

| 文件                                    | 作用                                                                               |
| --------------------------------------- | ---------------------------------------------------------------------------------- |
| `scripts/release.sh`                    | 一键升级四个清单 + README 文件名 + 生成 release notes 模板（纯 sed，无工具链依赖） |
| `scripts/check-versions.sh`             | 断言四个清单版本一致；可选传入期望版本/标签再断言相等                              |
| `scripts/release-body.sh`               | 生成 Release 正文：下载表、Homebrew 命令、大版本截图和可折叠的发布说明 |
| `scripts/third-party-licenses.sh`       | 重新生成随安装包分发的第三方许可，依赖变化后运行并提交。加 `phone` 参数时生成手机网页的许可，由 `phone.yml` 调用                             |
| `scripts/version-utils.sh`             | 共享版本格式、顺序和已有标签检查                                                  |
| `scripts/verify-release.py`            | 校验历史公钥、平台附件、更新清单及更新包签名                                      |
| `.github/workflows/prepare-release.yml` | 检查输入、同步版本、原子推送提交与标签（需 `RELEASE_PAT`）                         |
| `.github/workflows/ci.yml`              | push/PR 与 Release 共用的前端、发布脚本及 macOS/Linux/Windows Rust 检查           |
| `.github/workflows/release.yml`         | 校验发布输入和公钥、调用 CI、构建签名与草稿、统一验证产物                         |
| `.github/workflows/beta-channel.yml`    | 校验已公开的测试版和正式版，仅向前更新测试版清单 |
| `.github/workflows/homebrew-tap.yml`    | Release 公开后更新 Homebrew tap 的版本号和 sha256                                  |
| `.github/workflows/release-cache.yml`   | 在 main 上预编译四个打包平台的 release 依赖，供标签构建恢复缓存                     |
