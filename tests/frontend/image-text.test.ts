import { expect, test } from 'bun:test';
import {
  imageSelection,
  imageTextBands,
  imageTextLayout,
  imageWord,
  nearestSegment,
} from '../../src/lib/utils/image-text';

const segment = (start: number, end: number, x: number, y: number) => ({
  start,
  end,
  x,
  y,
  width: 0.2,
  height: 0.1,
});

const lines = [
  {
    text: 'A  𠀀Ｂ',
    segments: [segment(0, 1, 0, 0), segment(3, 5, 0.4, 0), segment(5, 6, 0.6, 0)],
  },
  {
    text: '报价  Done',
    segments: [segment(0, 1, 0, 0.3), segment(1, 2, 0.2, 0.3), segment(4, 8, 0.5, 0.3)],
  },
];

test('selects whole segments in reading order with original spaces and UTF-16 offsets', () => {
  const layout = imageTextLayout(lines);
  expect(imageSelection(layout, 1, 1).text).toBe('𠀀');
  expect(imageSelection(layout, 0, 1).text).toBe('A  𠀀');
  expect(imageSelection(layout, 1, 4).text).toBe('𠀀Ｂ\n报价');
  expect(imageSelection(layout, 5, 1)).toEqual({ first: 1, last: 5, text: '𠀀Ｂ\n报价  Done' });
});

test('maps half-open matches across lines and partial words, skipping spaces', () => {
  const layout = imageTextLayout(lines, [
    [1, 3],
    [5, 8],
    [12, 14],
  ]);
  expect(layout.segments.map((s) => s.matched)).toEqual([false, false, true, true, false, true]);
});

test('drag endpoints snap to the closest rectangle in display pixels', () => {
  const { segments } = imageTextLayout(lines);
  const bounds = { left: 25, top: 10, width: 500, height: 100 } as DOMRect;
  expect(nearestSegment(segments, bounds, 265, 13)).toBe(1);
  expect(nearestSegment(segments, bounds, 362, 79)).toBe(5);
  expect(nearestSegment(segments, bounds, 0, 0)).toBe(0);
});

test('joins adjacent segments of one line into a single band', () => {
  const { segments } = imageTextLayout(lines);
  const bands = imageTextBands(segments, (_, index) => index !== 1 && index !== 5);
  expect(bands.map(({ row, x, right }) => [row, x, right])).toEqual([
    [0, 0, 0.2],
    [0, 0.6, 0.8],
    [1, 0, 0.4],
  ]);
});

test('double click takes the whole word, including Chinese words split into characters', () => {
  const layout = imageTextLayout(lines);
  expect(imageWord(layout, 3)).toEqual({ first: 3, last: 4, text: '报价' });
  expect(imageWord(layout, 5).text).toBe('Done');
});
