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
  listActions,
  featuredActions,
  runQuickAction,
  menuActions,
  selectionActions,
  contextualActions,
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
const host = { detail() {}, editLabel() {}, selectMultiple() {}, more() {}, filter() {} };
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
    imageUrl: null,
    imageText: [],
    truncated: false,
    originalText: null,
    removedTracking: [],
    reportSites: [],
    reportParams: [],
    cleanedText: null,
    hasPhotos: false,
  };
}
function ids(text: string) {
  return listActions(item, detail(text), host).map((action) => action.id);
}

describe('QuickBar actions', () => {
  test('only complete favorites offer literal use immediately after paste', () => {
    const favorite = { ...item, isPinned: true, hasHtml: true };
    const full = detail('const message = "{{称呼}}";');
    const actions = listActions(favorite, full, host);
    const paste = actions.findIndex((action) => action.id === 'paste');
    expect(actions[paste + 1].id).toBe('literal');
    expect(selectionActions([favorite], full).map((action) => action.id)).toContain('literal');
    expect(matchesAction(actions[paste + 1], 'yyzt')).toBe(true);
    expect(actions.filter((action) => action.shortcut === 'Alt+Enter')).toHaveLength(1);
    expect(
      menuActions(favorite, host)
        .flat()
        .some((action) => action.id === 'literal')
    ).toBe(false);
    expect(
      listActions(favorite, { ...full, truncated: true }, host).some(
        (action) => action.id === 'literal'
      )
    ).toBe(false);
    expect(
      listActions({ ...favorite, contentBytes: 1048577 }, full, host).some(
        (action) => action.id === 'literal'
      )
    ).toBe(false);
    expect(ids(full.text)).not.toContain('literal');
  });

  test('menu groups management actions and hides inapplicable formats and edits', () => {
    expect(
      menuActions({ ...item, hasHtml: true }, host)
        .flat()
        .map((a) => a.id)
    ).toEqual([
      'paste',
      'copy',
      'format',
      'pin',
      'edit',
      'label',
      'selectMultiple',
      'more',
      'delete',
    ]);
    expect(
      menuActions({ ...item, contentBytes: 1048577 }, host)
        .flat()
        .map((a) => a.id)
    ).toEqual(['paste', 'copy', 'pin', 'label', 'selectMultiple', 'more', 'delete']);
  });
  test('image actions start with annotation and only offer restore on edited images', () => {
    const image = { ...item, contentType: 'image' as const };
    expect(
      menuActions(image, host)
        .flat()
        .map((a) => a.id)
    ).toEqual(['paste', 'copy', 'pin', 'annotate', 'label', 'selectMultiple', 'more', 'delete']);
    for (const hasAnnotation of [true, false]) {
      const ids = listActions({ ...image, hasAnnotation }, null, host).map((a) => a.id);
      expect(ids.filter((id) => id === 'annotate')).toHaveLength(1);
      expect(ids.slice(0, ids.indexOf('paths'))).toEqual(
        hasAnnotation ? ['annotate', 'restoreImage'] : ['annotate']
      );
    }
  });
  test('lists only available transformations in table order, including optional source URL', () => {
    const actions = listActions(
      { ...item, sourceUrl: 'https://example.org/' },
      detail('b\na'),
      host
    );
    expect(actions.map((a) => a.id)).toEqual([
      'joinLines',
      'filename',
      'sourceUrl',
      'unique',
      'sort',
      'upper',
      'lower',
      'capitalize',
      'split',
      'copyFile',
      'saveFile',
      'view',
      'paste',
      'copy',
      'pin',
      'edit',
      'label',
      'delete',
    ]);
    expect(actions[2].preview?.()).toBe('b\na\nhttps://example.org/');
    expect(ids('没有英文')).not.toContain('upper');
    expect(ids('123\n')).not.toContain('unique');
    expect(ids('one')).not.toContain('sourceUrl');
    expect(
      listActions(item, { ...detail('abc'), truncated: true }, host).some((a) => a.compareOriginal)
    ).toBe(false);
  });
  test('featured actions follow type and context priorities and stop at three', () => {
    const link = { ...item, isLink: true, hasHtml: true };
    const full = {
      ...detail('https://example.org/?utm_source=mail'),
      cleanedText: 'https://example.org/',
    };
    const actions = featuredActions(link, full, host);
    expect(actions.map((action) => action.id)).toEqual(['open', 'cleanLinks', 'qr']);
    expect(actions[0].preview).toBeUndefined();
    expect(featuredActions(link, full, host, { table: true }).map((action) => action.id)).toEqual([
      'open',
      'cleanLinks',
      'split',
    ]);
    expect(
      featuredActions(item, { ...detail('A\nB'), cleanedText: 'A' }, host, { table: true }).map(
        (action) => action.id
      )
    ).toEqual(['cleanLinks', 'split', 'joinLines']);
    expect(featuredActions(item, detail('{"n":42}'), host).map((action) => action.id)).toEqual([
      'formatJson',
    ]);
    expect(featuredActions(item, { ...full, truncated: true }, host)).toEqual([]);
    expect(featuredActions(item, null, host)).toEqual([]);
  });

  test('featured previews open by id and direct actions use the first available option', () => {
    const opened: (string | undefined)[] = [];
    const target = { ...host, more: (id?: string) => opened.push(id) };
    const [open, clean, qr] = featuredActions(
      { ...item, isLink: true },
      { ...detail('https://example.org/?utm_source=mail'), cleanedText: 'https://example.org/' },
      target
    );
    const [reveal] = featuredActions(
      { ...item, contentType: 'files' },
      { ...detail(''), contentType: 'files', filePaths: ['/a', '/b'] },
      target
    );
    const run = (_mode: string, value: string) => opened.push(value);
    runQuickAction(clean, target);
    runQuickAction(qr, target);
    runQuickAction({ ...open, run }, target);
    runQuickAction({ ...reveal, run }, target);
    expect(opened).toEqual(['cleanLinks', 'qr', '', '/a']);
  });

  test('split respects the preview limit, pinyin and contextual priorities', () => {
    const full = detail('Alpha\n\nBravo');
    const actions = listActions(item, full, host);
    const split = actions.find((a) => a.id === 'split')!;
    expect(matchesAction(split, 'chaifenzhantie')).toBe(true);
    expect(
      listActions(item, { ...full, previewTruncated: true }, host).some((a) => a.id === 'split')
    ).toBe(false);
    const context = (text: string, table = false) =>
      contextualActions(item, detail(text), undefined, host.detail, table)[0]?.id;
    expect(context(full.text)).toBe('split');
    expect(context('Alpha\nBravo')).toBe('joinLines');
    expect(context('Alpha\nBravo', true)).toBe('split');
    expect(context('{"foo":\n\n42}')).toBeUndefined();
    expect(
      contextualActions(item, { ...full, cleanedText: 'plain' }, undefined, host.detail, true)[0].id
    ).toBe('cleanLinks');
  });

  test('pinyin matches full names and initials in either locale', () => {
    const previous = i18n.locale;
    try {
      for (const locale of ['zh-CN', 'en'] as const) {
        i18n.setLocale(locale);
        const actions = listActions(item, detail('test'), host);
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
    const raw = listActions(link, tracked, host);
    expect(raw.slice(0, 6).map((a) => a.id)).toEqual([
      'open',
      'qr',
      'cleanLinks',
      'sourceUrl',
      'copyFile',
      'saveFile',
    ]);
    expect(raw.find((a) => a.id === 'cleanLinks')?.compareOriginal).toBe(true);
    const cleaned = listActions(
      link,
      { ...detail(tracked.cleanedText), originalText: tracked.text },
      host
    );
    expect(cleaned.slice(0, 7).map((a) => a.id)).toEqual([
      'open',
      'qr',
      'original',
      'report',
      'sourceUrl',
      'copyFile',
      'saveFile',
    ]);
    expect(cleaned.find((a) => a.id === 'original')?.compareOriginal).toBeFalsy();
    expect(ids('https://example.org/')).not.toContain('filename');
  });
  test('JSON, colors and timestamps start with their own actions only', () => {
    const json = '{\n  "language": "English"\n}';
    for (const [text, expected] of [
      [json, ['formatJson', 'compactJson']],
      ['[1,2,3]', ['formatJson', 'compactJson']],
      ['#abc', ['hex', 'rgb', 'hsl']],
      ['rgb(18, 52, 86)', ['hex', 'rgb', 'hsl']],
      ['1735793445', ['date']],
      ['1735793445000', ['date']],
    ] as const) {
      const actions = ids(text);
      expect(actions.slice(0, actions.indexOf('copyFile'))).toEqual(expected);
    }
    expect(contextualActions(item, detail(json))).toHaveLength(0);
    expect(ids('Text with {"key":1}')).toContain('upper');
  });
  test('filenames accept 500 Unicode characters and reject longer text', () => {
    for (const character of ['a', '中', '𠮷']) {
      expect(ids(character.repeat(500))).toContain('filename');
      expect(ids(character.repeat(501))).not.toContain('filename');
    }
    expect(ids('a'.repeat(501))).toContain('upper');
  });
  test('context prioritizes tracking cleanup and photos, and limits link actions', () => {
    const tracked = { ...detail('a\nb'), cleanedText: 'a' };
    expect(contextualActions(item, tracked)[0].id).toBe('cleanLinks');
    const actions = listActions({ ...item, sourceUrl: 'https://example.org/' }, tracked, host);
    expect(actions.slice(0, 6).map((a) => a.id)).toEqual([
      'joinLines',
      'filename',
      'sourceUrl',
      'cleanLinks',
      'unique',
      'sort',
    ]);
    const link = { ...item, isLink: true };
    expect(listActions(link, detail('https://a.co'), host).map((a) => a.id)).toContain('qr');
    expect(
      listActions(link, detail('https://a.co/' + 'x'.repeat(2000)), host).map((a) => a.id)
    ).not.toContain('qr');
    const files = { ...item, contentType: 'files' as const };
    const photo = {
      ...detail('/a.png'),
      contentType: files.contentType,
      filePaths: ['/a.png'],
      hasPhotos: true,
    };
    expect(featuredActions(files, photo, host).map((action) => action.id)).toEqual([
      'withoutLocation',
      'reveal',
    ]);
    expect(contextualActions(files, photo)[0].id).toBe('withoutLocation');
    expect(listActions(files, photo, host).some((a) => a.compareOriginal)).toBe(false);
    expect(
      listActions(files, photo, host)
        .slice(0, 3)
        .map((a) => a.id)
    ).toEqual(['reveal', 'paths', 'withoutLocation']);
  });
  test('only recognized images offer the full text after annotation in the configured mode', () => {
    const image = { ...item, contentType: 'image' as const };
    const data = { ...detail(''), contentType: image.contentType };
    expect(listActions(image, null, host)[1].id).toBe('paths');
    expect(listActions(image, data, host)[1].id).toBe('paths');
    data.imageText = ['报价  A', '第二行'].map((text) => ({ text, segments: [] }));
    expect(featuredActions(image, data, host).map((action) => action.id)).toEqual(['imageText']);
    const locale = i18n.locale;
    const autoPaste = clipboardStore.autoPaste;
    try {
      for (const lang of ['zh-CN', 'en'] as const) {
        i18n.setLocale(lang);
        clipboardStore.autoPaste = true;
        const [, action, next] = listActions(image, data, host);
        expect(action.label).toBe(lang === 'en' ? 'Paste text in image' : '粘贴图中文字');
        expect(action.preview?.()).toBe('报价  A\n第二行');
        expect(action.take).toBe('default');
        expect(next.id).toBe('paths');
        clipboardStore.autoPaste = false;
        const copy = listActions(image, data, host)[1];
        expect(copy.label).toBe(lang === 'en' ? 'Copy text in image' : '复制图中文字');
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
    expect(
      listActions(image, null, host)
        .slice(0, 6)
        .map((a) => a.id)
    ).toEqual(['annotate', 'paths', 'compress', 'scan', 'copyFile', 'saveFile']);
    expect(
      listActions({ ...item, contentType: 'files' }, null, host).map((a) => a.id)
    ).not.toContain('copyFile');
  });
  test('multi-selection offers stitching only for two or more images alone', () => {
    const image = { ...item, contentType: 'image' as const };
    expect(selectionActions([image]).map((a) => a.id)).not.toContain('stitch');
    expect(selectionActions([image, image]).map((a) => a.id)).toEqual([
      'stitch',
      'sequence',
      'pin',
      'delete',
    ]);
    expect(selectionActions([image, item]).map((a) => a.id)).toEqual([
      'merge',
      'sequence',
      'row',
      'column',
      'pin',
      'delete',
    ]);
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
    for (const valid of [input, '[]', ' [1] ']) expect(ids(valid)).toContain('compactJson');
  });
  test('deduplicates in source order and sorts without dropping duplicates or final newline', () => {
    expect(transformLines('b\r\na\r\nb\r\n', false)).toBe('b\r\na\r\n');
    expect(transformLines('b\na\nb', true)).toBe('a\nb\nb');
    expect(transformLines('a\n\nb\n\nc', false)).toBe('a\n\nb\nc');
  });
  test('converts Latin case and preserves the rest of each word when capitalizing', () => {
    const actions = listActions(item, detail('éTé myAPI 中文'), host);
    expect(actions.find((a) => a.id === 'upper')?.preview?.()).toBe('ÉTÉ MYAPI 中文');
    expect(actions.find((a) => a.id === 'lower')?.preview?.()).toBe('été myapi 中文');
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
