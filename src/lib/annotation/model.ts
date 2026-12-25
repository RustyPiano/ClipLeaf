export type Point = { x: number; y: number };
export type Rect = Point & { width: number; height: number };
export const colors = { red: '#ef392d', yellow: '#f7b400', blue: '#3071f4', black: '#171717' };
export type Color = keyof typeof colors;
export type TextShape = { type: 'text'; at: Point; text: string; color: Color };
export type Shape =
  | { type: 'rect' | 'mask'; rect: Rect; color: Color }
  | { type: 'arrow' | 'pen'; points: Point[]; color: Color }
  | TextShape;
export type AnnotationDocument = { shapes: Shape[]; crop: Rect | null };
export type Tool = Shape['type'] | 'crop' | 'select';
export type View = Point & { scale: number };
export type Insets = { left: number; top: number; right: number; bottom: number };

export function history(current: AnnotationDocument) {
  return { past: [] as AnnotationDocument[], current, future: [] as AnnotationDocument[] };
}

type History = ReturnType<typeof history>;

export function commit(state: History, current: AnnotationDocument): History {
  if (current === state.current) return state;
  return { past: [...state.past, state.current], current, future: [] };
}

export function undo({ past, current, future }: History): History {
  if (!past.length) return { past, current, future };
  return { past: past.slice(0, -1), current: past[past.length - 1], future: [...future, current] };
}

export function redo({ past, current, future }: History): History {
  if (!future.length) return { past, current, future };
  return {
    past: [...past, current],
    current: future[future.length - 1],
    future: future.slice(0, -1),
  };
}

export function replace(doc: AnnotationDocument, index: number, shape: Shape | null) {
  const shapes = doc.shapes.slice();
  if (shape) shapes[index] = shape;
  else shapes.splice(index, 1);
  return { ...doc, shapes };
}

export function metrics({ width, height }: Rect) {
  const side = Math.max(width, height);
  return { line: Math.max(2, Math.round(side / 180)), font: Math.max(8, Math.round(side / 40)) };
}

const margin = { left: 16, top: 16, right: 16, bottom: 16 };

export function fit(
  area: Rect,
  width: number,
  height: number,
  insets: Insets = margin,
  limit = Infinity
): View {
  const scale = Math.min(
    limit,
    Math.max(1, width - insets.left - insets.right) / area.width,
    Math.max(1, height - insets.top - insets.bottom) / area.height
  );
  return limitPan({ scale, x: 0, y: 0 }, area, width, height, insets);
}

export function defaultView(
  area: Rect,
  width: number,
  height: number,
  insets: Insets = margin,
  limit = Infinity,
  fillLimit = Infinity
): View {
  const whole = fit(area, width, height, insets, limit);
  const innerWidth = Math.max(1, width - insets.left - insets.right);
  const innerHeight = Math.max(1, height - insets.top - insets.bottom);
  const long =
    area.width * whole.scale < innerWidth / 3 || area.height * whole.scale < innerHeight / 3;
  if (!long) return whole;
  const fill = Math.max(innerWidth / area.width, innerHeight / area.height);
  const scale = Math.max(whole.scale, Math.min(Math.max(1, whole.scale), fill, fillLimit));
  return limitPan({ scale, x: Infinity, y: Infinity }, area, width, height, insets);
}

export function toImage(point: Point, view: View) {
  return { x: (point.x - view.x) / view.scale, y: (point.y - view.y) / view.scale };
}

export function toScreen(point: Point, view: View) {
  return { x: point.x * view.scale + view.x, y: point.y * view.scale + view.y };
}

export function zoom(view: View, center: Point, factor: number, minimum: View) {
  const scale = Math.min(view.scale * factor, maximumScale(minimum));
  if (scale < minimum.scale * 1.02) return minimum;
  const origin = toImage(center, view);
  return { scale, x: center.x - origin.x * scale, y: center.y - origin.y * scale };
}

export function maximumScale(minimum: View) {
  return Math.max(8, minimum.scale * 2);
}

export function limitPan(
  view: View,
  area: Rect,
  width: number,
  height: number,
  insets: Insets = margin
): View {
  const { scale } = view;
  const w = area.width * scale;
  const h = area.height * scale;
  const spaceX = width - insets.left - insets.right - w;
  const spaceY = height - insets.top - insets.bottom - h;
  const left = insets.left - area.x * scale;
  const top = insets.top - area.y * scale;
  return {
    scale,
    x: spaceX >= 0 ? left + spaceX / 2 : clamp(view.x, left + spaceX, left),
    y: spaceY >= 0 ? top + spaceY / 2 : clamp(view.y, top + spaceY, top),
  };
}

export function constrain(start: Point, end: Point, type: 'rect' | 'arrow'): Point {
  const dx = end.x - start.x;
  const dy = end.y - start.y;
  if (type === 'rect') {
    const side = Math.max(Math.abs(dx), Math.abs(dy));
    return { x: start.x + (dx < 0 ? -side : side), y: start.y + (dy < 0 ? -side : side) };
  }
  const step = Math.PI / 4;
  const angle = Math.round(Math.atan2(dy, dx) / step) * step;
  const length = Math.hypot(dx, dy);
  return { x: start.x + length * Math.cos(angle), y: start.y + length * Math.sin(angle) };
}

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

export function inside(p: Point, r: Rect) {
  return p.x >= r.x && p.y >= r.y && p.x <= r.x + r.width && p.y <= r.y + r.height;
}

export function bounded(p: Point, r: Rect) {
  return { x: clamp(p.x, r.x, r.x + r.width), y: clamp(p.y, r.y, r.y + r.height) };
}

export function rectangle(a: Point, b: Point): Rect {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    width: Math.abs(a.x - b.x),
    height: Math.abs(a.y - b.y),
  };
}

