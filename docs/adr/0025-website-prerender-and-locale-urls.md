# 0025 产品页预渲染与语言网址

- 状态：已采纳

## 决定

- `bun run website:build` 分三步：构建浏览器端到 `website/dist/`；用 `--ssr` 把 `website/src/entry-server.ts` 构建到被忽略的 `website/dist-ssr/`；运行 `website/scripts/prerender.ts`，用 Svelte 的 `render` 生成中文 `/index.html` 和英文 `/en/index.html`。生产构建在浏览器端用 `hydrate` 接管预渲染的 DOM；开发服务器没有预渲染内容，用 `mount`。
- 页面语言只由网址决定：`/` 是中文，`/en/` 是英文，语言按钮是指向另一语言页的链接。页面不按浏览器语言切换内容，也不自动跳转。Googlebot 以 en-US 渲染页面，同一网址按浏览器语言换内容时中文内容不会被收录；按语言自动跳转也会让爬虫只看到一种语言。hreflang 的 `x-default` 指向 `/en/`。
- 服务端渲染时组件不能在顶层访问 `window` 或 `document`。依赖浏览器的初始值（操作系统、是否移动端、快捷键标签）在服务端按 Bun 的 `navigator` 得到默认结果，hydrate 时由 Svelte 换成对应分支和文字。
- `<head>` 中的 title、description、canonical、hreflang、Open Graph 和 JSON-LD（`SoftwareApplication`）由 `website/src/lib/seo.ts` 生成，标题和描述写在 `i18n.ts` 的 `metaTitle`、`metaDescription`。`website/public/` 下的 `robots.txt`、`sitemap.xml` 和 `llms.txt` 手写维护；`llms.txt` 不写版本号，功能变化时同步更新。
- `vercel.json` 设置 `trailingSlash: true`，`/en` 以 308 跳到 `/en/`，与 canonical 一致。
