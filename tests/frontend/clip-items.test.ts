import { describe, expect, test } from 'bun:test';
import {
  applyClipboardChanged,
  comparePinOrder,
  clipText,
  decodeFilePaths,
  describeClip,
  clipTextPreview,
  fileBasename,
  fileDirname,
  formatClipTime,
  getPinnedDisplayItems,
  getRecentDisplayItems,
  highlightSegments,
  isSingleUrl,
  looksLikeCode,
  matchesClipFilter,
  parseColorValue,
} from '../../src/lib/utils/clip-items';
import { formatBytes } from '../../src/lib/utils/format-bytes';
import type { ClipItem } from '../../src/lib/types';

function clip(overrides: Partial<ClipItem>): ClipItem {
  return {
    id: 'clip-1',
    content: 'hello',
    contentType: 'text',
    timestamp: 100,
    isPinned: false,
    pinOrder: null,
    label: null,
    sourceApp: null,
    sourceUrl: null,
    sourceDevice: null,
    copiedAt: null,
    hasHtml: false,
    contentBytes: 5,
    fileCount: 0,
    isLink: false,
    ...overrides,
  };
}

describe('clip item helpers', () => {
  test('reads UTF-8 text content', () => {
    expect(clipText(clip({ content: 'ClipLeaf 文本' }), '[empty]')).toBe('ClipLeaf 文本');
  });

  test('incrementally inserts a new recent item at the top', () => {
    const existing = clip({ id: 'old', timestamp: 10 });
    const incoming = clip({ id: 'new', timestamp: 20 });

    const next = applyClipboardChanged({
      recentItems: [existing],
      pinnedItems: [],
      incoming,
    });

    expect(next.recentItems.map((item) => item.id)).toEqual(['new', 'old']);
    expect(next.pinnedItems).toEqual([]);
  });

  test('replaces an existing item with the authoritative incoming copy', () => {
    const existing = clip({
      id: 'pinned',
      isPinned: true,
      pinOrder: 2,
      label: 'favorite',
      timestamp: 10,
    });

    const repinned = applyClipboardChanged({
      recentItems: [],
      pinnedItems: [existing],
      incoming: clip({ id: 'pinned', isPinned: true, pinOrder: 1, timestamp: 20 }),
    });
    expect(repinned.pinnedItems).toHaveLength(1);
    expect(repinned.pinnedItems[0].timestamp).toBe(20);
    expect(repinned.recentItems).toEqual([]);

    const incoming = clip({
      id: 'pinned',
      isPinned: false,
      pinOrder: null,
      label: null,
      timestamp: 20,
    });

    const next = applyClipboardChanged({
      recentItems: [],
      pinnedItems: [existing],
      incoming,
    });

    expect(next.pinnedItems).toEqual([]);
    expect(next.recentItems).toHaveLength(1);
    expect(next.recentItems[0]).toMatchObject({
      id: 'pinned',
      isPinned: false,
      pinOrder: null,
      label: null,
      timestamp: 20,
    });
  });

  test('sorts pinned items by explicit pin order with unnumbered items last', () => {
    const items = [
      clip({ id: 'later-no-order', isPinned: true, pinOrder: null, timestamp: 30 }),
      clip({ id: 'second', isPinned: true, pinOrder: 2, timestamp: 20 }),
      clip({ id: 'first', isPinned: true, pinOrder: 1, timestamp: 10 }),
    ];

    expect(items.toSorted(comparePinOrder).map((item) => item.id)).toEqual([
      'first',
      'second',
      'later-no-order',
    ]);
  });

  test('keeps backend tie order when a favorite is copied again', () => {
    const first = clip({ id: 'a', isPinned: true, pinOrder: 1, timestamp: 1 });
    const second = { ...first, id: 'b', timestamp: 2 };
    const result = applyClipboardChanged({
      recentItems: [],
      pinnedItems: [first, second],
      incoming: first,
    });
    expect(result.pinnedItems).toEqual([first, second]);
  });

  test('history display includes pinned and recent items ordered by timestamp', () => {
    const items = getRecentDisplayItems({
      activeSearchQuery: '',
      searchResults: [],
      recentItems: [clip({ id: 'recent', timestamp: 20 })],
      pinnedItems: [
        clip({ id: 'pinned-new', isPinned: true, pinOrder: 2, timestamp: 30 }),
        clip({ id: 'pinned-old', isPinned: true, pinOrder: 1, timestamp: 10 }),
      ],
    });

    expect(items.map((item) => item.id)).toEqual(['pinned-new', 'recent', 'pinned-old']);
  });

  test('history search display includes pinned matches', () => {
    const items = getRecentDisplayItems({
      activeSearchQuery: 'needle',
      searchResults: [
        clip({ id: 'recent-match', timestamp: 20 }),
        clip({ id: 'pinned-match', isPinned: true, pinOrder: 1, timestamp: 10 }),
      ],
      recentItems: [],
      pinnedItems: [],
    });

    expect(items.map((item) => item.id)).toEqual(['recent-match', 'pinned-match']);
  });
});

