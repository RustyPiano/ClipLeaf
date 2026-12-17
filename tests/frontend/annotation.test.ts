import { expect, test } from 'bun:test';
import {
  commit,
  constrain,
  fit,
  history,
  hitTest,
  metrics,
  pixels,
  redo,
  resize,
  toImage,
  toScreen,
  transform,
  undo,
  zoom,
  type Shape,
} from '../../src/lib/annotation/model';

const box = { x: 10, y: 20, width: 100, height: 60 };
const rect: Shape = { type: 'rect', rect: box, color: 'red' };

test('cropped coordinates round trip and zoom keeps the pointer fixed', () => {
  const view = fit(box, 532, 432);
  expect(toScreen({ x: 60, y: 50 }, view)).toEqual({ x: 266, y: 216 });
  const pointer = { x: 76, y: 98 };
  const image = toImage(pointer, view);
  expect(toScreen(image, zoom(view, pointer, 2, view))).toEqual(pointer);
  expect(zoom(view, pointer, 0.1, view)).toEqual(view);
});

test('hollow strokes, solid text and masks, topmost shape and arrowhead', () => {
  const hit = (shapes: Shape[], x = 50, y = 50) => hitTest(shapes, { x, y }, 2, 2, () => box);
  const pen: Shape = {
    type: 'pen',
    color: 'blue',
    points: [
      { x: 10, y: 20 },
      { x: 110, y: 20 },
      { x: 110, y: 80 },
    ],
  };
  const mask: Shape = { type: 'mask', color: 'black', rect: box };
  const text: Shape = { type: 'text', color: 'red', at: box, text: '字' };
  expect(hit([rect, pen])).toBe(-1);
  expect(hit([rect, pen], 50, 22)).toBe(1);
  expect(hit([rect, pen], 12, 50)).toBe(0);
  expect(hit([mask, rect])).toBe(0);
  expect(hit([mask, text])).toBe(1);
  expect(
    hit(
      [
        {
          type: 'arrow',
          points: [
            { x: 0, y: 0 },
            { x: 100, y: 0 },
          ],
          color: 'red',
        },
      ],
      90,
      5
    )
  ).toBe(0);
});

test('undo and redo restore entire gestures, new edits discard redo', () => {
  const start = history({ crop: null, shapes: [] });
  const first = commit(start, { crop: null, shapes: [rect] });
  const second = commit(first, { crop: box, shapes: [rect] });
  expect(undo(undo(second)).current).toEqual(start.current);
  expect(redo(undo(second)).current).toEqual(second.current);
  const changed = commit(undo(second), { crop: box, shapes: [] });
  expect(redo(changed).current).toEqual(changed.current);
});

test('shift locks squares and 45 degree arrows in either direction', () => {
  const start = { x: 10, y: 10 };
  expect(constrain(start, { x: 0, y: 13 }, 'rect')).toEqual({ x: 0, y: 20 });
  const arrow = constrain(start, { x: -3, y: 0 }, 'arrow');
  expect(arrow.x).toBeCloseTo(arrow.y);
  expect(arrow.x).toBeLessThan(0);
  expect(constrain(start, { x: 23, y: 11 }, 'arrow').y).toBeCloseTo(10);
});

test('crop can expand again and masks cover complete pixels', () => {
  expect(resize(box, 4, { x: 50, y: 0 })).toEqual({ ...box, y: 0, height: 80 });
  expect(resize(box, 5, { x: 130, y: 45 })).toEqual({ ...box, width: 120 });
  expect(pixels({ x: 4.3, y: 1.9, width: 5.9, height: 7.2 })).toEqual({
    x: 4,
    y: 1,
    width: 7,
    height: 9,
  });
  const image = { x: 0, y: 0, width: 500, height: 300 };
  expect(
    transform({ ...rect, type: 'mask' }, box, -1, { x: 20, y: 30 }, { x: 23.4, y: 34.9 }, image)
  ).toMatchObject({ rect: { ...box, x: 13, y: 25 } });
  expect(
    transform({ ...rect, type: 'mask' }, box, -1, { x: 20, y: 30 }, { x: 0, y: 300 }, image)
  ).toMatchObject({ rect: { ...box, x: 0, y: 240 } });
});

test('small and 4K screenshots retain readable strokes at chat width', () => {
  for (const width of [480, 3840]) {
    const { line, font } = metrics({ ...box, width });
    expect((line * 480) / width).toBe(2);
    expect((font * 480) / width).toBe(12);
  }
});
