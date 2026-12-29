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

**路径 A · 本地脚本**（需要 Bash、Git、jq 和已登录的 GitHub CLI）

```bash
VERSION=3.0.0-beta.1
git fetch origin --tags
scripts/release.sh "$VERSION"
$EDITOR ".github/release-notes/${VERSION}.md"
git add package.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock \
  README.md README_ZH.md ".github/release-notes/${VERSION}.md"
git commit -m "release: v${VERSION}"
bash scripts/push-release.sh "$VERSION"
```

脚本先推送分支，等该提交通过 CI，再推送标签。分支有新提交时，脚本会停止。CI 失败或取消时，分支保留版本提交，标签仍可用。修复并提交后重新执行最后一行即可。如果只需重跑 CI 中失败的作业，等它们通过后执行最后一行。

**路径 B · GitHub「Prepare Release」工作流**

1. 先把填好的 `.github/release-notes/<版本号>.md` 提交到发布分支。`3.0` 只发布测试版，`main` 支持两种版本。
2. 在 Actions 的 **Prepare Release** 中选择发布分支，填入不带 `v` 的版本号。工作流只提交发布相关文件，并调用与路径 A 相同的脚本。同一时间只运行一个发布准备任务。
3. **前置条件：** 必须配置 `RELEASE_PAT` secret（具有仓库 `contents: write` 权限的 Personal Access Token）。内置 `GITHUB_TOKEN` 推送标签不会触发下游 Release 工作流；没有 PAT 时，Prepare Release 在修改仓库前停止。
4. 已有标签的版本直接在对应 **Release** 运行中重试。构建或上传失败时使用 **Re-run failed jobs**；最终检查发现附件或更新清单不完整时使用 **Re-run all jobs**，重新生成并验证产物。需要修改源码或配置时使用新版本号。Prepare Release 会拒绝再次修改已有标签的版本。

> README 始终指向正式版。版本徽章动态生成，`scripts/release.sh` 只在准备正式版时更新下载文件名。

### 3. 等待构建完成

