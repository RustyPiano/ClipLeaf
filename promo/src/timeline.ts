import {
  DOC_SLOTS,
  DOC_TEXT_LEFT,
  POLICY_BLOCK,
  QUICKBAR,
  ROUTE_BLOCK,
  TRAY_ICON,
  TRAY_MENU,
  WORLD,
  dockIconCenter,
  worldScale,
} from './layout';
import type { WindowId } from './story';
import { format, story } from './variant';

export type Action = { t: number; caps?: string[] } & (
  | { kind: 'cue' }
  | { kind: 'push'; clip: 'route' | 'policy' }
  | { kind: 'open' }
  | { kind: 'hide' }
  | { kind: 'press'; key: string }
  | { kind: 'compose'; text: string }
  | { kind: 'commit'; text: string }
  | { kind: 'click'; text: string }
);

const OPEN_CAPS = ['⇧', '⌘', 'V'];
const TYPING_START = 33.4;
const TYPING_GAPS = [0, 0.14, 0.33, 0.45, 0.61, 0.73, 0.88];
const COMMIT_TIME = 34.7;

function typingActions(): Action[] {
  const typing = story.typing;
  if ('compose' in typing) {
    return [
      ...typing.compose.map((text, index): Action => ({
        t: TYPING_START + TYPING_GAPS[index],
        kind: 'compose',
        text,
      })),
      { t: COMMIT_TIME, kind: 'commit', text: typing.commit, caps: ['空格'] },
    ];
  }
  const letters = [...typing.letters];
  if (letters.length > TYPING_GAPS.length) throw new Error('Search word is too long');
  return letters.map((text, index): Action => ({
    t: TYPING_START + TYPING_GAPS[index],
    kind: 'commit',
    text,
  }));
}

export const ACTIONS: Action[] = [
  { t: 4.3, kind: 'push', clip: 'route', caps: ['⌘', 'C'] },
  { t: 6.8, kind: 'cue', caps: ['⌘', 'V'] },
  { t: 9.5, kind: 'cue', caps: ['⌘', 'Z'] },
  { t: 10.4, kind: 'open', caps: OPEN_CAPS },
  { t: 12.3, kind: 'press', key: 'Enter', caps: ['↵'] },
  { t: 12.4, kind: 'hide' },
  { t: 20.0, kind: 'push', clip: 'policy', caps: ['⌘', 'C'] },
  { t: 22.3, kind: 'cue', caps: ['⌘', 'V'] },
  { t: 24.9, kind: 'cue', caps: ['⌘', 'Z'] },
  { t: 25.8, kind: 'open', caps: OPEN_CAPS },
  { t: 27.9, kind: 'click', text: story.mergeLabel },
  { t: 28.6, kind: 'press', key: 'Escape', caps: ['esc'] },
  { t: 28.65, kind: 'hide' },
  { t: 29.3, kind: 'cue', caps: ['⌘', 'V'] },
  { t: 32.3, kind: 'open', caps: OPEN_CAPS },
  ...typingActions(),
  { t: 36.0, kind: 'press', key: 'Shift+ArrowDown', caps: ['⇧', '↓'] },
  { t: 36.55, kind: 'press', key: 'Shift+ArrowDown', caps: ['⇧', '↓'] },
  { t: 37.7, kind: 'press', key: 'Enter', caps: ['↵'] },
  { t: 37.8, kind: 'hide' },
];

const CAPTION_TIMES: [number, number][] = [
  [7.1, 10.3],
  [10.9, 14.6],
  [22.6, 25.6],
  [26.2, 30.9],
  [32.8, 35.9],
  [36.0, 40.0],
  [41.7, 45.1],
];

export const CAPTIONS = CAPTION_TIMES.map(([start, end], index) => ({
  start,
  end,
  text: story.captions[index],
}));

export const END_CARD = {
  start: 45.4,
  name: 'ClipLeaf',
  ...story.endCard,
  url: 'clipleaf.app',
  command: 'brew install --cask rustypiano/tap/clipleaf',
};

export const QUICKBAR_SHOWN = [
  [10.4, 12.4],
  [25.8, 28.65],
  [32.3, 37.8],
];

const FOCUS_EVENTS: [number, WindowId][] = [
  [6.0, 'textedit'],
  [16.3, 'preview'],
  [21.7, 'textedit'],
];

const INITIAL_ORDER: WindowId[] = ['preview', 'textedit', 'safari'];

