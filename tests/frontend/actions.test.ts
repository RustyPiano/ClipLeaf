import { beforeEach, describe, expect, test } from 'bun:test';
import type { ClipItem, ClipDetail } from '../../src/lib/types';
import {
  fileName,
  outputName,
  timestampDate,
  formatJson,
  transformLines,
  capitalizeWords,
} from '../../src/lib/actions/text';

const identity = <T>(v: T) => v;
Object.defineProperty(globalThis, '$state', {
  configurable: true,
  value: Object.assign(identity, { raw: identity }),
});
Object.defineProperty(globalThis, '$derived', { configurable: true, value: identity });
const {
  actionGroups,
  featuredActions,
  featuredLabel,
  runQuickAction,
  contentActions,
  selectionActions,
  matchesAction,
} = await import('../../src/lib/actions');
const { i18n } = await import('../../src/lib/i18n');
const { clipboardStore } = await import('../../src/lib/stores/clipboard.svelte');
const { selectionStore } = await import('../../src/lib/stores/selection.svelte');
beforeEach(() => {
  clipboardStore.searchQuery = '';
  clipboardStore.filter = 'all';
  clipboardStore.sourceApp = null;
  selectionStore.reset();
});
const host = { detail() {}, editLabel() {}, selectMultiple() {}, preview() {}, filter() {} };
const item: ClipItem = {
  id: 'entry',
  contentType: 'text',
  content: '',
  timestamp: 1,
  isPinned: false,
  pinOrder: null,
  label: null,
  sourceApp: null,
  sourceUrl: null,
  sourceDevice: null,
  copiedAt: null,
  hasHtml: false,
  contentBytes: 12,
  fileCount: 0,
  isLink: false,
};
function detail(text: string): ClipDetail {
  return {
    id: item.id,
    contentType: 'text',
    copiedAt: null,
    sourceUrl: null,
    sourceDevice: null,
    text,
    filePaths: [],
    remoteFiles: null,
    imageVersion: null,
    imageText: [],
    qrText: null,
    qrUnreadable: false,
    qrPending: false,
    truncated: false,
    originalText: null,
    removedTracking: [],
    reportSites: [],
    reportParams: [],
    cleanedText: null,
    hasPhotos: false,
  };
}
function content(
  item: ClipItem,
  full: (ClipDetail & { previewTruncated?: boolean }) | null,
  table = false
) {
  return contentActions(item, full, host, { table }).flatMap((entry) =>
    'children' in entry ? entry.children : [entry]
  );
}
function ids(text: string) {
  return content(item, detail(text)).map((entry) => entry.id);
}
function groups(clip: ClipItem, full: ClipDetail | null, table = false) {
  return actionGroups(clip, full, host, { table }).map((group) => group.map((entry) => entry.id));
}
describe('QuickBar actions', () => {
  test('takes precede content, files, management and deletion', () => {
    const full = { ...detail('b\na'), joinedText: 'b a' };
    const clip = { ...item, sourceApp: 'Editor', sourceUrl: 'https://example.org/' };
    expect(groups(clip, full)).toEqual([
      ['paste', 'copy'],
      ['split', 'joinLines', 'sourceUrl', 'transform'],
      ['copyFile', 'saveFile', 'sendToPhone'],
      ['pin', 'edit', 'label', 'selectMultiple', 'source'],
      ['delete'],
    ]);
    expect(content(clip, full).map((a) => a.id)).toEqual([
      'split',
      'joinLines',
      'sourceUrl',
      'sort',
      'upper',
    ]);
    expect(content(clip, full)[2].preview?.()).toBe('b\na\nhttps://example.org/');
    expect(groups({ ...item, contentBytes: 1048577 }, null)).toEqual([
      ['paste', 'copy'],
      ['copyFile', 'saveFile', 'sendToPhone'],
      ['pin', 'label', 'selectMultiple'],
      ['delete'],
    ]);
    expect(ids('没有英文')).not.toContain('upper');
    expect(ids('123\n')).not.toContain('sort');
    expect(groups(item, detail('中'.repeat(501)))[1]).toEqual(['split']);
    expect(content(item, { ...full, truncated: true })).toHaveLength(0);
  });
  test('literal use requires complete favorites and owns Alt+Enter', () => {
    const favorite = { ...item, isPinned: true, hasHtml: true };
    const full = detail('{{称呼}}');
    expect(groups(favorite, full)[0]).toEqual(['paste', 'copy', 'literal', 'format']);
    const take = selectionActions([favorite], full)[0];
    expect(take.filter((a) => a.shortcut === 'Alt+Enter').map((a) => a.id)).toEqual(['literal']);
    expect(matchesAction(take[2], 'yyzt')).toBe(true);
    expect(groups(favorite, null)[0]).not.toContain('literal');
    expect(groups(favorite, { ...full, truncated: true })[0]).not.toContain('literal');
    expect(groups({ ...favorite, contentBytes: 1048577 }, full)[0]).not.toContain('literal');
    expect(groups(item, full)[0]).not.toContain('literal');
  });
  test('tables never offer joining and truncated previews cannot split', () => {
    const full = detail('A\nB');
    expect(groups({ ...item, hasHtml: true }, full, true)[1]).toEqual(['split', 'transform']);
    expect(content(item, full, true).map((a) => a.id)).not.toContain('joinLines');
    expect(content(item, { ...full, previewTruncated: true }).map((a) => a.id)).not.toContain(
      'split'
    );
    expect(matchesAction(content(item, full)[0], 'chaifenzhantie')).toBe(true);
  });

  function featured(clip: ClipItem, full: ClipDetail | null, table = false) {
    const entries = contentActions(clip, full, host, { table });
    return featuredActions(clip, full, host, entries, table).map((action) => action.id);
  }

  for (const [text, table, hasHtml, expected] of [
    ['https://example.org/', false, true, ['open', 'qr']],
    ['A\tB', true, true, ['split', 'format']],
    ['A\n\nB', false, false, ['split']],
    ['A\nB', false, true, ['joinLines', 'format']],
    ['one line', false, true, ['format']],
    ['{"n":42}', false, true, ['formatJson']],
    ['const a = 1;\nconst b = 2;', false, false, []],
  ] as const) {
    test('featured text actions for ' + JSON.stringify(text), () => {
      const full = text === 'A\nB' ? { ...detail(text), joinedText: 'A B' } : detail(text);
      expect(featured({ ...item, hasHtml }, full, table)).toEqual([...expected]);
    });
  }

  test('short link labels keep command search and menu names intact', () => {
    const previous = i18n.locale;
    try {
      for (const locale of ['zh-CN', 'en'] as const) {
        i18n.setLocale(locale);
        const [open, qr] = content(item, detail('https://example.org/'));
        expect(featuredLabel(open)).toBe(open.label);
        expect(featuredLabel(qr)).toBe(locale === 'en' ? 'QR code' : '二维码');
        expect(matchesAction(qr, locale === 'en' ? 'Show QR code' : '显示二维码')).toBe(true);
      }
    } finally {
      i18n.setLocale(previous);
    }
  });

  test('tracking cleanup leads featured actions until the link has been cleaned', () => {
    expect(
      featured(item, { ...detail('https://a.co/?utm_source=a'), cleanedText: 'https://a.co/' })
    ).toEqual(['cleanLinks', 'open']);
    const shared = 'See\nhttps://a.co/?utm_source=a';
    expect(featured(item, { ...detail(shared), cleanedText: 'See\nhttps://a.co/' })[0]).toBe(
      'cleanLinks'
    );
    expect(
      featured({ ...item, hasHtml: true }, { ...detail(shared), cleanedText: 'See\nhttps://a.co/' })
    ).toHaveLength(2);
    expect(
      featured(item, { ...detail('https://a.co/'), originalText: 'https://a.co/?utm_source=a' })
    ).toEqual(['open', 'qr']);
  });

  test('featured file actions reveal all available files and offer photo cleanup', () => {
    const files = { ...item, contentType: 'files' as const };
    const full = { ...detail(''), contentType: files.contentType, filePaths: ['/a'] };
    expect(featured(files, full)).toEqual(['reveal']);
    full.filePaths.push('/b');
    expect(featured(files, full)).toEqual(['reveal']);
    expect(featured(files, { ...full, hasPhotos: true })).toEqual(['reveal', 'withoutLocation']);
  });

  test('only result actions open previews and direct actions receive the default mode', async () => {
    const opened: string[] = [];
    const target = { ...host, preview: (action: { id: string }) => opened.push(action.id) };
    for (const action of content(item, { ...detail('b\na?'), joinedText: 'b a?' })) {
      await runQuickAction({ ...action, run: (mode) => opened.push(mode) }, target);
    }
    expect(opened).toEqual(['default', 'joinLines', 'sort', 'upper', 'filename']);
  });
  test('available file names form a submenu and paths are direct', () => {
    const files = { ...item, contentType: 'files' as const };
    const full = {
      ...detail(''),
      contentType: files.contentType,
      filePaths: ['/a/b.pdf', 'C:\\c.jpg'],
      hasPhotos: true,
    };
    expect(groups(files, full).flat()).not.toContain('sendToPhone');
    expect(
      groups(files, {
        ...full,
        remoteFiles: full.filePaths.map((name) => ({ name, directory: false, bytes: 100 })),
      })
    ).toEqual([
      ['paste', 'copy'],
      ['reveal', 'withoutLocation'],
      ['paths', 'sendToPhone'],
      ['pin', 'label', 'selectMultiple'],
      ['delete'],
    ]);
    expect(
      content(files, full)
        .map((a) => a.label)
        .slice(0, 2)
    ).toEqual(['b.pdf', 'c.jpg']);
    expect(content(files, { ...full, filePaths: ['/a'] })[0].id).toBe('reveal');
    expect(
      actionGroups(files, full, host)
        .flat()
        .some((a) => 'preview' in a)
    ).toBe(false);
  });

  test('pinyin matches full names and initials in either locale', () => {
    const previous = i18n.locale;
    try {
      for (const locale of ['zh-CN', 'en'] as const) {
        i18n.setLocale(locale);
        const actions = actionGroups(item, detail('test?'), host)
          .flat()
          .flatMap((a) => ('children' in a ? a.children : [a]));
        for (const query of [
          'wenjian',
          'WJM',
          'zhuanchengwenjianming',
          'zcwjm',
          locale === 'en' ? 'file' : '文件',
        ])
          expect(actions.filter((a) => matchesAction(a, query)).map((a) => a.id)).toEqual(
            ['wenjian', 'file', '文件'].includes(query)
              ? ['filename', 'copyFile', 'saveFile']
              : ['filename']
          );
      }
    } finally {
      i18n.setLocale(previous);
    }
  });
  test('link actions precede the source URL and exclude generic text changes', () => {
    const link = { ...item, isLink: true, sourceUrl: 'https://source.example' };
    const tracked = {
      ...detail('https://example.org/?utm_source=mail'),
      cleanedText: 'https://example.org/',
    };
    const raw = content(link, tracked);
    expect(raw.map((a) => a.id)).toEqual(['open', 'qr', 'cleanLinks', 'sourceUrl']);
    expect(raw.find((a) => a.id === 'cleanLinks')?.compareOriginal).toBe(true);
    const cleaned = content(link, { ...detail(tracked.cleanedText), originalText: tracked.text });
    expect(cleaned.map((a) => a.id)).toEqual(['open', 'qr', 'original', 'report', 'sourceUrl']);
    expect(cleaned.find((a) => a.id === 'original')?.compareOriginal).toBeFalsy();
    expect(ids('https://example.org/')).not.toContain('filename');
  });
  test('JSON, colors and timestamps start with their own actions only', () => {
    const json = '{\n  "language": "English"\n}';
    for (const [text, expected] of [
      [json, ['formatJson']],
      ['[1,2,3]', ['formatJson']],
      ['#abc', ['hex', 'rgb', 'hsl']],
      ['rgb(18, 52, 86)', ['hex', 'hsl']],
      ['1735793445', ['date']],
      ['1735793445000', ['date']],
    ] as const) {
      const actions = ids(text);
      expect(actions).toEqual(expected);
    }
    expect(ids('Text with {"key":1}')).toContain('upper');
  });
  test('filenames accept 500 Unicode characters and reject longer text', () => {
    for (const character of ['a', '中', '𠮷']) {
      expect(ids(character.repeat(500))).toContain('filename');
      expect(ids(character.repeat(501))).not.toContain('filename');
    }
    expect(ids('a'.repeat(501))).toContain('upper');
  });
  test('tracking cleanup precedes source and text conversions, QR has a byte limit', () => {
    const tracked = { ...detail('a\nb'), joinedText: 'a b', cleanedText: 'a' };
    expect(groups({ ...item, sourceUrl: 'https://example.org/' }, tracked)[1]).toEqual([
      'split',
      'joinLines',
      'cleanLinks',
      'sourceUrl',
      'transform',
    ]);
    expect(ids('https://a.co')).toContain('qr');
    expect(ids('https://a.co/' + 'x'.repeat(2000))).not.toContain('qr');
  });
  test('compression uses the output size and takes the second slot only above 1 MB', () => {
    const image = { ...item, contentType: 'image' as const };
    const data = {
      ...detail(''),
      contentType: image.contentType,
      imageText: [{ text: 'Hello', segments: [] }],
    };
    for (const bytes of [200 * 1024 - 1, 200 * 1024, 1024 * 1024, 1024 * 1024 + 1]) {
      const clip = { ...image, contentBytes: bytes };
      const compress = content(clip, data).find((action) => action.id === 'compress');
      expect(!!compress).toBe(bytes >= 200 * 1024);
      expect(featured(clip, data)).toEqual([
        'annotate',
        bytes > 1024 * 1024 ? 'compress' : 'imageText',
      ]);
    }
    expect(
      featured({ ...image, contentBytes: 2 * 1024 * 1024 }, { ...data, imageText: [] })
    ).toEqual(['annotate', 'compress']);
  });
  test('only recognized images offer the full text after annotation in the configured mode', () => {
    const image = { ...item, contentBytes: 500 * 1024, contentType: 'image' as const };
    const data = { ...detail(''), contentType: image.contentType };
    expect(groups(image, null)).toEqual([
      ['paste', 'copy'],
      ['scan', 'compress'],
      ['copyFile', 'saveFile', 'paths', 'sendToPhone'],
      ['pin', 'annotate', 'label', 'selectMultiple'],
      ['delete'],
    ]);
    expect(groups({ ...image, hasAnnotation: true }, data)[1]).toEqual([
      'scan',
      'compress',
      'restoreImage',
    ]);
    expect(featured(image, null)).toEqual([]);
    expect(featured(image, data)).toEqual(['annotate']);
    data.imageText = ['报价  A', '第二行'].map((text) => ({ text, segments: [] }));
    expect(featured(image, data)).toEqual(['annotate', 'imageText']);
    const locale = i18n.locale;
    const autoPaste = clipboardStore.autoPaste;
    try {
      for (const lang of ['zh-CN', 'en'] as const) {
        i18n.setLocale(lang);
        clipboardStore.autoPaste = true;
        const [action, next] = content(image, data);
        expect(action.label).toBe(lang === 'en' ? 'Paste text in image' : '粘贴图中文字');
        expect(featuredLabel(action)).toBe(lang === 'en' ? 'Extract text' : '提取文字');
        expect(action.preview?.()).toBe('报价  A\n第二行');
        expect(action.take).toBe('default');
        expect(next.id).toBe('scan');
        clipboardStore.autoPaste = false;
        const copy = content(image, data)[0];
        expect(copy.label).toBe(lang === 'en' ? 'Copy text in image' : '复制图中文字');
        expect(featuredLabel(copy)).toBe(featuredLabel(action));
        expect(matchesAction(copy, 'fztzwz')).toBe(true);
      }
    } finally {
      i18n.setLocale(locale);
      clipboardStore.autoPaste = autoPaste;
    }
  });
  test('file actions use the copy time, locale and sanitized labels within the byte limit', () => {
    const text = { ...item, copiedAt: new Date(2026, 11, 17, 14, 2, 59).getTime() / 1000 };
    const image = { ...text, contentType: 'image' as const };
    expect(outputName(text, true)).toBe('文本 2026-12-17 14.02.txt');
    expect(outputName(image, false, true)).toBe('Screenshot 2026-12-17 14.02.jpg');
    expect(outputName({ ...image, label: 'CON' }, true)).toBe('截图 2026-12-17 14.02.png');
    expect(outputName({ ...text, label: ' .title: 1/2?\npage.. ' }, false)).toBe(
      'title - 12 page.txt'
    );
    expect(outputName({ ...text, label: 'a.TXT' }, false)).toBe('a.txt');
    expect(outputName({ ...image, label: '中'.repeat(100) }, false)).toBe('中'.repeat(83) + '.png');
    expect(actionGroups(image, null, host)[2].some((a) => 'preview' in a)).toBe(false);
    const files = { ...item, contentType: 'files' as const, content: '["/a/b.pdf"]' };
    expect(groups(files, null).flat()).not.toContain('copyFile');
  });
  test('multi-selection offers stitching only for two or more images alone', () => {
    const image = { ...item, contentType: 'image' as const };
    expect(
      selectionActions([image])
        .flat()
        .map((a) => a.id)
    ).not.toContain('stitch');
    expect(
      selectionActions([image, image])
        .flat()
        .map((a) => a.id)
    ).toEqual(['stitch', 'sequence', 'pin', 'delete']);
    expect(
      selectionActions([image, item])
        .flat()
        .map((a) => a.id)
    ).toEqual(['sequence', 'copyFile', 'pin', 'delete']);
  });
});

