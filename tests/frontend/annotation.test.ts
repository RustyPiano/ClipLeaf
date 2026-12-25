import { expect, test } from 'bun:test';
import { draw, textBounds } from '../../src/lib/annotation/canvas';
import {
  arrowGeometry,
  bounds,
  commit,
  constrain,
  defaultView,
  fit,
  history,
  hitTest,
  limitPan,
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
  type TextShape,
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
  const enlarged = zoom(view, pointer, 20, view);
  expect(enlarged.scale).toBe(2 * view.scale);
  const pan = limitPan({ ...enlarged, x: 100000, y: -100000 }, box, 532, 432);
  expect(toScreen({ x: box.x, y: box.y + box.height }, pan)).toEqual({ x: 16, y: 416 });
});

test('long images fill the short side from their start and can still shrink to fit', () => {
  const insets = { left: 22, right: 22, top: 4, bottom: 20 };
  const phone = { x: 0, y: 0, width: 1290, height: 8000 };
  const tall = defaultView(phone, 468, 424, insets, 1);
  expect(tall.scale).toBeCloseTo(424 / 1290);
  expect({ x: tall.x, y: tall.y }).toEqual({ x: 22, y: 4 });
  const whole = fit(phone, 468, 424, insets, 1);
  expect(whole.scale).toBeCloseTo(400 / 8000);
  expect(zoom(tall, { x: 200, y: 200 }, 0.01, whole)).toEqual(whole);
  expect(zoom(whole, { x: 200, y: 200 }, 1000, whole).scale).toBe(8);
  const wide = defaultView({ x: 0, y: 0, width: 9000, height: 600 }, 468, 424, insets, 1);
  expect(wide.scale).toBeCloseTo(400 / 600);
  expect({ x: wide.x, y: wide.y }).toEqual({ x: 22, y: 4 });
  const photo = { x: 0, y: 0, width: 1920, height: 1080 };
  expect(defaultView(photo, 468, 424, insets, 1)).toEqual(fit(photo, 468, 424, insets, 1));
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

test('line width scales with the longest side while font sizes stay fixed', () => {
  expect(metrics(box)).toEqual({ line: 2, font: 8 });
  expect(metrics({ ...box, width: 480 })).toEqual({ line: 3, font: 12 });
  expect(metrics({ ...box, height: 3840 })).toEqual({ line: 21, font: 96 });
});

test('multiline bounds include glyph overhang and the full contrasting stroke', () => {
  const text: TextShape = { type: 'text', at: { x: 20, y: 30 }, color: 'red', text: 'j\n字' };
  const ctx = {
    measureText: () => ({
      width: 18,
      actualBoundingBoxLeft: 2,
      actualBoundingBoxRight: 19,
      actualBoundingBoxAscent: 14,
      actualBoundingBoxDescent: 15,
    }),
  } as unknown as CanvasRenderingContext2D;
  const area = textBounds(ctx, text, 20);
  expect(area.x).toBeCloseTo(16.6);
  expect(area.y).toBeCloseTo(27.1);
  expect(area.width).toBeCloseTo(23.8);
  expect(area.height).toBeCloseTo(56.8);
});

test('drawing outlines text before filling and resets line width after arrows and text', () => {
  const operations: string[] = [];
  const ctx = {
    drawImage() {},
    beginPath() {},
    lineTo() {},
    closePath() {},
    stroke() {
      operations.push('stroke ' + ctx.lineWidth);
    },
    fill() {
      operations.push('fill');
    },
    strokeText() {
      operations.push(String(ctx.strokeStyle));
      expect(ctx.lineWidth).toBeCloseTo(2.8);
    },
    fillText() {
      operations.push('text');
    },
    strokeRect() {
      operations.push('rect ' + ctx.lineWidth);
    },
  } as unknown as CanvasRenderingContext2D;
  const image = { naturalWidth: 800, naturalHeight: 600 } as HTMLImageElement;
  const points = [
    { x: 0, y: 0 },
    { x: 200, y: 100 },
  ];
  const texts = (['red', 'blue', 'yellow', 'black'] as const).map<TextShape>((color) => ({
    type: 'text',
    at: points[0],
    color,
    text: 'Test',
  }));
  draw(ctx, image, {
    crop: null,
    shapes: [
      { type: 'arrow', points, color: 'red' },
      rect,
      ...texts,
      { type: 'pen', points, color: 'black' },
    ],
  });
  expect(ctx.lineJoin).toBe('round');
  expect(operations).toEqual([
    'stroke 0.48',
    'fill',
    'rect 4',
    '#fff',
    'text',
    '#fff',
    'text',
    'rgba(0,0,0,0.75)',
    'text',
    '#fff',
    'text',
    'stroke 4',
  ]);
});

test('solid arrows taper and shrink the entire outline together below 13.2 line widths', () => {
  const start = { x: 0, y: 0 };
  for (const length of [300, 132, 66, 1, 0.1]) {
    const tip = { x: length, y: 0 };
    const { points, radius } = arrowGeometry([start, tip], 10);
    const unit = Math.min(10, length / 13.2);
    expect(points[3]).toEqual(tip);
    expect(points[0].y - points[6].y).toBeCloseTo(0.8 * unit);
    expect(points[1].y - points[5].y).toBeCloseTo(2.4 * unit);
    expect(points[2].y - points[4].y).toBeCloseTo(6.6 * unit);
    expect(length - points[2].x).toBeCloseTo(6 * unit);
    expect(points[2].x).toBeGreaterThan(length / 2);
    expect(radius).toBeLessThan(0.1 * unit);
    const arrow: Shape = { type: 'arrow', points: [start, tip], color: 'red' };
    const wing = { x: length - 5 * unit, y: 2.5 * unit };
    expect(hitTest([arrow], wing, 0, 10, () => box)).toBe(0);
    expect(hitTest([arrow], { ...wing, y: 4 * unit }, 0, 10, () => box)).toBe(-1);
  }
  expect(arrowGeometry([start, start], 10)).toEqual({ points: [start], radius: 0 });
});

test('arrow bounds include the wings and hit testing follows the filled outline with tolerance', () => {
  const arrow: Shape = {
    type: 'arrow',
    color: 'yellow',
    points: [
      { x: 0, y: 0 },
      { x: 200, y: 0 },
    ],
  };
  const hit = (x: number, y: number, tolerance = 0) =>
    hitTest([arrow], { x, y }, tolerance, 10, () => box);
  expect(hit(10, 8)).toBe(-1);
  expect(hit(130, 10)).toBe(0);
  expect(hit(150, 16)).toBe(0);
  expect(hit(138, 28)).toBe(-1);
  expect(hit(138, 28, 2)).toBe(0);
  expect(hit(190, 25, 2)).toBe(-1);
  const area = bounds(arrow, 10, () => box);
  expect(area.y).toBeLessThanOrEqual(-33);
  expect(area.y + area.height).toBeGreaterThanOrEqual(33);
  const origin = arrow.points[0];
  const tip = { x: 0, y: -150 };
  const resized = transform(arrow, area, 1, arrow.points[1], tip, box);
  const moved = transform(
    resized,
    bounds(resized, 10, () => box),
    -1,
    origin,
    { x: 50, y: 200 },
    box
  );
  expect(moved).toMatchObject({
    points: [
      { x: 50, y: 200 },
      { x: 50, y: 50 },
    ],
  });
  expect(hitTest([moved], { x: 73, y: 100 }, 0, 10, () => box)).toBe(0);
  expect(bounds(moved, 10, () => box).width).toBeCloseTo(area.height);
});