export function windowOrder(time: number): WindowId[] {
  const order = [...INITIAL_ORDER];
  for (const [start, id] of FOCUS_EVENTS) {
    if (time < start) break;
    order.splice(order.indexOf(id), 1);
    order.push(id);
  }
  return order;
}

export const DOC_EVENTS = {
  messyIn: 6.8,
  messyOut: 9.5,
  routeIn: 12.45,
  brokenIn: 22.3,
  brokenOut: 24.9,
  policyIn: 29.3,
  invoiceIn: 37.85,
};

export const CARETS: { start: number; end: number; slot: keyof typeof DOC_SLOTS }[] = [
  { start: 6.0, end: 6.8, slot: 'route' },
  { start: 9.5, end: 12.45, slot: 'route' },
  { start: 21.7, end: 22.3, slot: 'policy' },
  { start: 24.9, end: 29.3, slot: 'policy' },
  { start: 31.7, end: 37.85, slot: 'invoice' },
];

export const TRAY_OPEN = { start: 41.55, end: 44.7 };
export const DOCK_PRESS = 16.3;

export function clamp01(value: number): number {
  return Math.min(1, Math.max(0, value));
}

function minJerk(x: number): number {
  const u = clamp01(x);
  return u * u * u * (10 - 15 * u + 6 * u * u);
}

export function easeOut(x: number): number {
  return 1 - Math.pow(1 - clamp01(x), 4);
}

export function progress(time: number, start: number, duration: number): number {
  return clamp01((time - start) / duration);
}

export interface Point {
  x: number;
  y: number;
}

interface TextBlock {
  lines: string[];
  left: number;
  top: number;
  lineHeight: number;
  font: string;
  justifyWidth: number | null;
}

const BLOCKS: Record<'route' | 'policy', TextBlock> = {
  route: {
    lines: story.safari.routeLines,
    left: ROUTE_BLOCK.left,
    top: ROUTE_BLOCK.top,
    lineHeight: ROUTE_BLOCK.lineHeight,
    font: `${ROUTE_BLOCK.fontSize}px ${story.fonts.web}`,
    justifyWidth: null,
  },
  policy: {
    lines: story.preview.policyLines,
    left: POLICY_BLOCK.left,
    top: POLICY_BLOCK.top,
    lineHeight: POLICY_BLOCK.lineHeight,
    font: `${POLICY_BLOCK.fontSize}px ${story.fonts.pdf}`,
    justifyWidth: POLICY_BLOCK.columnWidth,
  },
};

const measureContext = document.createElement('canvas').getContext('2d')!;

function textWidth(text: string, font: string): number {
  measureContext.font = font;
  return measureContext.measureText(text).width;
}

function charOffset(block: TextBlock, lineIndex: number, count: number): number {
  const line = block.lines[lineIndex];
  const natural = textWidth(line.slice(0, count), block.font);
  if (block.justifyWidth === null || lineIndex === block.lines.length - 1) return natural;
  return (natural * block.justifyWidth) / textWidth(line, block.font);
}

interface SelectionRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export function selectionRects(kind: 'route' | 'policy', count: number): SelectionRect[] {
  const block = BLOCKS[kind];
  const rects: SelectionRect[] = [];
  let remaining = count;
  block.lines.forEach((line, index) => {
    if (remaining <= 0) return;
    const chars = Math.min(remaining, line.length);
    remaining -= chars;
    rects.push({
      left: block.left,
      top: block.top + index * block.lineHeight,
      width: charOffset(block, index, chars),
      height: block.lineHeight,
    });
  });
  return rects;
}

function blockStart(kind: 'route' | 'policy'): Point {
  const block = BLOCKS[kind];
  return { x: block.left - 1, y: block.top + block.lineHeight / 2 };
}

function blockEnd(kind: 'route' | 'policy'): Point {
  const block = BLOCKS[kind];
  const last = block.lines.length - 1;
  return {
    x: block.left + charOffset(block, last, block.lines[last].length) + 3,
    y: block.top + last * block.lineHeight + block.lineHeight / 2,
  };
}

function hitCount(kind: 'route' | 'policy', point: Point): number {
  const block = BLOCKS[kind];
  const row = Math.min(
    block.lines.length - 1,
    Math.max(0, Math.floor((point.y - block.top) / block.lineHeight))
  );
  let count = 0;
  for (let index = 0; index < row; index++) count += block.lines[index].length;
  const target = point.x - block.left;
  let column = 0;
  for (let index = 1; index <= block.lines[row].length; index++) {
    const distance = Math.abs(charOffset(block, row, index) - target);
    if (distance < Math.abs(charOffset(block, row, column) - target)) column = index;
  }
  return count + column;
}

