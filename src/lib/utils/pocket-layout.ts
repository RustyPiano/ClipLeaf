import type { PocketRect } from '$lib/types';

export const HOME: PocketRect = { x: 124, y: 278, width: 180, height: 180 };
export const CELL = { width: 84, height: 96 };
export const HEADER = 40;
export const FOOTER = 42;
export const VISIBLE_ROWS = 3;
const WINDOW = { width: 428, height: 736 };
const SHADOW = 24;
const EDGE = 12;
const PHONE = { width: 180, height: 56, gap: 8 };
const THUMB = 60;
const PILE = [
  { x: 0, y: 0, angle: 0 },
  { x: -5, y: -2, angle: 7 },
  { x: 6, y: -1, angle: -6 },
];

export function grid(count: number) {
  const columns = Math.min(Math.max(count, 1), 3);
  const rows = Math.ceil(count / columns);
  return { columns, rows, overflow: Math.max(rows - VISIBLE_ROWS, 0) * CELL.height };
}

export function cardSize(count: number, expanded: boolean) {
  if (!expanded) return { width: HOME.width, height: HOME.height };
  const { columns, rows } = grid(count);
  return {
    width: Math.max(HOME.width, columns * CELL.width + 28),
    height: HEADER + Math.min(rows, VISIBLE_ROWS) * CELL.height + FOOTER,
  };
}

function between(value: number, low: number, high: number) {
  return Math.min(Math.max(value, low), high);
}

export function resizeCard(
  from: PocketRect,
  size: { width: number; height: number },
  area: PocketRect,
  phoneShown: boolean
): PocketRect {
  const below = phoneShown ? PHONE.height + PHONE.gap : 0;
  const x = between(
    from.x + from.width / 2 - size.width / 2,
    area.x + EDGE,
    area.x + area.width - EDGE - size.width
  );
  const y = between(from.y, area.y + EDGE, area.y + area.height - EDGE - below - size.height);
  return {
    x: between(x, SHADOW, WINDOW.width - SHADOW - size.width),
    y: between(y, SHADOW, WINDOW.height - SHADOW - PHONE.height - PHONE.gap - size.height),
    ...size,
  };
}

export function phoneRect(card: PocketRect): PocketRect {
  return {
    x: card.x + (card.width - PHONE.width) / 2,
    y: card.y + card.height + PHONE.gap,
    width: PHONE.width,
    height: PHONE.height,
  };
}

export function pileSpot(depth: number, spread: number, scale: number) {
  const spot = PILE[Math.min(depth, PILE.length - 1)];
  return {
    x: spot.x * spread,
    y: 78 + spot.y,
    angle: spot.angle * (1 + (spread - 1) * 0.35),
    scale,
    visible: depth < PILE.length,
  };
}

export function gridSpot(index: number, count: number, longestSide: number) {
  const { columns } = grid(count);
  return {
    x: (index % columns) * CELL.width - (columns * CELL.width) / 2 + CELL.width / 2,
    y: HEADER + Math.floor(index / columns) * CELL.height + 38,
    angle: 0,
    scale: THUMB / longestSide,
    visible: true,
  };
}
