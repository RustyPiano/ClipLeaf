import { isLinux } from '$lib/utils/platform';
const zh = {
  enablePaste: '开启自动粘贴',
  copyOnly: '仅使用复制',
  shortcutFailed: '无法使用当前快捷键',
  changeShortcut: '更改快捷键',
  whatsNew: '新功能',
  features: [
    ['收藏排序', '在收藏夹上下拖动记录即可调整顺序。'],
    ['操作菜单', '右键一条记录或点「…」，可以转换文本、格式化 JSON，先看结果再粘贴。'],
    ['搜索', '在搜索框输入多个词、拼音或首字母，找到记录后可在菜单里选「在历史中查看」。'],
    ['拖出', '把一条记录拖到桌面或聊天窗口，就是一个文件。'],
    ...(isLinux ? [] : [['图中文字', '直接搜索图片里的文字，或在预览图上拖动选字。']]),
    ['图片标注', '选中图片后点「标注」，画箭头、遮盖或裁剪。'],
    ['图片和文件', '点「…」可压缩图片、复制为文件或存储为文件，多选图片可拼接。'],
    ['拆分粘贴', '选中表格或多行文字，点「拆分粘贴」，按行、单元格或划选顺序逐项粘贴。'],
    ['表格粘贴', '多选后点「更多操作」，把内容粘贴为一行或一列。'],
    ['收藏模板', '在收藏里写入 {{称呼}}，粘贴时在预览区填写。'],
    ...(isLinux
      ? []
      : [['连续取用', '在底栏齿轮菜单里选「保持窗口打开」，可以接连点选多条记录。']]),
    ['粘贴上一条', '在设置的「常规」里设置快捷键，在最近两条记录间切换。'],
    ['电脑同步', '在设置的「设备」里添加电脑，同步记录和收藏，文件在取用时接收。'],
    ['清理图片', '在设置的「存储」里按最近使用时间清理本机未收藏的图片。'],
  ],
  allReleases: '完整更新记录',
  gotIt: '知道了',
};

const en: typeof zh = {
  enablePaste: 'Enable auto-paste',
  copyOnly: 'Copy only',
  shortcutFailed: 'Shortcut unavailable',
  changeShortcut: 'Change shortcut',
  whatsNew: 'What’s new',
  features: [
    ['Reorder favorites', 'Drag favorites up or down to reorder them.'],
    [
      'Item actions',
      'Right-click a row or click … to transform text or format JSON and preview the result before pasting.',
    ],
    [
      'Search',
      'Search by multiple words, pinyin or initials, then choose Show in history to see nearby clips.',
    ],
    ['Drag out', 'Drag a row to the desktop or a chat to drop it as a file.'],
    ...(isLinux
      ? []
      : [
          [
            'Text in images',
            'Search for words in images or drag across the preview to select text.',
          ],
        ]),
    ['Annotations', 'Select an image and click Annotate to draw arrows, cover details or crop.'],
    [
      'Images and files',
      'Click … to compress an image or save a clip as a file, or select several images to stitch them together.',
    ],
    [
      'Split paste',
      'Select a table or several lines and click Split paste to paste lines, cells or selected passages in order.',
    ],
    ['Tables', 'Select several items and click More actions to paste a row or column.'],
    ['Templates', 'Add {{name}} to a favorite and fill it in from the preview when pasting.'],
    ...(isLinux
      ? []
      : [['Keep open', 'Choose Keep open from the gear menu to use several clips in succession.']]),
    ['Paste previous', 'Set a shortcut in General to switch between your last two clips.'],
    [
      'Computer sync',
      'Add a computer in Devices to sync clips and favorites and receive files on demand.',
    ],
    ['Image cleanup', 'Open Storage to remove local images outside Favorites by last use.'],
  ],
  allReleases: 'All release notes',
  gotIt: 'Got it',
};

export const guide = { 'zh-CN': zh, en };
