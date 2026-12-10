export type Lang = 'zh' | 'en';
export const LANGS: Lang[] = ['zh', 'en'];

export const NOW = Date.parse('2026-12-04T14:30:00+08:00');
export const HISTORY_SIZE = 12480;

export type AppId =
  | 'safari'
  | 'preview'
  | 'textedit'
  | 'notes'
  | 'mail'
  | 'terminal'
  | 'finder'
  | 'messages'
  | 'calendar';

export const APP_BUNDLES: Record<AppId, string> = {
  safari: '/Applications/Safari.app',
  preview: '/System/Applications/Preview.app',
  textedit: '/System/Applications/TextEdit.app',
  notes: '/System/Applications/Notes.app',
  mail: '/System/Applications/Mail.app',
  terminal: '/System/Applications/Utilities/Terminal.app',
  finder: '/System/Library/CoreServices/Finder.app',
  messages: '/System/Applications/Messages.app',
  calendar: '/System/Applications/Calendar.app',
};

export function bundleName(bundlePath: string): string {
  return bundlePath
    .split('/')
    .pop()!
    .replace(/\.app$/, '');
}

export interface StoryClip {
  text: string;
  app: AppId;
  minutesAgo: number;
  kind?: 'text' | 'image' | 'files';
  files?: string[];
  hasHtml?: boolean;
}

export type WindowId = 'safari' | 'textedit' | 'preview' | 'messages';

export interface FavoriteClip {
  text: string;
  label: string;
  app: AppId;
}

interface PdfBlock {
  heading?: string;
  lines: string[];
}

interface Story {
  locale: 'zh-CN' | 'en';
  appNames: Record<AppId, string>;
  menus: Record<WindowId, string[]>;
  clock: string;
  fonts: { web: string; pdf: string; doc: string };
  safari: {
    domain: string;
    title: string;
    meta: string;
    intro: string[];
    routeLines: string[];
    link: string;
    outro: string[];
  };
  preview: {
    fileName: string;
    pageLabel: string;
    heading: string;
    before: string[];
    policyLines: string[];
    after: string[];
    right: PdfBlock[];
  };
  textedit: {
    fileName: string;
    edited: string;
    font: string;
    style: string;
    title: string;
    meta: string;
    headings: [string, string, string];
    messySize: number;
  };
  routeText: string;
  policyText: string;
  invoiceLines: string[];
  typing: { compose: string[]; commit: string; candidates: string[][] } | { letters: string };
  mergeLabel: string;
  mergeButton: { x: number; y: number };
  favorites: FavoriteClip[];
  favoritesTab: { x: number; y: number };
  favoritesLabel: string;
  linksFilter: string;
  linksFilterButton: { x: number; y: number };
  showQrLabel: string;
  themeNames: [string, string, string];
  messages: {
    contacts: { name: string; preview: string; color: string }[];
    incoming: string;
    placeholder: string;
    today: string;
  };
  captions: string[];
  endCard: { title: string; subtitle: string; platforms: string };
  trayTextLength: number;
  tray: {
    open: string;
    recent: string;
    image: string;
    clear: string;
    pause: string;
    settings: string;
    quit: string;
  };
  recentClips: StoryClip[];
  fillerClips: StoryClip[];
  invoiceClips: StoryClip[];
}

function invoiceClips(lines: string[]): StoryClip[] {
  return [
    { text: lines[0], app: 'notes', minutesAgo: 60 * 24 * 5 },
    { text: lines[1], app: 'mail', minutesAgo: 60 * 24 * 6 },
    { text: lines[2], app: 'mail', minutesAgo: 60 * 24 * 6 + 10 },
  ];
}

const ZH_ROUTE = [
  '清晨从断桥出发，沿白堤步行到孤山，避开十点以后的人流。午饭后坐船去三',
  '潭印月，傍晚到雷峰塔看日落。',
];
const ZH_POLICY = [
  '员工出差期间的住宿费用，按出差城',
  '市类别实行限额标准，超出部分由个',
  '人承担；确需超标的，须事先报部门',
  '负责人审批。',
];
const ZH_INVOICE = [
  '发票抬头：杭州青禾科技有限公司',
  '发票税号：91330106MA2H7KQ53X',
  '发票邮寄地址：杭州市西湖区文三路 90 号',
];

