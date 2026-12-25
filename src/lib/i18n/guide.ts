import { isLinux } from '$lib/utils/platform';

export type FeatureId = 'phone' | 'sync' | 'image' | 'split' | 'previous';
type Feature = { id: FeatureId; title: string; description: string; action?: string };

const zh = {
  enablePaste: '开启自动粘贴',
  copyOnly: '仅使用复制',
  shortcutFailed: '无法使用当前快捷键',
  changeShortcut: '更改快捷键',
  whatsNew: '新功能',
  usageStats:
    'ClipLeaf 现在每天发送一次应用版本、系统类型和是否首次使用，用于统计用户数。可在「关于」里关闭「发送使用统计」。',
  whatsNewTitle: 'ClipLeaf 3.0 新功能',
  features: [
    {
      id: 'phone',
      title: '连接手机',
      description: '手机扫个码，就能和电脑互传文字、图片和文件，手机上不用装应用。',
      action: '显示二维码',
    },
    {
      id: 'sync',
      title: '同步电脑',
      description: '在一台电脑上复制，到另一台电脑上直接粘贴。历史和收藏也能同步。',
      action: '设置同步',
    },
    {
      id: 'image',
      title: isLinux ? '图片标注' : '图中文字与标注',
      description: isLinux
        ? '在图片上画箭头、写字，遮住隐私信息，再粘贴出去。'
        : '拖选图中文字就能复制，也能搜到。还能画箭头、遮住隐私信息。',
      action: '查看图片',
    },
    {
      id: 'split',
      title: '拆分粘贴',
      description: '右键点表格或多行文字，选「拆分粘贴」，按格或按行依次粘贴。',
    },
    {
      id: 'previous',
      title: '粘贴上一条',
      description: '设个快捷键，不打开窗口也能粘贴上一条。再按一次，换回原来那条。',
      action: '设置快捷键',
    },
  ] as Feature[],
  historyLimit: '现在最多保留 {n} 条历史',
  raiseLimit: '改为 {n} 条',
  limitRaised: '已改为 {n} 条',
  allReleases: '完整更新记录',
  gotIt: '知道了',
};

const en: typeof zh = {
  enablePaste: 'Enable auto-paste',
  copyOnly: 'Copy only',
  shortcutFailed: 'Shortcut unavailable',
  changeShortcut: 'Change shortcut',
  whatsNew: 'What’s new',
  usageStats:
    'ClipLeaf now sends the app version, system type, and whether it’s a first use once a day to count users. You can turn off “Share usage statistics” in About.',
  whatsNewTitle: 'What’s new in ClipLeaf 3.0',
  features: [
    {
      id: 'phone',
      title: 'Connect phone',
      description:
        'Scan a code to send text, images, and files between your phone and computer. No phone app needed.',
      action: 'Show QR code',
    },
    {
      id: 'sync',
      title: 'Sync computers',
      description: 'Copy on one computer and paste on another. History and favorites can sync too.',
      action: 'Set up sync',
    },
    {
      id: 'image',
      title: isLinux ? 'Image annotations' : 'Image text and annotations',
      description: isLinux
        ? 'Add arrows and text to an image, or cover private details, before you paste it.'
        : 'Drag across text in an image to copy it, or find it with search. You can also add arrows and cover private details.',
      action: 'View images',
    },
    {
      id: 'split',
      title: 'Split paste',
      description:
        'Right-click a table or several lines of text and choose Split paste to paste one cell or line at a time.',
    },
    {
      id: 'previous',
      title: 'Paste previous item',
      description:
        'Set a shortcut to paste the previous item without opening ClipLeaf. Press it again to switch back.',
      action: 'Set shortcut',
    },
  ],
  historyLimit: 'ClipLeaf keeps up to {n} history item{n:s}',
  raiseLimit: 'Change to {n}',
  limitRaised: 'Changed to {n}',
  allReleases: 'All release notes',
  gotIt: 'Got it',
};

export const guide = { 'zh-CN': zh, en };