1. 访问 GitHub Actions: `https://github.com/RustyPiano/ClipLeaf/actions`
2. 查看 "Release" workflow 运行状态
3. `preflight` 核对标签所指提交的分支 CI、版本、发布说明和上一个公开正式版的更新公钥。只有本仓库 `main` 或 `3.0` 的推送检查通过才继续。
4. `draft-release` 为该标签创建或复用唯一的草稿 Release。四个打包任务并行运行，只上传到草稿。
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
8. **检查 Beta channel**。工作流用默认分支的脚本读取发布标签中的配置，校验公开直链和更新签名。若版本更高，核对[测试版清单](https://github.com/RustyPiano/ClipLeaf/releases/download/beta-channel/latest.json)的版本和下载地址。
9. **检查官网下载**。测试版在 Beta channel 中检查镜像任务，正式版在 Homebrew tap 中检查。确认 Vercel 部署完成，再核对中英文下载区的版本和链接。配置和重试方法见[官网下载镜像](#官网下载镜像)。测试版跳过第 10 项。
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

## 官网下载镜像

GitHub Release 公开后，测试版由 `Beta channel` 更新清单，最新正式版由 `Homebrew tap` 校验。两条流程都在公开校验通过后调用 [Mirror downloads](workflows/mirror-downloads.yml)。推送代码、创建标签、生成草稿和更新 `beta-channel` 占位版本都不会触发镜像上传。旧版本不会覆盖新版本。

### 首次启用

1. 默认分支和发布分支都要包含 `beta-channel.yml`、`homebrew-tap.yml` 和 `mirror-downloads.yml`。校验和镜像脚本使用工作流对应的提交。手动补传时选择包含当前脚本的可信分支，输入已公开的标签。官网构建脚本放入官网仓库的 `main`。
2. 在 [Cloudflare R2 概览](https://dash.cloudflare.com/?to=/:account/r2/overview) → Account Details → API Tokens → Manage 选择账户级 R2 API 令牌。按 [R2 权限说明](https://developers.cloudflare.com/r2/api/tokens/) 将 **Object Read & Write** 仅授予 `clipleaf-beta-downloads` 桶，用于列举和上传对象。保存 S3 的 Access Key ID 和 Secret Access Key。无需管理存储桶、域名或缓存。
3. 在 `RustyPiano/ClipLeaf` → Settings → Secrets and variables → Actions 配置下表。使用仓库级配置，避免放进网站代码、构建日志或客户端。

| 位置 | 名称 | 值 |
| --- | --- | --- |
| [Variables](https://github.com/RustyPiano/ClipLeaf/settings/variables/actions) | `CLOUDFLARE_ACCOUNT_ID` | Cloudflare 的 32 位账户 ID |
| [Secrets](https://github.com/RustyPiano/ClipLeaf/settings/secrets/actions) | `R2_ACCESS_KEY_ID` | R2 的 Access Key ID |
| Secrets | `R2_SECRET_ACCESS_KEY` | R2 的 Secret Access Key |
| Secrets | `VERCEL_DEPLOY_HOOK` | 复用 Vercel 项目 `clipleaf-page` → Settings → Git → Deploy Hooks 中指向官网 `main` 的地址 |

镜像任务只用 GitHub 内置令牌的 `contents: read`。测试版清单仍用原有的 `contents: write`，Homebrew 独立更新。镜像无需 GitHub 个人令牌、Wrangler 登录或 Vercel 管理令牌。R2 密钥只传给同步步骤，Deploy Hook 只传给重建步骤。

### 校验和重试

- 同步脚本按标签下载两份 macOS DMG、所有已验签的更新包和 `latest.json`。大小和 SHA-256 必须与公开校验时相符。安装包按 `<标签>/<文件名>` 补齐，已有文件不覆盖。
- 从 `https://download.clipleaf.app` 逐一核验下载后，测试版更新 `updates/beta/latest.json`，正式版同时更新 `updates/stable/latest.json` 和测试版清单。若已有更新的版本则保留。更新清单不缓存，上传时核对已有对象的 ETag，避免并发写入覆盖新版本。
- 同步成功或失败后，工作流都会请求 Vercel 重建。同步失败会在 Actions 中标红。若缺少 Deploy Hook，工作流会发出警告，需在 Vercel 手动部署。请求成功仅表示已触发构建，部署结果以 Vercel 为准。
- 官网构建时核对四个镜像文件的响应头、大小和 SHA-256。全部通过才使用镜像并保留 GitHub 备用链接。任一文件校验失败或 GitHub 附件信息不可用时，四个主链接都指向 GitHub。
- 客户端优先从 GitHub 检查更新，失败时改查对应通道的镜像清单。安装包优先从官网镜像下载，遇到网络错误再从 GitHub 下载。两条路径都必须通过 Tauri 签名校验。
- 临时故障修复后，在对应 Actions 运行中重跑失败的作业。也可在 `Beta channel` 或 `Homebrew tap` 手动输入当前完整标签重跑。手动重跑整条流程也会检查并按需更新测试版清单或 Homebrew。若已有同名文件损坏，先核实并单独处理该对象。无需重新发布版本。

离线测试在客户端仓库使用 Python 3.11 以上和 minisign 运行 `python3 -B -m unittest discover -s scripts -p 'test_*.py' -v`，在官网仓库运行 `bun test website/scripts/downloads.test.ts`。两组测试均不需要云端密钥。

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
| `scripts/mirror_downloads.py` | 按标签校验公开安装包，指定 `--upload` 后补齐并核验 R2 镜像 |
| `.github/workflows/mirror-downloads.yml` | 供两个发布通道复用，先同步镜像再请求重建官网 |
| `scripts/push-release.sh`、`scripts/require-ci.sh` | 推送发布分支，核对指定提交的分支 CI，通过后推送标签 |
| `.github/workflows/prepare-release.yml` | 检查输入、同步版本、等待检查并推送标签（需 `RELEASE_PAT`） |
| `.github/workflows/ci.yml`              | push/PR 与 Release 共用的前端、发布脚本及 macOS/Linux/Windows Rust 检查           |
| `.github/workflows/release.yml`         | 核对分支 CI、发布输入和公钥，构建、签名并验证草稿产物 |
| `.github/workflows/beta-channel.yml`    | 校验已公开的测试版和正式版，仅向前更新测试版清单 |
| `.github/workflows/homebrew-tap.yml`    | Release 公开后更新 Homebrew tap 的版本号和 sha256                                  |
| `.github/workflows/release-cache.yml`   | 在 main 上预编译四个打包平台的 release 依赖，供标签构建恢复缓存                     |
