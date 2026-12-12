export type Locale = 'zh' | 'en';
export type OsKind = 'mac-arm' | 'mac-x64' | 'win' | 'linux';
export type ClipCategory = 'all' | 'text' | 'image' | 'file' | 'link';
export type SandboxClipKind = 'color' | 'text' | 'image' | 'file' | 'link';
export type PlainModeId = 'global' | 'quickbar' | 'alt';

export interface SandboxClip {
  id: string;
  kind: SandboxClipKind;
  title: string;
  preview: string;
  content: string;
  sourceApp: string;
  timestamp: string;
  favorite: boolean;
  richHtml?: boolean;
  colorHex?: string;
  colorRgb?: string;
  colorHsl?: string;
  imageMeta?: { width: number; height: number; size: string };
  files?: string[];
  url?: string;
}

export const RELEASE_VERSION = __RELEASE_VERSION__;
export const RELEASE_TAG = `v${RELEASE_VERSION}`;
export const SITE_URL = 'https://clipleaf.app';
export const REPO_URL = 'https://github.com/RustyPiano/ClipLeaf';
export const RELEASES_URL = 'https://github.com/RustyPiano/ClipLeaf/releases/latest';
const RELEASE_DOWNLOAD_BASE = `${REPO_URL}/releases/download/${RELEASE_TAG}`;

export const DOWNLOADS: Record<
  OsKind,
  { file: string; url: string; labelZh: string; labelEn: string; metaZh: string; metaEn: string }
> = {
  'mac-arm': {
    file: `ClipLeaf_${RELEASE_VERSION}_aarch64.dmg`,
    url: `${RELEASE_DOWNLOAD_BASE}/ClipLeaf_${RELEASE_VERSION}_aarch64.dmg`,
    labelZh: 'macOS · Apple Silicon',
    labelEn: 'macOS · Apple Silicon',
    metaZh: 'M 系列芯片 · macOS 13.3+',
    metaEn: 'Apple M-series · macOS 13.3+',
  },
  'mac-x64': {
    file: `ClipLeaf_${RELEASE_VERSION}_x64.dmg`,
    url: `${RELEASE_DOWNLOAD_BASE}/ClipLeaf_${RELEASE_VERSION}_x64.dmg`,
    labelZh: 'macOS · Intel',
    labelEn: 'macOS · Intel',
    metaZh: 'x86_64 · macOS 13.3+',
    metaEn: 'Intel Mac · macOS 13.3+',
  },
  win: {
    file: `ClipLeaf_${RELEASE_VERSION}_x64_en-US.msi`,
    url: `${RELEASE_DOWNLOAD_BASE}/ClipLeaf_${RELEASE_VERSION}_x64_en-US.msi`,
    labelZh: 'Windows · 64-bit',
    labelEn: 'Windows · 64-bit',
    metaZh: 'Windows 10 / 11 · MSI',
    metaEn: 'Windows 10 / 11 · MSI',
  },
  linux: {
    file: `ClipLeaf_${RELEASE_VERSION}_amd64.AppImage`,
    url: `${RELEASE_DOWNLOAD_BASE}/ClipLeaf_${RELEASE_VERSION}_amd64.AppImage`,
    labelZh: 'Linux · AppImage',
    labelEn: 'Linux · AppImage',
    metaZh: 'x86_64 · X11 / XWayland',
    metaEn: 'x86_64 · X11 / XWayland',
  },
};

export function detectMobile(): boolean {
  const ua = navigator.userAgent.toLowerCase();
  if (/iphone|ipad|ipod|android|mobile/.test(ua)) return true;
  return ua.includes('macintosh') && navigator.maxTouchPoints > 1;
}

export function isApplePlatform(): boolean {
  return /macintosh|mac os x|iphone|ipad/.test(navigator.userAgent.toLowerCase());
}

export function detectOs(): OsKind | null {
  if (detectMobile()) return null;
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes('macintosh')) return 'mac-arm';
  if (ua.includes('windows nt')) return 'win';
  if (ua.includes('linux') && (ua.includes('x86_64') || ua.includes('amd64'))) return 'linux';
  return null;
}