test('file previews decode JSON without splitting newlines inside one filename', () => {
  const paths = ['/tmp/one\ntwo.txt', '/tmp/quoted"name.txt'];
  const item = {
    contentType: 'files',
    content: JSON.stringify(paths),
  } as ClipItem;
  expect(decodeFilePaths(item)).toEqual(paths);
});

describe('file path display helpers', () => {
  test('fileBasename splits on both POSIX and Windows separators', () => {
    expect(fileBasename('/tmp/report.pdf')).toBe('report.pdf');
    expect(fileBasename('C:\\Users\\me\\report.docx')).toBe('report.docx');
    expect(fileBasename('report.pdf')).toBe('report.pdf');
    expect(fileBasename('/tmp/dir/')).toBe('dir');
    expect(fileBasename('C:\\dir\\')).toBe('dir');
  });

  test('fileDirname returns the directory part or empty for bare names', () => {
    expect(fileDirname('/tmp/report.pdf')).toBe('/tmp');
    expect(fileDirname('C:\\Users\\me\\report.docx')).toBe('C:\\Users\\me');
    expect(fileDirname('report.pdf')).toBe('');
    expect(fileDirname('/report.pdf')).toBe('');
  });

  test('file kind follows directory metadata regardless of filename extension', () => {
    const file = clip({ contentType: 'files', fileCount: 1, content: JSON.stringify(['LICENSE']) });
    expect(describeClip(file, '').kind).toBe('file');
    expect(describeClip({ ...file, content: JSON.stringify(['archive.zip']) }, '', true).kind).toBe(
      'folder'
    );
  });
});

