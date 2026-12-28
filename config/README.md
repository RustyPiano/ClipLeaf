# 管理桌面端公告和功能开关

只在客户端仓库 `main` 分支维护 [v1.json](v1.json)。官网第一次部署转发规则后，修改 JSON 即可，无需重新发布客户端或构建官网。可以访问 `https://clipleaf.app/config/v1.json` 核对内容，GitHub 的缓存可能会延迟刷新。

客户端启动 30 秒后随自动更新检查获取配置，之后每 24 小时检查一次。关闭「设置 → 关于 → 自动检查更新」会停止后台请求。离线或配置无效时继续使用上次有效的配置。没有缓存时不显示公告，两个功能均可用。

## 为不同版本安排公告

示例中，20% 的 2.x 安装会在 QuickBar 收到 Beta 邀请，3.0 预发布版会在「关于」显示测试提示。发布配置前请修改时间，确保邀请生效时 Beta 已公开。建议至少提前一天提交，让在线客户端有时间获取配置。

```json
{
  "announcements": [
    {
      "id": "beta-3-invitation",
      "enabled": true,
      "versions": ">=2.10.5, <3.0.0",
      "platforms": ["macos", "windows", "linux"],
      "rollout": 20,
      "startsAt": "2027-02-01T00:00:00Z",
      "expiresAt": "2027-03-01T00:00:00Z",
      "title": { "zh-CN": "试用 ClipLeaf 3.0 测试版", "en": "Try ClipLeaf 3.0 Beta" },
      "action": "viewBeta"
    },
    {
      "id": "beta-3-sync",
      "enabled": true,
      "versions": ">=3.0.0-beta.2, <3.0.0",
      "rollout": 100,
      "expiresAt": "2027-03-01T00:00:00Z",
      "title": { "zh-CN": "欢迎试用电脑同步", "en": "Try syncing your computers" }
    }
  ],
  "features": { "phoneLink": true, "deviceSync": true }
}
```

- `viewBeta` 在 QuickBar 显示邀请，点击仅打开 ClipLeaf 的 GitHub Releases 页面。用户关闭后，同一 `id` 不再显示。调整文案或比例时保留原 `id`。
- 普通公告省略 `action`，只在「关于」显示。两种语言都要填，每种最多 120 个字符。
- 每个位置按数组顺序显示第一条符合条件的公告。关闭或到期后自动显示下一条。将 `enabled` 设为 `false` 撤下单条公告，将 `announcements` 设为 `[]` 撤下全部公告。
- `id` 用于记住关闭状态和汇总统计。每条公告选择不同的 ID，只用英文字母、数字、连字符和下划线，长度为 1 到 64 个字符。
- `startsAt` 和 `expiresAt` 用带时区的 RFC 3339 时间。到达开始时间时生效，到达结束时间时失效。可以分别省略，表示不限制开始或结束时间。
- `rollout` 为 0 到 100 的整数。客户端在本机随机分组并保存结果。把 20 改成 50 时，原来的 20% 仍在范围内。
- `versions` 使用 Rust semver 版本范围。预发布版需要显式指定。省略 `versions` 则包含所有支持配置的版本。省略 `platforms` 则包含全部桌面系统。

## 暂停功能

`features` 的两个开关独立于公告筛选，只影响支持这些功能的 3.0 客户端。`phoneLink` 控制手机互传，`deviceSync` 控制电脑同步。设为 `false` 后，客户端收到配置时断开相应连接。恢复为 `true` 后，已配对的电脑可以重新同步，手机需要重新扫码。开关不会更改用户偏好或更新渠道。

发布前，将待发布的 JSON 放到客户端 `3.0` 分支的 `config/v1.json`，在该分支的 `src-tauri` 目录运行 `cargo test remote_config::tests::published_config_parses -- --exact`。确认输出包含 `published_config_parses ... ok`，再将同一份 JSON 提交到 `main`。需要撤回时恢复上一份有效 JSON。