export async function detectMacArchitecture(): Promise<'mac-arm' | 'mac-x64'> {
  if (!navigator.userAgentData) return 'mac-arm';
  const { architecture } = await navigator.userAgentData.getHighEntropyValues(['architecture']);
  return architecture === 'x86' ? 'mac-x64' : 'mac-arm';
}

export function splitPhrases(text: string): string[] {
  return text.match(/[^，、。：；！？]+[，、。：；！？]*/g) ?? [text];
}

export function createInitialClips(locale: Locale): SandboxClip[] {
  if (locale === 'en') {
    return [
      {
        id: 'c1',
        kind: 'color',
        title: '#9F3C5C',
        preview: 'Pink theme color',
        content: '#9F3C5C',
        sourceApp: 'Figma',
        timestamp: 'Now',
        favorite: true,
        colorHex: '#9F3C5C',
        colorRgb: 'rgb(159, 60, 92)',
        colorHsl: 'hsl(341, 45%, 43%)',
      },
      {
        id: 'c2',
        kind: 'text',
        title: 'Team meeting agenda',
        preview: 'Friday, 10:00 · Review the draft and assign follow-ups.',
        content: 'Friday, 10:00\nReview the draft\nAssign follow-ups',
        sourceApp: 'Notes',
        timestamp: '2m',
        favorite: true,
        richHtml: true,
      },
      {
        id: 'c3',
        kind: 'image',
        title: 'clipleaf-mark.png',
        preview: '1024 × 1024 · Transparent PNG · 184 KB',
        content: 'clipleaf-mark.png',
        sourceApp: 'Preview',
        timestamp: '9m',
        favorite: false,
        imageMeta: { width: 1024, height: 1024, size: '184 KB' },
      },
      {
        id: 'c4',
        kind: 'text',
        title: 'Release note prompt',
        preview: 'Summarize the git diff into crisp user-facing highlights.',
        content:
          'Summarize the git diff into 3–5 crisp user-facing highlights.\nStay factual, avoid hype, and list breaking changes first.',
        sourceApp: 'Notes',
        timestamp: '18m',
        favorite: true,
      },
      {
        id: 'c5',
        kind: 'link',
        title: 'https://clipleaf.app',
        preview: 'Local-first clipboard manager · Custom local storage directory',
        content: 'https://clipleaf.app',
        sourceApp: 'Arc',
        timestamp: '42m',
        favorite: false,
        url: 'https://clipleaf.app',
      },
      {
        id: 'c6',
        kind: 'file',
        title: '3 files · brand-kit/',
        preview: 'clipleaf-mark.svg, type-scale.pdf, deck.key',
        content: '/Users/alex/Design/clipleaf-mark.svg',
        sourceApp: 'Finder',
        timestamp: '1h',
        favorite: false,
        files: [
          '/Users/alex/Design/clipleaf-mark.svg',
          '/Users/alex/Design/type-scale.pdf',
          '/Users/alex/Design/deck.key',
        ],
      },
    ];
  }

  return [
    {
      id: 'c1',
      kind: 'color',
      title: '#9F3C5C',
      preview: '粉色主题主色',
      content: '#9F3C5C',
      sourceApp: 'Figma',
      timestamp: '刚刚',
      favorite: true,
      colorHex: '#9F3C5C',
      colorRgb: 'rgb(159, 60, 92)',
      colorHsl: 'hsl(341, 45%, 43%)',
    },
    {
      id: 'c2',
      kind: 'text',
      title: '周会安排',
      preview: '周五上午十点，讨论初稿，确定下周分工。',
      content: '周五上午十点\n讨论初稿\n确定下周分工',
      sourceApp: '备忘录',
      timestamp: '2 分钟',
      favorite: true,
      richHtml: true,
    },
    {
      id: 'c3',
      kind: 'image',
      title: 'clipleaf-mark.png',
      preview: '1024 × 1024 · 透明通道 PNG · 184 KB',
      content: 'clipleaf-mark.png',
      sourceApp: '预览',
      timestamp: '9 分钟',
      favorite: false,
      imageMeta: { width: 1024, height: 1024, size: '184 KB' },
    },
    {
      id: 'c4',
      kind: 'text',
      title: '发版日志 Prompt',
      preview: '把下面的 git diff 整理成克制、准确的更新说明。',
      content:
        '请把下面的 git diff 整理成 3–5 条面向用户的更新说明：\n1. 先写可感知的体验变化\n2. 保持克制简洁\n3. 破坏性变更置顶',
      sourceApp: '备忘录',
      timestamp: '18 分钟',
      favorite: true,
    },
    {
      id: 'c5',
      kind: 'link',
      title: 'https://clipleaf.app',
      preview: '本地优先跨平台剪贴板 · 支持自定义本机存储目录',
      content: 'https://clipleaf.app',
      sourceApp: 'Safari',
      timestamp: '42 分钟',
      favorite: false,
      url: 'https://clipleaf.app',
    },
    {
      id: 'c6',
      kind: 'file',
      title: '3 个文件 · 品牌交付包',
      preview: 'clipleaf-mark.svg, 字体规范.pdf, 演示稿.key',
      content: '/Users/rustypiano/Design/clipleaf-mark.svg',
      sourceApp: '访达',
      timestamp: '1 小时',
      favorite: false,
      files: [
        '/Users/rustypiano/Design/clipleaf-mark.svg',
        '/Users/rustypiano/Design/字体规范.pdf',
        '/Users/rustypiano/Design/演示稿.key',
      ],
    },
  ];
}

