import { lang, story } from './variant';
import { FAVORITE, JOIN, PASTE, PICKS, PLAIN, QR, TYPING } from './film';
import type { Action } from './timeline';

const captions = {
  zh: {
    request: '上次的开票信息，再发我一下。',
    search: '上周复制的，也能搜到。',
    paste: '选三条，一次贴完。',
    web: ['粘贴网页内容，', '只留文字。'],
    pdf: ['PDF 断行，', '一键合并。'],
    link: ['电脑上的链接，', '手机扫码打开。'],
    saved: ['常用地址，', '收藏后直接贴。'],
    address: '收件地址',
    pasteButton: '纯文本粘贴',
    docFile: '秋游计划.docx',
    pdfFile: '西湖游记.pdf',
    docTitle: '西湖一日游',
    pdfTitle: '湖上黄昏',
    route: ['清晨从断桥出发，沿', '白堤', '步行到孤山。', '午后泛舟湖上，傍晚去雷峰塔看日落。'],
    lines: [
      '沿着白堤，穿过晨雾，',
      '走到孤山。午后坐船去',
      '三潭印月，傍晚再去看',
      '雷峰塔的落日。',
    ],
    promise: '复制过的，随时找得到。',
    privacy: '免费开源\u2003·\u2003无需登录\u2003·\u2003数据只留在本机',
  },
  en: {
    request: 'Can you resend the invoice details?',
    search: 'Find what you copied last week.',
    paste: 'Pick three. Paste once.',
    web: ['Paste the words.', 'Skip the styling.'],
    pdf: ['Fix PDF line breaks', 'in one click.'],
    link: ['Open a link', 'on your phone.'],
    saved: ['Save an address. ', 'Paste it anytime.'],
    address: 'Mailing address',
    pasteButton: 'Paste as plain text',
    docFile: 'Autumn Trip.docx',
    pdfFile: 'West Lake.pdf',
    docTitle: 'A Day at West Lake',
    pdfTitle: 'Dusk on the Lake',
    route: [
      'Walk along the ',
      'Bai Causeway',
      ' at dawn.',
      'Take a boat out and watch the sunset.',
    ],
    lines: [
      'We crossed the lake',
      'in the morning mist.',
      'By sunset, the hills',
      'had turned to gold.',
    ],
    promise: 'Copied it? Find it again.',
    privacy: 'Free and open source · No sign-in · Stored locally',
  },
};
export const copy = captions[lang];
export const FILM_STORY = {
  ...story,
  routeText: copy.route.slice(0, 3).join('') + (lang === 'zh' ? '' : ' ') + copy.route[3],
  preview: { ...story.preview, policyLines: copy.lines },
  favorites: [{ ...story.favorites[4], label: copy.address }, ...story.favorites.slice(0, 4)],
};

const typing = story.typing;
const search: Action[] =
  'compose' in typing
    ? [
        ...typing.compose.map((text, i): Action => ({ t: TYPING[i], kind: 'compose', text })),
        { t: TYPING[typing.compose.length], kind: 'commit', text: typing.commit },
      ]
    : [...typing.letters].map((text, i) => ({ t: TYPING[i], kind: 'commit', text }));

export const FILM_ACTIONS: Action[] = [
  { t: 3.05, kind: 'open' },
  ...search,
  ...PICKS.map((t): Action => ({
    t,
    kind: 'click',
    selector: '.clip-glyph[aria-pressed="false"]',
    text: '',
  })),
  { t: PASTE, kind: 'press', key: 'Enter' },
  { t: 8.4, kind: 'hide' },
  { t: 11.6, kind: 'push', clip: 'route' },
  { t: 12.9, kind: 'open' },
  { t: PLAIN, kind: 'click', selector: '.preview-ghost-btn', text: copy.pasteButton },
  { t: 15.35, kind: 'hide' },
  { t: 17.2, kind: 'push', clip: 'policy' },
  { t: 17.9, kind: 'open' },
  { t: JOIN, kind: 'click', text: story.mergeLabel },
  { t: 20.65, kind: 'hide' },
  { t: 22.1, kind: 'open' },
  { t: 22.4, kind: 'click', selector: '.qb-filter-pill', text: story.linksFilter },
  { t: QR, kind: 'click', selector: `button[aria-label="${story.showQrLabel}"]`, text: '' },
  { t: 25.38, kind: 'hide' },
  { t: 25.44, kind: 'open' },
  { t: 25.49, kind: 'click', text: story.favoritesLabel, selector: 'button[aria-pressed]' },
  { t: FAVORITE, kind: 'press', key: 'Enter' },
  { t: 27.25, kind: 'hide' },
];
