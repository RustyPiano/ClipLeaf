import { expect, test } from 'bun:test';
import {
  addSelection,
  splitContent,
  splitModes,
  tableContent,
  trimmed,
  type Content,
} from '../../src/lib/split/model';
import { columnWidths, displayParts, numberGutterPx } from '../../src/lib/split/display';
import { clipboardTables } from './split-cases';

function values({ text, cells }: Content) {
  return cells.map(({ start, end }) => text.slice(start, end));
}

for (const sample of clipboardTables) {
  test(sample.source + ' plain text and cell boundaries', () => {
    const content = splitContent(sample.text);
    if (sample.source === 'Chrome' || sample.columns === 1) expect(content.columns).toBe(0);
    else {
      expect(values(content)).toEqual(sample.values);
      expect(splitModes(content).initial).toBe('cells');
    }
  });
}

test('ragged rows are ordinary text and trailing cell spaces survive', () => {
  expect(values(splitContent('a\tb\n1'))).toEqual([]);
  expect(values(splitContent(' 0 \t \t\t\n\n'))).toEqual([' 0 ', ' ', '', '']);
  expect(values(splitContent('a\tb\n\t\n'))).toEqual(['a', 'b', '', '']);
});

test('rank punctuation, trim pieces, and use manual selection for one line', () => {
  const text = ' a, b， ，c |d|e|f;g、h';
  const { modes, initial } = splitModes(splitContent(text));
  expect(initial).toBe('manual');
  expect([...modes.keys()]).toEqual(['pipe', 'comma', 'manual']);
  expect(modes.get('comma')?.map((p) => text.slice(p.start, p.end))).toEqual([
    'a',
    'b',
    'c |d|e|f;g、h',
  ]);
  expect([...splitModes(splitContent('a   b')).modes.keys()]).toEqual(['space', 'manual']);
  const lines = splitModes(splitContent(' a b \r\n \n c '));
  expect([...lines.modes.keys()]).toEqual(['lines', 'manual']);
  expect(lines.initial).toBe('lines');
  expect(lines.modes.get('lines')).toEqual([
    { start: 1, end: 4 },
    { start: 10, end: 11 },
  ]);
});

test('manual order survives crossing cells, replacing intersections and keeping adjacent spans', () => {
  const content = splitContent('A\tB\nC\tD');
  const [a, b, c, d] = content.cells;
  const span = trimmed(content.text, 0, 4)!;
  expect(span).toEqual({ start: 0, end: 3 });
  expect(trimmed('  ', 0, 2)).toBeNull();
  const ordered = addSelection([d, b, a, c], span);
  expect(ordered).toEqual([d, c, span]);
  expect(
    displayParts(content, ordered)
      .flat()
      .map((p) => [p.index, p.last])
  ).toEqual([
    [2, false],
    [2, true],
    [1, true],
    [0, true],
  ]);
});

test('ten thousand cells retain the final blank cell and original offsets', () => {
  const content = splitContent('a\t\n'.repeat(5000));
  expect(content.cells).toHaveLength(10000);
  expect(content.cells.at(-1)).toEqual({ start: 14999, end: 14999 });
});

test('a single-column table offers cells once', () => {
  const content: Content = {
    text: 'a\nb',
    columns: 1,
    cells: [
      { start: 0, end: 1 },
      { start: 2, end: 3 },
    ],
  };
  expect([...splitModes(content).modes.keys()]).toEqual(['cells', 'manual']);
});

test('column widths adapt within bounds and keep single columns compact', () => {
  const names = tableContent(['王小明', '李思雨', '欧阳修文'], 1);
  const [single] = columnWidths(names, true);
  expect(single).toBeGreaterThanOrEqual(168);
  expect(single).toBeLessThanOrEqual(220);

  const wide = splitContent('ID\tLong column\n1\t' + '很长的备注内容'.repeat(20));
  const [idWidth, noteWidth] = columnWidths(wide, true);
  expect(idWidth).toBeLessThan(noteWidth);
  expect(idWidth).toBeGreaterThanOrEqual(92);
  expect(noteWidth).toBe(240);
  expect(numberGutterPx(50)).toBe(34);
  expect(numberGutterPx(200)).toBe(42);
  expect(numberGutterPx(10000)).toBe(50);
});