export const COPY = {
  zh: {
    metaTitle: 'ClipLeaf：免费开源的剪贴板管理工具（macOS / Windows / Linux）',
    metaDescription:
      'ClipLeaf 是免费开源的剪贴板管理工具，支持 macOS、Windows 和 Linux。按关键词查找复制过的内容，可将纯文本粘贴到 Word 或 PPT，数据只存在本机。',
    ogImageAlt: 'ClipLeaf 应用图标',
    navDownload: '下载',
    watchDemo: '看演示',
    demoTitle: 'ClipLeaf 功能演示',
    film: '宣传片',
    fullDemo: '完整演示',
    themePaper: '浅色',
    themeInk: '深色',
    themePetal: '粉色',
    heroTitle: '轻量的本地剪贴板管理工具',
    heroSub: '随时找回复制过的内容，支持纯文本粘贴与收藏。免费开源，数据仅保存在本机。',
    downloadFor: '下载',
    chooseInstaller: '选择平台安装包',
    allPlatforms: '全部平台',
    macGuideTrigger: 'macOS 首次打开指引',
    macIntelLink: 'Intel 芯片版',
    macArmLink: 'Apple 芯片版',
    mobileCopyLink: '复制下载链接',
    mobileNote: 'ClipLeaf 是电脑端应用，支持 macOS、Windows 和 Linux。',
    mobileLinkCopied: '已复制链接，在电脑上打开即可下载。',
    mobileLinkFailed: (url: string) => `无法写入剪贴板，请手动复制：${url}`,
    sandboxShortcutTip: (keys: string) => `点击聚焦搜索（或按 ${keys}）`,
    sandboxCoach: '复制本页任意文字，都会收进这里',
    sandboxCopyVerb: '复制',
    sandboxDockTry: '复制本页任意文字试试',
    sandboxDockCount: (count: number) => `已收进 ${count} 条`,
    sandboxDockView: '查看',
    sandboxDockClose: '关闭',
    sandboxNow: '刚刚',
    sandboxCharCount: (count: number) => `${count} 个字符`,
    sandboxSearchPlaceholder: '搜索历史记录，或按 ↑ ↓ 切换…',
    sandboxTabHistory: '历史',
    sandboxTabFavorites: '收藏',
    sandboxCatAll: '全部',
    sandboxCatText: '文本',
    sandboxCatImage: '图片',
    sandboxCatFile: '文件',
    sandboxCatLink: '链接',
    sandboxEmpty: '无匹配记录',
    sandboxPastePlain: '纯文本',
    sandboxPasteDefault: '粘贴',
    sandboxEditInline: '编辑',
    sandboxSaveEdit: '保存',
    sandboxCopyLink: '复制',
    sandboxCopiedToast: (label: string) => `已复制 ${label}`,
    sandboxCopyFailedToast: (value: string) => `浏览器未允许写入剪贴板，请手动复制：${value}`,
    sandboxRevealToast: (name: string) => `模拟定位文件：${name}`,
    sandboxPastedToast: (title: string, plain: boolean) =>
      plain ? `模拟纯文本粘贴：${title}` : `模拟粘贴：${title}`,
    sandboxSavedToast: '已保存修改',
    plainPaste: {
      heading: '粘进 Word 和 PPT，不再带进一堆乱格式。',
      dragHint: '拖动滑块，对比普通粘贴与纯文本粘贴',
      tabPpt: 'PPT 幻灯片',
      tabWord: 'Word 文档',
      labelMessy: '普通粘贴',
      labelPlain: 'ClipLeaf 纯文本',
      pptHeader: 'Q4 产品复盘',
      pptTitle: '在本机搜索剪贴板历史',
      pptMetric: '支持的桌面平台',
      wordDocName: '项目方案_v3.docx',
      wordHeading: '2.1 离线使用',
      wordBeforeText: '出差前可以先复制好行程、地址和订单号。',
      wordAfterText: '整份文档的字号、行距与字色保持原样，无需再逐行清除格式。',
      sampleParagraph:
        '即使没有网络，你也可以在 ClipLeaf 中按关键词找回之前复制的地址。',
      messyLead: '即使没有网络，',
      messyMid: '你也可以在 ',
      messyLink: 'ClipLeaf',
      messyTail: ' 中按关键词找回之前复制的地址。',
      modes: [
        {
          id: 'global' as PlainModeId,
          title: '全局纯文本',
          badge: '⌘V / Ctrl+V',
          desc: '复制时自动清除网页底色、字号和超链接，直接按系统粘贴也是干净的纯文本。',
        },
        {
          id: 'quickbar' as PlainModeId,
          title: 'QuickBar 去格式',
          badge: 'Enter',
          desc: '剪贴板保留原格式，从悬浮窗选中粘贴时自动转为纯文本。',
        },
        {
          id: 'alt' as PlainModeId,
          title: '单次临时切换',
          badge: '⌥Enter',
          desc: '平时保留原格式，需要纯文本时按 ⌥Enter 临时去格式粘贴一次。',
        },
      ],
    },
    craftHeading: '随手唤出，用完即走。',
    craftItems: [
      {
        title: '按关键词搜索历史记录',
        body: '输入关键词即可高亮匹配。切换到图片、文件或链接分类时，会沿用当前关键词重新搜索。在 macOS 上用回车选字也不会触发粘贴。',
      },
      {
        title: '预览图片、颜色和文件',
        body: '复制色号自动识别，点击色块即可复制 HEX / RGB / HSL；透明 PNG 棋盘格高清预览，本地文件直达所在目录。链接可以直接打开，也能显示成二维码用手机扫；图片里的二维码会识别成文字。',
      },
      {
        title: '收藏、编辑与合并粘贴',
        body: '把常用提示词、命令和回复存为收藏。在预览栏改好文字后选「粘贴一次」，原文保持不变。多选后按回车可合并粘贴。',
      },
    ],
    detailGridItems: [
      {
        title: '回车直粘原窗口',
        body: '选中按 Enter 自动切回刚才的窗口光标处完成粘贴，支持在 macOS 全屏应用空间直接唤出，也可切换为仅复制模式。',
      },
      {
        title: '直接新建收藏片段',
        body: '不必先复制再收藏，支持直接在收藏夹新建常用 Prompt 与文本模板、自定义备注标题，并按最近使用或收藏时间排序。',
      },
      {
        title: '来源识别与自动去重',
        body: '在 Mac 上可以查看内容来自哪个应用。再次复制相同内容时，原记录会移到列表顶部。',
      },
      {
        title: '批量多选与面板伸缩',
        body: '按住 ⇧ 点击可连续多选，按住 ⌘ 点击可跳选。填写表单时选「连续粘贴」，每按一次 F8 粘贴一条，按 Esc 结束。',
      },
      {
        title: '从菜单栏快速复制',
        body: '常驻顶部菜单栏与系统托盘，不想按快捷键时，点开托盘菜单即可直接复制最近的剪贴板记录与常用收藏。',
      },
      {
        title: '轻量运行',
        body: 'Mac 安装包约 6 MB，Windows MSI 约 4 MB。平时安静待在托盘，需要时按快捷键叫出来。',
      },
    ],
    privacyHeading: '免登录，数据只存在你电脑里。',
    privacyLead:
      '断网也能记下新复制的内容，搜到以前的记录。',
    privacyFacts: [
      {
        title: '自定义存储位置',
        body: '可更改存储目录、导出收藏，让未收藏记录在 24 小时、7 天或 30 天后自动清理。单条删除后 5 秒内可撤销。',
      },
      {
        title: '敏感内容与指定应用过滤',
        body: '默认跳过应用标记为敏感的内容，并过滤常见格式的私钥和 API 令牌。Mac 用户还可以指定要忽略的应用。',
      },
      {
        title: '去掉照片位置信息',
        body: '复制手机拍的照片时，可以先去掉拍摄地点和相机信息再发出去，原图保持不变。',
      },
      {
        title: '清理链接跟踪参数',
        body: '开启后，复制的链接会去掉来源、分享者等跟踪参数，只留下打开页面需要的部分。',
      },
    ],
    themesHeading: '三种外观主题',
    themeCards: [
      { id: 'paper' as const, name: '浅色' },
      { id: 'ink' as const, name: '深色' },
      { id: 'petal' as const, name: '粉色' },
    ],
    downloadHeading: '免费下载',
    downloadNote: `当前版本 v${RELEASE_VERSION} · MIT 开源协议 · 支持应用内自动更新`,
    downloadGuideBtn: 'macOS 首次打开指引',
    copyBrewCommand: '复制 macOS Homebrew 安装命令',
    copyCommand: '复制命令',
    commandCopied: '已复制',
    copyCommandManually: '请选中命令，手动复制。',
    wingetStatus: 'WinGet 提交审核中',
    dialogTitle: 'macOS 首次打开与自动粘贴指引',
    dialogIntro: 'macOS 版本使用自签名证书，尚未通过 Apple 公证。',
    dialogDownloadStarted: '安装包已开始下载。打开 DMG，将 ClipLeaf 拖入「应用程序」。',
    dialogStep1Title: '1. 解除 Gatekeeper 拦截（仅首次）',
    dialogStep1Body:
      '先尝试打开 ClipLeaf。如果系统拦截，请前往「系统设置 → 隐私与安全性」，点击「仍要打开」。',
    dialogStep2Title: '2. 开启辅助功能权限（用于自动粘贴）',
    dialogStep2Body:
      '前往「系统设置 → 隐私与安全性 → 辅助功能」，勾选应用即可回车自动粘回原窗口（未授权时仍可正常复制，手动 ⌘V 粘贴）。',
    dialogClose: '知道了',
    footerReleases: 'Releases',
    footerIssues: 'Issues',
  },
  en: {
    metaTitle: 'ClipLeaf — Free, open-source clipboard manager for Mac, Windows & Linux',
    metaDescription:
      'ClipLeaf is a free, open-source clipboard manager for macOS, Windows and Linux. Search your clipboard history, paste clean text into Word and slides, and keep your history on your own computer.',
    ogImageAlt: 'ClipLeaf app icon',
    navDownload: 'Download',
    watchDemo: 'Watch the demo',
    demoTitle: 'ClipLeaf in action',
    film: 'Overview',
    fullDemo: 'Full demo',
    themePaper: 'Light',
    themeInk: 'Dark',
    themePetal: 'Pink',
    heroTitle: 'A lightweight local clipboard manager',
    heroSub: 'Find what you copied, paste as plain text, and save favorites. Free and open source. Your history stays on your computer.',
    downloadFor: 'Download for',
    chooseInstaller: 'Choose your installer',
    allPlatforms: 'All platforms',
    macGuideTrigger: 'macOS first-launch guide',
    macIntelLink: 'Intel version',
    macArmLink: 'Apple silicon version',
    mobileCopyLink: 'Copy download link',
    mobileNote: 'ClipLeaf is a desktop app for macOS, Windows and Linux.',
    mobileLinkCopied: 'Link copied. Open it on your computer to download.',
    mobileLinkFailed: (url: string) => `Clipboard access blocked — please copy manually: ${url}`,
    sandboxShortcutTip: (keys: string) => `Focus search (or press ${keys})`,
    sandboxCoach: 'Copy any text on this page. It lands here.',
    sandboxCopyVerb: 'Copy',
    sandboxDockTry: 'Try copying any text here',
    sandboxDockCount: (count: number) => `${count} new clip${count === 1 ? '' : 's'}`,
    sandboxDockView: 'View',
    sandboxDockClose: 'Close',
    sandboxNow: 'Now',
    sandboxCharCount: (count: number) => `${count} characters`,
    sandboxSearchPlaceholder: 'Search history, or use ↑ ↓…',
    sandboxTabHistory: 'History',
    sandboxTabFavorites: 'Favorites',
    sandboxCatAll: 'All',
    sandboxCatText: 'Text',
    sandboxCatImage: 'Images',
    sandboxCatFile: 'Files',
    sandboxCatLink: 'Links',
    sandboxEmpty: 'No matching clips',
    sandboxPastePlain: 'Plain',
    sandboxPasteDefault: 'Paste',
    sandboxEditInline: 'Edit',
    sandboxSaveEdit: 'Save',
    sandboxCopyLink: 'Copy',
    sandboxCopiedToast: (label: string) => `Copied ${label}`,
    sandboxCopyFailedToast: (value: string) =>
      `Clipboard access blocked — please copy manually: ${value}`,
    sandboxRevealToast: (name: string) => `Demo: reveal ${name} in its folder`,
    sandboxPastedToast: (title: string, plain: boolean) =>
      plain ? `Demo: paste ${title} as plain text` : `Demo: paste ${title}`,
    sandboxSavedToast: 'Saved changes',
    plainPaste: {
      heading: 'Paste into docs and slides without ruining your layout.',
      dragHint: 'Drag the handle to compare standard paste vs. plain paste',
      tabPpt: 'PowerPoint',
      tabWord: 'Word',
      labelMessy: 'Standard Paste',
      labelPlain: 'ClipLeaf Plain',
      pptHeader: 'Q4 Product Review',
      pptTitle: 'Searching clipboard history locally',
      pptMetric: 'Supported desktop platforms',
      wordDocName: 'Proposal_v3.docx',
      wordHeading: '2.1 Working Offline',
      wordBeforeText:
        'Before you travel, copy your itinerary, addresses, and booking references.',
      wordAfterText:
        'Your document font, color, and spacing stay untouched — no manual reformatting required.',
      sampleParagraph:
        'Even offline, you can use ClipLeaf to find an address you copied earlier.',
      messyLead: 'Even offline,',
      messyMid: ' you can use ',
      messyLink: 'ClipLeaf',
      messyTail: ' to find an address you copied earlier.',
      modes: [
        {
          id: 'global' as PlainModeId,
          title: 'Global Plain Text',
          badge: '⌘V / Ctrl+V',
          desc: 'Strips web styling immediately on copy so even a regular system paste stays clean.',
        },
        {
          id: 'quickbar' as PlainModeId,
          title: 'QuickBar Plain Paste',
          badge: 'Enter',
          desc: 'Keep rich formatting on the clipboard and strip styles automatically when pasting from QuickBar.',
        },
        {
          id: 'alt' as PlainModeId,
          title: 'One-Time Toggle',
          badge: '⌥Enter',
          desc: 'Keep formatting by default and press ⌥Enter whenever you need a single plain-text paste.',
        },
      ],
    },
    craftHeading: 'Fast to summon. Effortless to use.',
    craftItems: [
      {
        title: 'Search history by keyword',
        body: 'Matching words are highlighted as you type. Switch to Images, Files, or Links to search that category with the same keywords. On macOS, pressing Enter to choose an input method candidate keeps the search open.',
      },
      {
        title: 'Preview images, colors, and files',
        body: 'Auto-detects copied color codes (click any swatch to copy HEX / RGB / HSL), previews transparent PNGs on a crisp checkerboard, and reveals local files in Finder. Open links or show them as a QR code for your phone, and read QR codes found in images.',
      },
      {
        title: 'Save favorites, edit text, and paste multiple clips',
        body: 'Save prompts and replies as favorites. Edit a draft and choose “Paste once” to keep the original. Select multiple clips and press Enter to merge them.',
      },
    ],
    detailGridItems: [
      {
        title: 'Auto-paste back to your active window',
        body: 'Press Enter to restore focus and paste directly where your cursor was — even over macOS fullscreen Spaces — or switch to copy-only mode.',
      },
      {
        title: 'Create snippets from scratch',
        body: 'No need to copy first. Create reusable prompts and templates directly in Favorites, add custom labels, and sort by recently used.',
      },
      {
        title: 'See the source app and keep one copy',
        body: 'Shows which app each clip came from with native app icons on macOS. Re-copying identical content bumps the existing item instead of cluttering history.',
      },
      {
        title: 'Batch selection & flexible layout',
        body: 'Shift-click a range or Cmd-click individual clips. Choose “Paste in order” and press F8 for each field. Press Esc to stop.',
      },
      {
        title: 'Copy from the menu bar or system tray',
        body: 'Lives quietly in your menu bar or system tray so you can grab recent clips and favorite snippets with a single click.',
      },
      {
        title: 'Small install size',
        body: 'About 6 MB on Mac and 4 MB for the Windows MSI. ClipLeaf waits in your tray until you need it.',
      },
    ],
    privacyHeading: 'Offline by design. No account required.',
    privacyLead:
      'You can keep copying, searching, and pasting even when you’re offline.',
    privacyFacts: [
      {
        title: 'Choose your storage folder',
        body: 'Choose a folder, export favorites, or expire other clips after 24 hours, 7 days, or 30 days. Undo a single deletion within five seconds.',
      },
      {
        title: 'Password manager & app filtering',
        body: 'The default filters skip clips marked confidential and text matching known private-key or token patterns. On macOS you can also exclude specific apps.',
      },
      {
        title: 'Remove photo location',
        body: 'Copy photos without their location and camera details before you share them. The originals stay unchanged.',
      },
      {
        title: 'Clean tracking links',
        body: 'Turn it on to strip tracking parameters such as source and sharer IDs from copied links, keeping only what the page needs.',
      },
    ],
    themesHeading: 'Three themes',
    themeCards: [
      { id: 'paper' as const, name: 'Light' },
      { id: 'ink' as const, name: 'Dark' },
      { id: 'petal' as const, name: 'Pink' },
    ],
    downloadHeading: 'Free download',
    downloadNote: `Version v${RELEASE_VERSION} · MIT License · Built-in auto-updates`,
    downloadGuideBtn: 'macOS first-launch guide',
    copyBrewCommand: 'Copy macOS Homebrew install command',
    copyCommand: 'Copy command',
    commandCopied: 'Copied',
    copyCommandManually: 'Select the command and copy it manually.',
    wingetStatus: 'WinGet submission under review',
    dialogTitle: 'macOS First Launch & Auto-Paste Setup',
    dialogIntro: 'The Mac build is self-signed and has not been notarized by Apple.',
    dialogDownloadStarted:
      'Your download has started. Open the DMG and drag ClipLeaf to Applications.',
    dialogStep1Title: '1. Allow past Gatekeeper (one-time)',
    dialogStep1Body:
      'Try opening ClipLeaf first. If macOS blocks it, go to System Settings → Privacy & Security and click Open Anyway.',
    dialogStep2Title: '2. Grant Accessibility (for instant auto-paste)',
    dialogStep2Body:
      'Go to System Settings → Privacy & Security → Accessibility and toggle the app on so pressing Enter pastes straight into your active window.',
    dialogClose: 'Got it',
    footerReleases: 'Releases',
    footerIssues: 'Issues',
  },
};
