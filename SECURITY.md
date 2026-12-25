# Security

## Supported versions

Security fixes go into the latest stable release and the current beta. Please update before reporting.

## Report a vulnerability

Report it privately through [GitHub security advisories](https://github.com/RustyPiano/ClipLeaf/security/advisories/new). Please don’t open a public issue.

Include the ClipLeaf version, your system version, the steps to reproduce, and what an attacker could do. Leave out real clipboard contents.

## Verify a download

From 3.0, installers carry a build provenance record that shows they were built from this repository. With [GitHub CLI](https://cli.github.com/):

```bash
gh attestation verify <installer> --repo RustyPiano/ClipLeaf
```

---

# 安全

## 支持的版本

安全修复会进入最新正式版和当前测试版。反馈前请先更新。

## 反馈漏洞

请通过 [GitHub 安全公告](https://github.com/RustyPiano/ClipLeaf/security/advisories/new)私下提交，不要公开提 issue。

请写明 ClipLeaf 版本、系统版本、复现步骤和可能造成的影响，不要附上真实的剪贴板内容。

## 核对安装包

从 3.0 开始，安装包带有构建来源证明，可以确认它由本仓库构建。使用 [GitHub CLI](https://cli.github.com/) 核对：

```bash
gh attestation verify <安装包> --repo RustyPiano/ClipLeaf
```
