## ClipLeaf v2.9.0

### 新功能

- 在预览里编辑文字后选择「粘贴一次」，原文和格式保留在历史里。关闭自动粘贴时可选「复制一次」。
- 多选后点击「连续粘贴」，每到一个输入框按一次 F8，按 Esc 结束。支持文字、图片和文件。
- 单条删除后 5 秒内可撤销。取消收藏的记录会回到最近历史顶部。
- 未收藏记录可设置为 24 小时、7 天或 30 天后自动清理，按最近一次复制或取用时间计算。默认不限时间。

### 改进与修复

- 恢复默认设置会保留历史数量上限。在搜索框中删除文字时，快捷键不会误删记录。
- 收藏搜索会先筛选收藏。导入收藏时，正文相同但标签、格式或清理前原文不同的条目可以分别保留。
- 密钥过滤会检查附带的 HTML。自动清理链接会跳过容易混淆的表格字段和代码，打开长链接时使用完整地址。
- 加快大容量历史的批量删除。修复清空后重新复制相同内容、分页期间删除记录及大图延迟写入的问题。

### New

- Edit a draft in the preview and choose Paste once or Copy once to keep the original text and formatting.
- Select multiple clips and choose Paste in order. Press F8 in each field to paste the next text, image, or file clip. Press Esc to stop.
- Undo a single deletion within five seconds. Removing a favorite moves it to the top of History.
- Optionally expire non-favorites 24 hours, 7 days, or 30 days after their last copy or use. Time-based cleanup is off by default.

### Improvements and fixes

- Resetting settings preserves your history limit. Text editing shortcuts in the search field no longer delete matching clips.
- Favorites are filtered before applying the search limit. Imports preserve distinct labels, formatting, and original links for clips with the same text.
- Secret filtering checks rich-text HTML. Automatic link cleanup skips ambiguous fields and code. Long links open using the full address.
- Faster batch deletion in large histories. Fixed repeated copies after clearing history, pagination during deletion, and late image writes after clearing.