describe('row display helpers', () => {
  test('only code-like text uses the monospace font and URLs are classified as links', () => {
    for (const code of [
      '{ "a": 1 }',
      '{}',
      '[]',
      '[1, 2, 3]',
      '[{"id": 1}]',
      '["one", "two"]',
      '[true, false, null]',
      clipTextPreview(JSON.stringify(Array(4000).fill(0))),
      '<div class="note">Hello</div>',
      '<ns:item id="1" />',
      '<?xml version="1.0"?><root/>',
      '$ npm install',
      'bun run check && bun test',
      'a || b',
      'x => x + 1',
      'std::io',
      '  indented()',
      'const x = 1;',
      'const x = 1',
      'let x = 1',
      'import x from "y"',
      'SELECT * FROM t',
      'select id from users',
      'SELECT id, name\nFROM users',
      'def f():',
      'class Foo {',
      'import os',
      'from pathlib import Path',
      'pub async fn run() {',
      '    if (ready) {\n      start();\n    }',
      '    total += price;\n    return total;',
      'for name in names:\n    print(name)',
      '.note {\n  color: red;\n}',
    ])
      expect(looksLikeCode(code)).toBe(true);
    for (const nonCode of [
      'https://example.com/a',
      'Keep common actions close.',
      '周会纪要：确认搜索体验。',
      'a | b is fine',
      '{{称呼}}，你好',
      'Let me know if you have questions',
      '[重要] 明天十点开会',
      '[TODO] call Bob',
      '[1] See the attached notes.',
      '  明早十点开会',
      '\t明早十点开会',
      '$500 预算',
      'Class starts at 9',
      'Import duties rose; prices followed',
      'Select a seat before Friday',
      'Select a seat from the list',
      '<重要> 请查收',
      '  明早十点开会。\n  请带好材料。',
      'Meeting notes\n\tPlease bring your notes.\n\tWe start at ten.',
      'Please keep this sentence;',
      'let me know;',
      'import duties rose;',
      'class starts at 9;',
      'select a seat;',
      'If you agree:',
      'Return it by Friday',
      'From now on, import duties apply',
    ])
      expect(looksLikeCode(nonCode)).toBe(false);
    expect(isSingleUrl('https://example.com/a')).toBe(true);
    expect(isSingleUrl('visit https://example.com/a now')).toBe(false);
  });

  test('parses hex, rgb, and hsl colors into normalized formats', () => {
    expect(parseColorValue('#3b82f6')).toEqual({
      css: 'rgb(59, 130, 246)',
      hex: '#3B82F6',
      rgb: 'rgb(59, 130, 246)',
      hsl: 'hsl(217, 91%, 60%)',
    });
    expect(parseColorValue('#fff')?.hex).toBe('#FFFFFF');
    expect(parseColorValue('rgb(255, 0, 0)')?.hex).toBe('#FF0000');
    expect(parseColorValue('hsl(120, 100%, 50%)')?.hex).toBe('#00FF00');
    expect(parseColorValue('not-a-color')).toBeNull();
    expect(parseColorValue('rgb(300, 0, 0)')).toBeNull();
  });

  test('keeps backend rank in both panels even when pin order and timestamps differ', () => {
    const searchResults = [
      clip({ id: 'label', timestamp: 1, isPinned: true, pinOrder: 9 }),
      clip({ id: 'body', timestamp: 8 }),
      clip({ id: 'phonetic', timestamp: 9, isPinned: true, pinOrder: 1 }),
    ];
    const state = { activeSearchQuery: 'wj', searchResults, recentItems: [], pinnedItems: [] };
    expect(getRecentDisplayItems(state)).toEqual(searchResults);
    expect(getPinnedDisplayItems(state).map((item) => item.id)).toEqual(['label', 'phonetic']);
  });

  test('renders UTF-16 ranges without changing the original spelling or matching dates', () => {
    expect(
      highlightSegments('𠮷Ａ 中文和文件名', [
        [2, 6],
        [7, 10],
      ])
    ).toEqual([
      { text: '𠮷', match: false },
      { text: 'Ａ 中文', match: true },
      { text: '和', match: false },
      { text: '文件名', match: true },
    ]);
    expect(highlightSegments('Safari · 昨天', [[0, 6]])).toEqual([
      { text: 'Safari', match: true },
      { text: ' · 昨天', match: false },
    ]);
    expect(highlightSegments('昨天', [])).toEqual([{ text: '昨天', match: false }]);
  });

  test('clips full-text ranges at template boundaries without moving subsequent hits', () => {
    expect(
      highlightSegments(
        '{{客户}}您好',
        [
          [1, 6],
          [8, 14],
          [20, 24],
        ],
        { offset: 4 }
      )
    ).toEqual([
      { text: '{{', match: true },
      { text: '客户', match: false },
      { text: '}}您好', match: true },
    ]);
  });

  test('limits the list excerpt before a match and filters by type', () => {
    expect(
      highlightSegments('请使用 Paratera 的 API 生成图片，保存到本地并返回', [[27, 29]], {
        maxLeadingChars: 6,
      })
    ).toEqual([
      { text: '…图片，保存到', match: false },
      { text: '本地', match: true },
      { text: '并返回', match: false },
    ]);
    expect(highlightSegments('short 本地', [[6, 8]], { maxLeadingChars: 6 })[0]).toEqual({
      text: 'short ',
      match: false,
    });
    const urlItem = clip({ content: '…/tail-of-a-long-link', isLink: true });
    const textItem = clip({ content: 'plain note' });
    const imgItem = clip({ contentType: 'image', content: '', imageVersion: 'photo' });
    expect(matchesClipFilter(urlItem, 'link')).toBe(true);
    expect(describeClip(urlItem, '').kind).toBe('link');
    expect(matchesClipFilter(textItem, 'link')).toBe(false);
    expect(matchesClipFilter(imgItem, 'image')).toBe(true);
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(2048)).toBe('2.0 KB');
  });

  test('clipTextPreview truncates on UTF-8 character boundaries without replacement chars', () => {
    const text = 'a' + '中'.repeat(2000);
    const encoded = clipTextPreview(text);
    const decoded = clipText(clip({ content: encoded }), '');
    expect(decoded.includes('\uFFFD')).toBe(false);
    const byteLength = new TextEncoder().encode(decoded).length;
    expect(byteLength).toBeLessThanOrEqual(4096);
    expect(byteLength).toBeGreaterThan(4090);
  });

  test('clip times get coarser with age', () => {
    const labels = { justNow: 'now', minutesAgo: (n: number) => `${n}m`, yesterday: 'Yesterday' };
    const now = new Date(2026, 8, 30, 15, 0).getTime();
    const at = (...args: [number, number, number, number, number]) =>
      formatClipTime(new Date(...args).getTime(), now, 'en-US', labels);
    expect(at(2026, 8, 30, 14, 59)).toBe('1m');
    expect(at(2026, 8, 30, 9, 5)).toMatch(/^9:05\sAM$/);
    expect(at(2026, 8, 29, 23, 30)).toMatch(/^Yesterday 11:30\sPM$/);
    expect(formatClipTime(new Date(2026, 8, 30, 9, 5).getTime(), now, 'zh-CN', labels)).toBe(
      '09:05'
    );
    expect(at(2026, 8, 1, 12, 0)).toBe('Sep 1');
    expect(at(2025, 11, 31, 12, 0)).toBe('Dec 31, 2025');
  });
});
