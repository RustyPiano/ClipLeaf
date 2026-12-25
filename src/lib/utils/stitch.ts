const MAX_PIXELS = 32_000_000;

type Size = { width: number; height: number };

export function stitchLayout(sizes: Size[], horizontal: boolean, align: boolean) {
  const items = sizes.map(({ width, height }) =>
    horizontal ? { side: height, length: width } : { side: width, length: height }
  );
  const full = Math.max(...items.map((item) => item.side));
  if (align) {
    for (const item of items) {
      const length = Math.floor((item.length * full * 2 + item.side) / (item.side * 2));
      item.length = Math.max(1, length);
      item.side = full;
    }
  }
  const total = items.reduce((sum, item) => sum + item.length, 0);
  let limit = full;
  if (full * total > MAX_PIXELS) {
    limit = Math.max(1, Math.floor(Math.sqrt((MAX_PIXELS * full) / total)));
    for (const item of items) {
      item.side = Math.max(1, Math.floor((item.side * limit) / full));
      item.length = Math.max(1, Math.floor((item.length * limit) / full));
    }
  }
  let start = 0;
  const rects = items.map(({ side, length }) => {
    const offset = Math.floor((limit - side) / 2);
    const rect = horizontal
      ? { x: start, y: offset, width: length, height: side }
      : { x: offset, y: start, width: side, height: length };
    start += length;
    return rect;
  });
  return {
    width: horizontal ? start : limit,
    height: horizontal ? limit : start,
    rects,
    percent: limit < full ? Math.min(99, Math.round((limit / full) * 100)) : 100,
  };
}
