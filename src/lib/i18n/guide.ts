import { isLinux } from '$lib/utils/platform';
const zh = {
  enablePaste: '开启自动粘贴',
  copyOnly: '仅使用复制',
  shortcutFailed: '无法使用当前快捷键',
  changeShortcut: '更改快捷键',
  whatsNew: '新功能',
  features: [
    ['收藏排序', '打开「收藏」，清空搜索和筛选，上下拖动记录调整顺序。'],
    [
      '操作菜单',
      '右键点一条记录或点「…」，选择「文本转换」或「整理 JSON」等操作，预览结果后再粘贴。',
    ],
    [
      '搜索',
      '在搜索框输入多个词、拼音或首字母。右键点搜索结果，选「在历史中查看」，就能看到前后复制的内容。',
    ],
    ['拖出', '从列表把文字或图片拖到桌面或聊天窗口，就能存成文件或发送。'],
    ...(isLinux
      ? []
      : [['图中文字', '在搜索框输入图中的文字查找图片，也可以在预览图上拖动选字。']]),
    ['图片标注', '右键点图片，选「标注」，可以画箭头、遮盖隐私信息或裁剪图片。'],
    [
      '图片和文件',
      '右键点文字或图片，选「复制为文件」或「存储为文件」。较大的图片可以压缩，勾选多张图片可以拼接。',
    ],
    [
      '拆分粘贴',
      '右键点表格或多行文字，选「拆分粘贴」。按单元格、按行拆分，或依次划选片段，再逐项粘贴。',
    ],
    ['表格粘贴', '勾选多条文字，点「…」→「合并成表格」，选择粘贴为一行或一列。'],
    ['收藏模板', '在收藏的文字里写上 {{称呼}}。选中这条收藏按回车，填好称呼再按回车。'],
    ...(isLinux
      ? []
      : [['连续取用', '点搜索框旁的图钉，窗口会保持打开。接连点选需要的记录，再点一次图钉取消。']]),
    [
      '粘贴上一条',
      '在「设置 → 快捷键」里为「粘贴上一条」设置快捷键。按一次粘贴上一条，再按一次换回。',
    ],
    [
      '电脑同步',
      '在「设置 → 同步电脑」里点「添加电脑」，在另一台电脑上点「输入配对码」。两边都开启「同步收藏」即可合并收藏。',
    ],
    [
      '清理图片',
      '打开「设置 → 存储 → 清理图片」，按上次使用时间筛选，取消勾选要保留的图片。收藏不受影响。',
    ],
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
    [
      'Reorder favorites',
      'Open Favorites, clear the search and filters, then drag items up or down.',
    ],
    [
      'Item actions',
      'Right-click an item or click … to transform text or format JSON. Preview the result before pasting.',
    ],
    [
      'Search',
      'Enter several words, pinyin or initials in the search box. Right-click a result and choose Show in history to see what you copied before and after it.',
    ],
    [
      'Drag out',
      'Drag text or an image from the list to your desktop or a chat to save or send it as a file.',
    ],
    ...(isLinux
      ? []
      : [
          [
            'Text in images',
            'Type words from an image in the search box to find it, or drag across the preview to select text.',
          ],
        ]),
    [
      'Annotations',
      'Right-click an image and choose Annotate to draw arrows, cover private details or crop the image.',
    ],
    [
      'Images and files',
      'Right-click text or an image and choose Copy as file or Save as file. You can also compress larger images or select several images to stitch them together.',
    ],
    [
      'Split paste',
      'Right-click a table or multiline text and choose Split paste. Split by cell or line, or select passages in order, then paste one at a time.',
    ],
    [
      'Tables',
      'Select several text items and click … → Merge as table. Choose a row or a column before pasting.',
    ],
    [
      'Templates',
      'Write {{name}} in a text favorite. Select it and press Enter, fill in the name, then press Enter again.',
    ],
    ...(isLinux
      ? []
      : [
          [
            'Keep open',
            'Click the pin beside the search box to keep the window open while you use several items. Click it again to unpin.',
          ],
        ]),
    [
      'Paste previous item',
      'Assign a shortcut in Settings → Shortcuts. Press it once to paste the previous item and again to switch back.',
    ],
    [
      'Computer sync',
      'In Settings → Devices, click Add computer. Choose Enter pairing code on the other computer. Turn on Sync favorites on both to merge favorites.',
    ],
    [
      'Image cleanup',
      'Open Settings → Storage → Clean images. Filter by last use and uncheck images you want to keep. Favorites stay untouched.',
    ],
  ],
  allReleases: 'All release notes',
  gotIt: 'Got it',
};

export const guide = { 'zh-CN': zh, en };