export function pixels(r: Rect): Rect {
  const x = Math.floor(r.x);
  const y = Math.floor(r.y);
  return { x, y, width: Math.ceil(r.x + r.width) - x, height: Math.ceil(r.y + r.height) - y };
}

export function bounds(shape: Shape, line: number, measure: (shape: TextShape) => Rect): Rect {
  if ('rect' in shape) return shape.rect;
  if (shape.type === 'text') return measure(shape);
  const { points, radius } =
    shape.type === 'arrow'
      ? arrowGeometry(shape.points, line)
      : { points: shape.points, radius: 0 };
  const first = points[0];
  let left = first.x,
    top = first.y,
    right = first.x,
    bottom = first.y;
  for (const p of points) {
    left = Math.min(left, p.x);
    top = Math.min(top, p.y);
    right = Math.max(right, p.x);
    bottom = Math.max(bottom, p.y);
  }
  return {
    x: left - radius,
    y: top - radius,
    width: right - left + radius * 2,
    height: bottom - top + radius * 2,
  };
}

export function handles(rect: Rect, edges = false): Point[] {
  const { x, y, width, height } = rect;
  const right = x + width,
    bottom = y + height;
  const corners = [
    { x, y },
    { x: right, y },
    { x: right, y: bottom },
    { x, y: bottom },
  ];
  if (edges)
    corners.push(
      { x: x + width / 2, y },
      { x: right, y: y + height / 2 },
      { x: x + width / 2, y: bottom },
      { x, y: y + height / 2 }
    );
  return corners;
}

export function resize(r: Rect, handle: number, p: Point) {
  const opposite = handles(r)[(handle + 2) % 4];
  const rect = rectangle(opposite, p);
  if (handle === 4 || handle === 6) return { ...rect, x: r.x, width: r.width };
  if (handle === 5 || handle === 7) return { ...rect, y: r.y, height: r.height };
  return rect;
}

export function transform(
  shape: Shape,
  box: Rect,
  handle: number,
  start: Point,
  end: Point,
  image: Rect
): Shape {
  const dx = end.x - start.x,
    dy = end.y - start.y;
  const move = (p: Point) => ({ x: p.x + dx, y: p.y + dy });
  if (shape.type === 'text') return { ...shape, at: move(shape.at) };
  if (handle < 0) {
    if ('points' in shape) return { ...shape, points: shape.points.map(move) };
    const rect = { ...box, ...move(box) };
    if (shape.type === 'mask') {
      rect.x = clamp(Math.round(rect.x), 0, image.width - box.width);
      rect.y = clamp(Math.round(rect.y), 0, image.height - box.height);
    }
    return { ...shape, rect };
  }
  if (shape.type === 'arrow') {
    const points = shape.points.slice();
    points[handle] = end;
    return { ...shape, points };
  }
  const rect = resize(box, handle, end);
  if ('rect' in shape) return { ...shape, rect: shape.type === 'mask' ? pixels(rect) : rect };
  const points = shape.points.map((p) => ({
    x: rect.x + (box.width ? ((p.x - box.x) * rect.width) / box.width : 0),
    y: rect.y + (box.height ? ((p.y - box.y) * rect.height) / box.height : 0),
  }));
  return { ...shape, points };
}

function distance(p: Point, a: Point, b: Point) {
  const dx = b.x - a.x,
    dy = b.y - a.y;
  const t = clamp(((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy || 1), 0, 1);
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy);
}

export function arrowGeometry([tail, tip]: Point[], line: number) {
  const dx = tip.x - tail.x;
  const dy = tip.y - tail.y;
  const length = Math.hypot(dx, dy);
  if (!length) return { points: [tail], radius: 0 };
  const unit = Math.min(line, length / (6 * 2.2));
  const x = (dx / length) * unit;
  const y = (dy / length) * unit;
  const base = { x: tip.x - 6 * x, y: tip.y - 6 * y };
  const offset = (p: Point, width: number) => ({ x: p.x - y * width, y: p.y + x * width });
  return {
    points: [
      offset(tail, 0.4),
      offset(base, 1.2),
      offset(base, 3.3),
      tip,
      offset(base, -3.3),
      offset(base, -1.2),
      offset(tail, -0.4),
    ],
    radius: unit * 0.06,
  };
}

function hitsArrow(p: Point, ends: Point[], line: number, tolerance: number) {
  const { points, radius } = arrowGeometry(ends, line);
  let within = false;
  let a = points[points.length - 1];
  for (const b of points) {
    if (distance(p, a, b) <= tolerance + radius) return true;
    if (a.y > p.y !== b.y > p.y && p.x < a.x + ((p.y - a.y) * (b.x - a.x)) / (b.y - a.y))
      within = !within;
    a = b;
  }
  return within;
}

export function hitTest(
  shapes: Shape[],
  p: Point,
  tolerance: number,
  line: number,
  measure: (shape: TextShape) => Rect
) {
  for (let i = shapes.length - 1; i >= 0; i--) {
    const shape = shapes[i];
    if (shape.type === 'text' || shape.type === 'mask') {
      if (inside(p, bounds(shape, line, measure))) return i;
      continue;
    }
    const near = (a: Point, b: Point) => distance(p, a, b) <= tolerance + line / 2;
    if (shape.type === 'rect') {
      const corners = handles(shape.rect);
      if (corners.some((a, index) => near(a, corners[(index + 1) % 4]))) return i;
    } else if (shape.type === 'arrow') {
      if (hitsArrow(p, shape.points, line, tolerance)) return i;
    } else if (shape.type === 'pen') {
      const points = shape.points;
      if (points.some((a, index) => index > 0 && near(points[index - 1], a))) return i;
    }
  }
  return -1;
}