describe('text transformations', () => {
  test('formats and minifies valid JSON arrays or objects without changing strings or numbers', () => {
    const input = ' { "id": 9223372036854775807, "value": ["a \\"[] {}:,",{}] } ';
    const compact = '{"id":9223372036854775807,"value":["a \\"[] {}:,",{}]}';
    expect(formatJson(input, false)).toBe(compact);
    expect(formatJson(input, true)).toBe(
      '{\n  "id": 9223372036854775807,\n  "value": [\n    "a \\"[] {}:,",\n    {}\n  ]\n}'
    );
    for (const invalid of ['true', 'null', '123', '"[]"', '{} extra', '[1,]'])
      expect(ids(invalid)).not.toContain('formatJson');
    expect(ids('[]')).toEqual([]);
    for (const valid of [input, ' [1] ']) {
      const json = content(item, detail(valid)).find((action) => action.id === 'formatJson')!;
      expect(json.preview?.(0)).toBe(formatJson(valid, true));
      expect(json.preview?.(1)).toBe(formatJson(valid, false));
    }
  });
  test('only changed and distinct text results keep their original option IDs', () => {
    const choices = (text: string, id: string) =>
      content(item, detail(text)).find((a) => a.id === id)?.optionIds;
    expect(choices('a b', 'upper')).toEqual([0]);
    expect(choices('abc', 'upper')).toEqual([0, 2]);
    expect(choices('a\na', 'sort')).toEqual([1]);
    expect(choices('[1]', 'formatJson')).toEqual([0]);
    expect(choices('[\n  1\n]', 'formatJson')).toEqual([1]);
    expect(ids('中文')).toEqual(['split']);
    expect(ids('abc')).not.toContain('filename');
    expect(ids('a\nb')).not.toContain('sort');
    const long = content(item, detail('a\n'.repeat(100000)));
    expect(long.find((action) => action.id === 'sort')?.options).toHaveLength(2);
  });
  test('deduplicates in source order and sorts without dropping duplicates or final newline', () => {
    expect(transformLines('b\r\na\r\nb\r\n', false)).toBe('b\r\na\r\n');
    expect(transformLines('b\na\nb', true)).toBe('a\nb\nb');
    expect(transformLines('a\n\nb\n\nc', false)).toBe('a\n\nb\nc');
  });
  test('converts Latin case and preserves the rest of each word when capitalizing', () => {
    const actions = content(item, detail('éTé myAPI 中文'));
    expect(actions.find((a) => a.id === 'upper')?.preview?.()).toBe('ÉTÉ MYAPI 中文');
    expect(actions.find((a) => a.id === 'upper')?.preview?.(1)).toBe('été myapi 中文');
    expect(actions.find((a) => a.id === 'upper')?.preview?.(2)).toBe('ÉTé MyAPI 中文');
    expect(capitalizeWords("éTé myAPI 中文 don't re-do")).toBe("ÉTé MyAPI 中文 Don't Re-Do");
  });
  test('converts exact second and millisecond timestamps to local time', () => {
    const seconds = String(new Date(2024, 0, 2, 3, 4, 5).getTime() / 1000);
    expect(timestampDate(seconds)).toBe('2024-01-02 03:04:05');
    expect(timestampDate(seconds + '006')).toBe('2024-01-02 03:04:05.006');
    for (const invalid of [' ' + seconds, seconds + '0', seconds + 'ms', '123'])
      expect(timestampDate(invalid)).toBeNull();
  });
  test('creates safe names and cuts at a word or Unicode code point', () => {
    expect(fileName(' ..Learning to Search: A Survey\r\nof Neural Retrieval?.. ')).toBe(
      'Learning to Search - A Survey of Neural Retrieval'
    );
    expect(fileName('a/\\<>"|*?\0b')).toBe('ab');
    expect(fileName('CON.txt')).toBe('');
    expect(fileName('a'.repeat(250) + ' second')).toBe('a'.repeat(250));
    expect(fileName('中'.repeat(90))).toBe('中'.repeat(85));
  });
});