const caretPoint = (slot: keyof typeof DOC_SLOTS): Point => ({
  x: DOC_TEXT_LEFT + 3,
  y: DOC_SLOTS[slot] + 14,
});

interface CursorMove {
  start: number;
  to: Point;
  duration?: number;
  drag?: 'route' | 'policy';
  bend?: number;
}

const CURSOR_START: Point = { x: 1040, y: 560 };

const MERGE_BUTTON: Point = {
  x: QUICKBAR.x + story.mergeButton.x,
  y: QUICKBAR.y + story.mergeButton.y,
};

const CURSOR_MOVES: CursorMove[] = [
  { start: 1.1, to: blockStart('route'), bend: 1 },
  { start: 2.35, to: blockEnd('route'), duration: 1.25, drag: 'route', bend: -0.5 },
  { start: 4.95, to: caretPoint('route'), bend: -1 },
  { start: 15.2, to: dockIconCenter('Preview'), bend: 1 },
  { start: 16.9, to: blockStart('policy'), bend: -1 },
  { start: 18.05, to: blockEnd('policy'), duration: 1.3, drag: 'policy', bend: 0.6 },
  { start: 20.7, to: caretPoint('policy'), bend: 1 },
  { start: 26.8, to: MERGE_BUTTON, bend: -1 },
  { start: 30.8, to: caretPoint('invoice'), bend: 1 },
  { start: 33.0, to: { x: QUICKBAR.x + QUICKBAR.width + 60, y: 520 }, bend: -1 },
  { start: 40.4, to: TRAY_ICON, bend: 1 },
  { start: 42.0, to: { x: TRAY_MENU.x + 120, y: TRAY_MENU.y + 104 }, duration: 0.45, bend: 0.3 },
  { start: 42.75, to: { x: TRAY_MENU.x + 132, y: TRAY_MENU.y + 128 }, duration: 0.4, bend: 0.3 },
  { start: 43.45, to: { x: TRAY_MENU.x + 126, y: TRAY_MENU.y + 152 }, duration: 0.4, bend: 0.3 },
  { start: 44.6, to: { x: WORLD.width - 420, y: 420 }, bend: -1 },
];

export const DRAGS = [
  { kind: 'route' as const, down: 2.25, up: 3.7 },
  { kind: 'policy' as const, down: 17.95, up: 19.45 },
];

export const CLICKS = [6.0, 16.3, 21.7, 27.9, 31.7, 41.5];

function moveDuration(from: Point, to: Point): number {
  const distance = Math.hypot(to.x - from.x, to.y - from.y);
  return 0.32 + 0.13 * Math.log2(distance / 24 + 1);
}

interface Segment extends CursorMove {
  from: Point;
  duration: number;
}

const SEGMENTS: Segment[] = (() => {
  let from = CURSOR_START;
  return CURSOR_MOVES.map((move) => {
    const segment = { ...move, from, duration: move.duration ?? moveDuration(from, move.to) };
    from = move.to;
    return segment;
  });
})();

function along(segment: Segment, value: number): Point {
  const dx = segment.to.x - segment.from.x;
  const dy = segment.to.y - segment.from.y;
  const distance = Math.hypot(dx, dy) || 1;
  const overshoot = segment.drag ? 0 : Math.min(12, distance * 0.022);
  const mainShare = overshoot > 0 ? 0.86 : 1;
  const normalX = -dy / distance;
  const normalY = dx / distance;
  const bend = (segment.bend ?? 0) * Math.min(46, distance * 0.07);
  if (value <= mainShare) {
    const u = minJerk(value / mainShare);
    const arc = Math.sin(Math.PI * u) * bend;
    const reach = 1 + overshoot / distance;
    return {
      x: segment.from.x + dx * u * reach + normalX * arc,
      y: segment.from.y + dy * u * reach + normalY * arc,
    };
  }
  const settle = minJerk((value - mainShare) / (1 - mainShare));
  const extra = (overshoot / distance) * (1 - settle);
  return { x: segment.to.x + dx * extra, y: segment.to.y + dy * extra };
}

function idleDrift(time: number): Point {
  return {
    x: 0.7 * Math.sin(time * 1.3) + 0.4 * Math.sin(time * 3.1 + 1.2),
    y: 0.6 * Math.sin(time * 1.1 + 0.5) + 0.3 * Math.sin(time * 2.7 + 2.1),
  };
}