const zh: Story = {
  locale: 'zh-CN',
  appNames: {
    safari: 'Safari',
    preview: '预览',
    textedit: '文本编辑',
    notes: '备忘录',
    mail: '邮件',
    terminal: '终端',
    finder: '访达',
    messages: '信息',
    calendar: '日历',
  },
  menus: {
    safari: ['文件', '编辑', '显示', '历史记录', '书签', '开发', '窗口', '帮助'],
    preview: ['文件', '编辑', '显示', '前往', '工具', '窗口', '帮助'],
    textedit: ['文件', '编辑', '格式', '显示', '窗口', '帮助'],
    messages: ['文件', '编辑', '显示', '对话', '窗口', '帮助'],
  },
  clock: '12月4日 周五 14:30',
  fonts: { web: "'PingFang SC'", pdf: "'Songti SC'", doc: "'Songti SC'" },
  safari: {
    domain: 'travel.example.com',
    title: '杭州西湖一日游路线',
    meta: '旅行笔记 · 6 分钟阅读',
    intro: [
      '第一次去西湖，不必把景点都走一遍。按下面的顺序安排，',
      '步行加坐船，一天就能看完最有代表性的几处。',
    ],
    routeLines: ZH_ROUTE,
    link: '白堤',
    outro: [
      '如果是春天，建议把苏堤放在上午，桃花和柳树最好看；',
      '秋天可以留到傍晚，在湖边多坐一会儿。',
    ],
  },
  preview: {
    fileName: '差旅报销制度.pdf',
    pageLabel: '第 3 页，共 12 页',
    heading: '第四章\u3000住宿费',
    before: [
      '第十三条\u3000住宿费在标准限额内凭发',
      '票据实报销。出差人员应当在职务级',
      '别对应的标准内，选择安全、经济、',
      '便捷的宾馆住宿。',
    ],
    policyLines: ZH_POLICY,
    after: ['第十五条\u3000出差人员自行解决住宿的，', '不予报销住宿费。'],
    right: [
      {
        heading: '第五章\u3000伙食补助费',
        lines: [
          '第十六条\u3000伙食补助费按出差自然（日',
          '历）天数计算，按规定标准包干使用。',
          '第十七条\u3000出差人员应当自行用餐。凡',
          '由接待单位统一安排用餐的，应当向接',
          '待单位交纳伙食费。',
        ],
      },
      {
        heading: '第六章\u3000市内交通费',
        lines: [
          '第十八条\u3000市内交通费按出差自然（日',
          '历）天数计算，每人每天定额包干。',
          '第十九条\u3000出差人员由接待单位或其他',
          '单位提供交通工具的，应当向接待单位',
          '或其他单位交纳相关费用。',
        ],
      },
    ],
  },
  textedit: {
    fileName: '秋季团建方案.docx',
    edited: ' — 已编辑',
    font: '宋体-简',
    style: '常规',
    title: '秋季团建方案',
    meta: '行政部 · 2026 年 12 月',
    headings: ['一、行程安排', '二、费用说明', '三、开票信息'],
    messySize: 23,
  },
  routeText: ZH_ROUTE.join(''),
  policyText: ZH_POLICY.join(''),
  invoiceLines: ZH_INVOICE,
  typing: {
    compose: ['f', 'fa', 'fa p', 'fa pi', 'fa pia', 'fa piao'],
    commit: '发票',
    candidates: [
      ['发', '分', '放', '非', '飞'],
      ['发', '法', '罚', '乏', '伐'],
      ['发票', '发飘', '发泡', '发', '法'],
    ],
  },
  mergeLabel: '合并换行并复制',
  mergeButton: { x: 560, y: 485 },
  favorites: [
    { text: '收到，我确认一下，稍后回复你。', label: '常用回复', app: 'messages' },
    { text: '如有问题随时联系我，谢谢！', label: '邮件结尾', app: 'mail' },
    { text: '请把下面这段话改得更简洁，保留原意：', label: 'Prompt', app: 'notes' },
    { text: 'git pull --rebase && bun install', label: '更新代码', app: 'terminal' },
    { text: '杭州市西湖区文三路 90 号 3 楼', label: '公司地址', app: 'notes' },
  ],
  favoritesTab: { x: 777, y: 27 },
  favoritesLabel: '收藏',
  linksFilter: '链接',
  linksFilterButton: { x: 198, y: 70 },
  showQrLabel: '显示二维码',
  themeNames: ['素纸', '墨夜', '落樱'],
  messages: {
    contacts: [
      { name: '林晓', preview: '周五的评审会还开吗？', color: '#f2a65a' },
      { name: '行政部', preview: '团建报名表已更新', color: '#7aa2e3' },
      { name: '王磊', preview: '好的，明天见', color: '#8fc49a' },
    ],
    incoming: '周五的评审会还开吗？',
    placeholder: '信息',
    today: '今天 14:30',
  },
  captions: [
    '网页文字贴进文档，格式乱了',
    '用 ClipLeaf 粘贴，只留文字',
    'PDF 复制出来，每行都断了',
    '点一下，接成一段',
    '上周复制的，搜一下就有',
    '选三条，一次贴完',
    '常用的话存进收藏，回车就能贴',
    '链接转成二维码，手机一扫就开',
    '菜单栏里也能取',
    '三套主题',
  ],
  endCard: {
    title: '本地剪贴板历史',
    subtitle: '免费开源，免登录，数据只存在本机',
    platforms: 'macOS / Windows / Linux',
  },
  trayTextLength: 20,
  tray: {
    open: '打开 ClipLeaf',
    recent: '最近复制',
    image: '图片',
    clear: '清除',
    pause: '暂停采集',
    settings: '设置',
    quit: '退出',
  },
  recentClips: [
    { text: '下周一 10:00 产品评审，3 楼大会议室', app: 'calendar', minutesAgo: 3 },
    { text: 'https://clipleaf.app', app: 'safari', minutesAgo: 6 },
    { text: '#D97706', app: 'preview', minutesAgo: 9 },
    { text: '截图', app: 'preview', minutesAgo: 14, kind: 'image' },
    {
      text: '团建预算.xlsx',
      app: 'finder',
      minutesAgo: 21,
      kind: 'files',
      files: ['/Users/me/Documents/团建预算.xlsx'],
    },
    { text: 'brew install --cask rustypiano/tap/clipleaf', app: 'terminal', minutesAgo: 26 },
    { text: '收到，周五前把方案发你。', app: 'messages', minutesAgo: 32 },
    { text: '会议纪要：确认行程、预算和开票信息，周三前定稿。', app: 'notes', minutesAgo: 47 },
    { text: 'git log --oneline -15', app: 'terminal', minutesAgo: 58 },
  ],
  fillerClips: [
    { text: '好的，明天上午给你答复', app: 'messages', minutesAgo: 0 },
    { text: '周报：本周完成 / 下周计划 / 风险与求助', app: 'notes', minutesAgo: 0 },
    { text: 'https://github.com/RustyPiano/ClipLeaf', app: 'safari', minutesAgo: 0 },
    { text: '地铁 2 号线到凤起路换乘 1 号线', app: 'notes', minutesAgo: 0 },
    { text: 'bun run check && bun run test:ui', app: 'terminal', minutesAgo: 0 },
    { text: '附件是修改后的报价单，请查收。', app: 'mail', minutesAgo: 0 },
  ],
  invoiceClips: invoiceClips(ZH_INVOICE),
};

