# 0033 图片标注编辑器

QuickBar 保留列表和选择，编辑时暂停列表交互。EditorShell 负责铺满窗口、工具栏、Esc 和两种取用方式。文字输入先处理组字和换行。每次拖动或文字编辑完成后记一次撤销记录，视图变化不记入撤销记录。

标注只保存在本机。get_annotation 返回原图 data URL 和可空的 document。AnnotationDocument 只含 shapes 和 crop。坐标以原图左上角为原点，单位为像素。crop 为 null 或矩形。矩形和遮盖分别用 type 为 rect 和 mask 的图形，范围在 rect 字段。两处矩形都用 x、y、width、height，裁剪和遮盖向外取整，右边和下边不含端点。后端据此剔除裁剪框外和遮盖内的图片文字。箭头和画笔存 points，文字存 at 和 text，颜色存 color。

线宽取 max(1, round(原图长边 / 240))，字号取 max(8, round(原图长边 / 40))，行高为字号的 1.25 倍。长边 480 和 3840 的截图缩到 480 像素时，线宽均为 2 像素，字号均为 12 像素。裁剪和视图缩放不改变原图上的笔迹。

预览和导出共用 Canvas 2D 绘制函数。预览按窗口大小逐帧合并重绘，调整点与选框单独绘制。导出直接在裁剪尺寸的画布上按原分辨率绘制，遮盖填充不透明实色。save_annotation 的 clip-id 请求头指定记录，二进制正文依次为 4 字节大端 JSON 字节数、UTF-8 JSON、PNG。无图形且无裁剪时调用 remove_annotation。列表用 ClipItem.hasAnnotation 标记有标注的图片。

退出、失焦和取用都等待保存，失败保留编辑内容。保存期间窗口收起时取消待执行的取用。保存成功后更新缩略图并清除旧详情，取用仍按记录编号走 paste_clip。
