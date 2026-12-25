import { expect, test } from 'bun:test';
import { stitchLayout } from '../../src/lib/utils/stitch';

const size = (width: number, height: number) => ({ width, height });
const mixed = [size(1290, 2796), size(1920, 1080), size(80, 40)];
const sizes = (layout: ReturnType<typeof stitchLayout>) =>
  layout.rects.map(({ width, height }) => [width, height]);

test('stitch layout matches the backend formula', () => {
  const vertical = stitchLayout(mixed, false, true);
  expect(vertical).toMatchObject({ width: 1920, height: 6201, percent: 100 });
  expect(sizes(vertical)).toEqual([
    [1920, 4161],
    [1920, 1080],
    [1920, 960],
  ]);
  const original = stitchLayout(mixed, false, false);
  expect(original).toMatchObject({ width: 1920, height: 3916, percent: 100 });
  expect(original.rects[2]).toEqual({ x: 920, y: 3876, width: 80, height: 40 });
  const horizontal = stitchLayout(mixed, true, true);
  expect(horizontal).toMatchObject({ width: 11644, height: 2747, percent: 98 });
  expect(sizes(horizontal)).toEqual([
    [1267, 2747],
    [4883, 2747],
    [5494, 2747],
  ]);
});

test('oversized results shrink to the pixel limit without gaps', () => {
  const phones = stitchLayout(Array(12).fill(size(1290, 2796)), false, true);
  expect(phones).toMatchObject({ width: 1109, height: 28836, percent: 86 });
  for (const [index, rect] of phones.rects.entries())
    expect(rect).toEqual({ x: 0, y: index * 2403, width: 1109, height: 2403 });
});