const EN_ROUTE = [
  'Start at Broken Bridge at dawn and walk the Bai Causeway to Solitary Hill',
  'before the crowds arrive. After lunch, take a boat to Three Pools Mirroring',
  'the Moon, then watch the sunset from Leifeng Pagoda.',
];
const EN_POLICY = [
  'Lodging costs on business trips are',
  'capped by the city tier of the trip.',
  'Any excess is paid by the employee',
  'unless approved in advance.',
];
const EN_INVOICE = [
  'Invoice title: Qinghe Technology Co., Ltd.',
  'Invoice tax ID: 91330106MA2H7KQ53X',
  'Invoice address: 90 Wensan Road, Hangzhou',
];

const en: Story = {
  locale: 'en',
  appNames: {
    safari: 'Safari',
    preview: 'Preview',
    textedit: 'TextEdit',
    notes: 'Notes',
    mail: 'Mail',
    terminal: 'Terminal',
    finder: 'Finder',
    messages: 'Messages',
    calendar: 'Calendar',
  },
  menus: {
    safari: ['File', 'Edit', 'View', 'History', 'Bookmarks', 'Develop', 'Window', 'Help'],
    preview: ['File', 'Edit', 'View', 'Go', 'Tools', 'Window', 'Help'],
    textedit: ['File', 'Edit', 'Format', 'View', 'Window', 'Help'],
    messages: ['File', 'Edit', 'View', 'Conversations', 'Window', 'Help'],
  },
  clock: 'Fri Dec 4 2:30 PM',
  fonts: { web: "'Helvetica Neue'", pdf: "'Times New Roman'", doc: "'Helvetica'" },
  safari: {
    domain: 'travel.example.com',
    title: 'One Day at West Lake, Hangzhou',
    meta: 'Travel notes · 6 min read',
    intro: [
      "First time at West Lake? You don't need to see everything. Follow this",
      "order on foot and by boat, and you'll cover the highlights in a day.",
    ],
    routeLines: EN_ROUTE,
    link: 'Bai Causeway',
    outro: [
      'In spring, walk the Su Causeway in the morning when the peach blossoms',
      'are at their best. In autumn, stay by the lake until evening.',
    ],
  },
  preview: {
    fileName: 'Travel Expense Policy.pdf',
    pageLabel: 'Page 3 of 12',
    heading: 'Chapter 4  Lodging',
    before: [
      'Article 13. Lodging is reimbursed at',
      'actual cost within the standard limit',
      'against valid invoices. Travelers shall',
      'choose safe and economical hotels.',
    ],
    policyLines: EN_POLICY,
    after: ['Article 15. Lodging arranged by the', 'traveler is not reimbursed.'],
    right: [
      {
        heading: 'Chapter 5  Meal Allowance',
        lines: [
          'Article 16. Meal allowances are paid',
          'per calendar day at the standard rate.',
          'Article 17. Travelers whose meals are',
          'arranged by the host shall pay the',
          'host for those meals.',
        ],
      },
      {
        heading: 'Chapter 6  Local Transport',
        lines: [
          'Article 18. Local transport is paid as',
          'a fixed amount per calendar day.',
          'Article 19. Travelers using vehicles',
          'provided by the host shall pay the',
          'host the related costs.',
        ],
      },
    ],
  },
  textedit: {
    fileName: 'Team Offsite Plan.docx',
    edited: ' — Edited',
    font: 'Helvetica',
    style: 'Regular',
    title: 'Autumn Team Offsite',
    meta: 'Operations · December 2026',
    headings: ['1. Itinerary', '2. Expenses', '3. Invoicing'],
    messySize: 18,
  },
  routeText: EN_ROUTE.join(' '),
  policyText: EN_POLICY.join(' '),
  invoiceLines: EN_INVOICE,
  typing: { letters: 'invoice' },
  mergeLabel: 'Copy with joined lines',
  mergeButton: { x: 560, y: 485 },
  favorites: [
    {
      text: 'Got it. Let me check and get back to you shortly.',
      label: 'Quick reply',
      app: 'messages',
    },
    { text: 'Let me know if you have any questions. Thanks!', label: 'Sign-off', app: 'mail' },
    { text: 'Make the text below shorter and keep the meaning:', label: 'Prompt', app: 'notes' },
    { text: 'git pull --rebase && bun install', label: 'Update code', app: 'terminal' },
    { text: '90 Wensan Road, Hangzhou, 3rd floor', label: 'Office address', app: 'notes' },
  ],
  favoritesTab: { x: 762, y: 27 },
  favoritesLabel: 'Favorites',
  linksFilter: 'Links',
  linksFilterButton: { x: 213, y: 70 },
  showQrLabel: 'Show QR code',
  themeNames: ['Paper', 'Ink', 'Petal'],
  messages: {
    contacts: [
      { name: 'Sam', preview: "Is Friday's review still on?", color: '#f2a65a' },
      { name: 'Operations', preview: 'Offsite sign-up sheet updated', color: '#7aa2e3' },
      { name: 'Jordan', preview: 'Sounds good, see you tomorrow', color: '#8fc49a' },
    ],
    incoming: "Is Friday's review still on?",
    placeholder: 'Message',
    today: 'Today 2:30 PM',
  },
  captions: [
    'Paste from the web, and the formatting comes too',
    'Paste with ClipLeaf to keep just the text',
    'Copy from a PDF, and every line breaks',
    'One click joins them back up',
    'Search for something you copied last week',
    'Pick three and paste them at once',
    'Keep common replies in Favorites, paste with Enter',
    'Turn a link into a QR code for your phone',
    'Grab clips from the menu bar too',
    'Three themes',
  ],
  endCard: {
    title: 'Clipboard history on your computer',
    subtitle: 'Free and open source. No sign-in. Your clips stay on your computer.',
    platforms: 'macOS / Windows / Linux',
  },
  trayTextLength: 34,
  tray: {
    open: 'Open ClipLeaf',
    recent: 'Recent',
    image: 'Image',
    clear: 'Clear',
    pause: 'Pause Capture',
    settings: 'Settings',
    quit: 'Quit',
  },
  recentClips: [
    { text: 'Product review, Monday 10:00, Room 3A', app: 'calendar', minutesAgo: 3 },
    { text: 'https://clipleaf.app', app: 'safari', minutesAgo: 6 },
    { text: '#D97706', app: 'preview', minutesAgo: 9 },
    { text: 'Screenshot', app: 'preview', minutesAgo: 14, kind: 'image' },
    {
      text: 'Offsite budget.xlsx',
      app: 'finder',
      minutesAgo: 21,
      kind: 'files',
      files: ['/Users/me/Documents/Offsite budget.xlsx'],
    },
    { text: 'brew install --cask rustypiano/tap/clipleaf', app: 'terminal', minutesAgo: 26 },
    { text: "Got it, I'll send the plan by Friday.", app: 'messages', minutesAgo: 32 },
    {
      text: 'Meeting notes: lock the itinerary and budget by Wednesday.',
      app: 'notes',
      minutesAgo: 47,
    },
    { text: 'git log --oneline -15', app: 'terminal', minutesAgo: 58 },
  ],
  fillerClips: [
    { text: "Sounds good, I'll reply tomorrow morning", app: 'messages', minutesAgo: 0 },
    { text: 'Weekly report: done / next week / blockers', app: 'notes', minutesAgo: 0 },
    { text: 'https://github.com/RustyPiano/ClipLeaf', app: 'safari', minutesAgo: 0 },
    { text: 'Take Line 2, change to Line 1 at Fengqi Road', app: 'notes', minutesAgo: 0 },
    { text: 'bun run check && bun run test:ui', app: 'terminal', minutesAgo: 0 },
    { text: 'Attached is the revised quote.', app: 'mail', minutesAgo: 0 },
  ],
  invoiceClips: invoiceClips(EN_INVOICE),
};

export const STORIES: Record<Lang, Story> = { zh, en };

export function pushedClips(story: Story): Record<'route' | 'policy', StoryClip> {
  return {
    route: { text: story.routeText, app: 'safari', minutesAgo: 0, hasHtml: true },
    policy: { text: story.preview.policyLines.join('\n'), app: 'preview', minutesAgo: 0 },
  };
}