export function cursorAt(time: number): Point {
  let position = CURSOR_START;
  let moving = false;
  for (const segment of SEGMENTS) {
    if (time < segment.start) break;
    const value = (time - segment.start) / segment.duration;
    position = value >= 1 ? segment.to : along(segment, value);
    moving = value < 1;
  }
  const pressed = DRAGS.some((drag) => time >= drag.down && time <= drag.up);
  if (moving || pressed) return position;
  const drift = idleDrift(time);
  return { x: position.x + drift.x, y: position.y + drift.y };
}

export function dragCount(kind: 'route' | 'policy', time: number): number {
  const drag = DRAGS.find((entry) => entry.kind === kind)!;
  if (time < drag.down) return 0;
  const segment = SEGMENTS.find((entry) => entry.drag === kind)!;
  const value = Math.min(1, Math.max(0, (time - segment.start) / segment.duration));
  return hitCount(kind, along(segment, value));
}

interface Camera {
  x: number;
  y: number;
  scale: number;
}

interface Shot {
  x: number;
  y: number;
  width: number;
  height: number;
}

const FULL: Shot = {
  x: WORLD.width / 2,
  y: WORLD.height / 2,
  width: WORLD.width,
  height: WORLD.height,
};
const ON_QUICKBAR: Shot = {
  x: QUICKBAR.x + QUICKBAR.width / 2,
  y: QUICKBAR.y + QUICKBAR.height / 2,
  width: QUICKBAR.width + 20,
  height: WORLD.height / 1.36,
};
const ON_SAFARI: Shot = { x: 530, y: 360, width: 760, height: WORLD.height / 1.5 };
const ON_PREVIEW: Shot = { x: 520, y: 420, width: 600, height: WORLD.height / 1.5 };
const ON_TRAY: Shot = { x: 1300, y: 200, width: 420, height: WORLD.height / 1.6 };
const onSlot = (slot: keyof typeof DOC_SLOTS): Shot => ({
  x: DOC_TEXT_LEFT + 301,
  y: DOC_SLOTS[slot] + 40,
  width: 660,
  height: WORLD.height / 1.4,
});

const CAMERA_MOVES: { start: number; duration: number; to: Shot }[] = [
  { start: 0.8, duration: 1.3, to: ON_SAFARI },
  { start: 4.9, duration: 1.2, to: onSlot('route') },
  { start: 10.3, duration: 1.0, to: ON_QUICKBAR },
  { start: 12.5, duration: 1.0, to: onSlot('route') },
  { start: 14.9, duration: 1.1, to: FULL },
  { start: 16.6, duration: 1.1, to: ON_PREVIEW },
  { start: 20.6, duration: 1.0, to: onSlot('policy') },
  { start: 25.7, duration: 1.0, to: ON_QUICKBAR },
  { start: 28.8, duration: 0.9, to: onSlot('policy') },
  { start: 32.2, duration: 1.0, to: ON_QUICKBAR },
  { start: 37.9, duration: 1.0, to: onSlot('invoice') },
  { start: 40.2, duration: 1.2, to: ON_TRAY },
  { start: 44.8, duration: 0.8, to: FULL },
];

export const WORLD_TO_SCREEN = worldScale(format);
const VISIBLE = {
  width: format.screen.width / WORLD_TO_SCREEN,
  height: format.screen.height / WORLD_TO_SCREEN,
};

function cameraFor(shot: Shot): Camera {
  const scale = Math.max(1, Math.min(VISIBLE.width / shot.width, VISIBLE.height / shot.height));
  const halfWidth = VISIBLE.width / 2 / scale;
  const halfHeight = VISIBLE.height / 2 / scale;
  return {
    scale,
    x: Math.min(WORLD.width - halfWidth, Math.max(halfWidth, shot.x)),
    y: Math.min(WORLD.height - halfHeight, Math.max(halfHeight, shot.y)),
  };
}

export function cameraAt(time: number): Camera {
  let camera = cameraFor(FULL);
  for (const move of CAMERA_MOVES) {
    if (time < move.start) break;
    const value = minJerk((time - move.start) / move.duration);
    const target = cameraFor(move.to);
    camera = {
      x: camera.x + (target.x - camera.x) * value,
      y: camera.y + (target.y - camera.y) * value,
      scale: camera.scale + (target.scale - camera.scale) * value,
    };
  }
  return camera;
}

export function composingAt(time: number): string {
  let text = '';
  for (const action of ACTIONS) {
    if (action.t > time) break;
    if (action.kind === 'compose') text = action.text;
    if (action.kind === 'commit' || action.kind === 'hide') text = '';
  }
  return text;
}
