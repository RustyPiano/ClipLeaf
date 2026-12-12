import {
  DOC_SLOTS,
  DOC_TEXT_LEFT,
  MESSAGES,
  MESSAGES_INPUT,
  MESSAGES_SIDEBAR,
  POLICY_BLOCK,
  QUICKBAR,
  ROUTE_BLOCK,
  TRAY_ICON,
  TRAY_MENU,
  WORLD,
  dockIconCenter,
  worldScale,
} from './layout';
import { QR_SHOT } from './schedule';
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
  | { kind: 'click'; text: string; selector?: string }
);

const OPEN_CAPS = ['⇧', '⌘', 'V'];
const TYPING_START = 21.9;
const TYPING_GAPS = [0, 0.14, 0.33, 0.45, 0.61, 0.73, 0.88];
const COMMIT_TIME = 23.2;

function typingActions(): Action[] {
  const typing = story.typing;
  if ('compose' in typing) {
    return [
      ...typing.compose.map((text, index): Action => ({
        t: TYPING_START + TYPING_GAPS[index],
        kind: 'compose',
        text,
      })),
      { t: COMMIT_TIME, kind: 'commit', text: typing.commit },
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
  { t: 0.45, kind: 'push', clip: 'route', caps: ['⌘', 'C'] },
  { t: 1.8, kind: 'cue', caps: ['⌘', 'V'] },
  { t: 3.45, kind: 'cue', caps: ['⌘', 'Z'] },
  { t: 4.5, kind: 'open', caps: OPEN_CAPS },
  { t: 6.3, kind: 'press', key: 'Enter', caps: ['↵'] },
  { t: 6.4, kind: 'hide' },
  { t: 11.9, kind: 'push', clip: 'policy', caps: ['⌘', 'C'] },
  { t: 13.6, kind: 'cue', caps: ['⌘', 'V'] },
  { t: 15.0, kind: 'cue', caps: ['⌘', 'Z'] },
  { t: 15.6, kind: 'open', caps: OPEN_CAPS },
  { t: 17.4, kind: 'click', text: story.mergeLabel },
  { t: 17.9, kind: 'press', key: 'Escape' },
  { t: 17.95, kind: 'hide' },
  { t: 18.3, kind: 'cue', caps: ['⌘', 'V'] },
  { t: 21.4, kind: 'open', caps: OPEN_CAPS },
  ...typingActions(),
  { t: 24.4, kind: 'press', key: 'Shift+ArrowDown', caps: ['⇧', '↓'] },
  { t: 24.95, kind: 'press', key: 'Shift+ArrowDown', caps: ['⇧', '↓'] },
  { t: 25.9, kind: 'press', key: 'Enter', caps: ['↵'] },
  { t: 26, kind: 'hide' },
  { t: 31.1, kind: 'open', caps: OPEN_CAPS },
  { t: 32, kind: 'click', text: story.favoritesLabel, selector: 'button[aria-pressed]' },
  { t: 33.7, kind: 'press', key: 'Enter', caps: ['↵'] },
  { t: 33.8, kind: 'hide' },
  { t: 34.7, kind: 'cue', caps: ['↵'] },
  { t: 36, kind: 'open', caps: OPEN_CAPS },
  { t: 36.9, kind: 'click', text: story.linksFilter, selector: '.qb-filter-pill' },
  { t: 38, kind: 'click', text: '', selector: `button[aria-label="${story.showQrLabel}"]` },
  { t: 40, kind: 'press', key: 'Escape' },
  { t: 40.05, kind: 'hide' },
];

const CAPTION_TIMES: [number, number][] = [
  [2, 4],
  [4.7, 7.9],
  [13.8, 17.3],
  [17.4, 20.5],
  [22, 24.5],
  [24.6, 27.4],
  [31.5, 35.9],
  [36.4, 39.9],
  [37 + QR_SHOT, 39.3 + QR_SHOT],
  [40.1 + QR_SHOT, 43.8 + QR_SHOT],
];

export const CAPTIONS = CAPTION_TIMES.map(([start, end], index) => ({
  start,
  end,
  text: story.captions[index],
}));

export const THEME_SHOWCASE = { start: 39.5 + QR_SHOT, end: 43.97 + QR_SHOT };

export const END_CARD = {
  start: 43.57 + QR_SHOT,
  name: 'ClipLeaf',
  ...story.endCard,
  url: 'clipleaf.app',
  command: 'brew install --cask rustypiano/tap/clipleaf',
};

export const QUICKBAR_SHOWN = [
  [4.5, 6.4],
  [15.6, 17.95],
  [21.4, 26],
  [31.1, 33.8],
  [36, 40.05],
];

const MESSAGES_OPEN_AT = 28.7;

export const DOCK_PRESSES: { t: number; app: string }[] = [
  { t: 9.3, app: 'Preview' },
  { t: MESSAGES_OPEN_AT, app: 'Messages' },
];

const FOCUS_EVENTS: [number, WindowId][] = [
  [1.55, 'textedit'],
  [9.3, 'preview'],
  [13.1, 'textedit'],
  [MESSAGES_OPEN_AT, 'messages'],
];

const INITIAL_ORDER: WindowId[] = ['messages', 'preview', 'textedit', 'safari'];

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
  messyIn: 1.85,
  messyOut: 3.5,
  routeIn: 6.45,
  brokenIn: 13.65,
  brokenOut: 15.05,
  policyIn: 18.3,
  invoiceIn: 26.05,
};

export const MESSAGE_EVENTS = {
  caretFrom: 30,
  draftIn: 33.85,
  sentAt: 34.7,
};

export const CARETS: { start: number; end: number; slot: keyof typeof DOC_SLOTS }[] = [
  { start: 1.55, end: 1.85, slot: 'route' },
  { start: 3.5, end: 6.45, slot: 'route' },
  { start: 13.1, end: 18.3, slot: 'policy' },
  { start: 19.9, end: 26.05, slot: 'invoice' },
];

export const TRAY_OPEN = { start: 36.85 + QR_SHOT, end: 39 + QR_SHOT };

export function clamp01(value: number): number {
  return Math.min(1, Math.max(0, value));
}

export function minJerk(x: number): number {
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

const CURSOR_START: Point = { x: 720, y: 560 };

const inQuickbar = (point: { x: number; y: number }): Point => ({
  x: QUICKBAR.x + point.x,
  y: QUICKBAR.y + point.y,
});
const ASIDE: Point = { x: QUICKBAR.x + QUICKBAR.width + 60, y: 520 };
const QR_BUTTON: Point = { x: 678, y: 110 };

const CURSOR_MOVES: CursorMove[] = [
  { start: -1.05, to: blockStart('route'), duration: 0.5, bend: 1 },
  { start: -0.45, to: blockEnd('route'), duration: 0.6, drag: 'route', bend: 0.6 },
  { start: 0.75, to: caretPoint('route'), bend: -1 },
  { start: 8.2, to: dockIconCenter('Preview'), bend: 1 },
  { start: 9.6, to: blockStart('policy'), bend: -1 },
  { start: 10.55, to: blockEnd('policy'), duration: 1.0, drag: 'policy', bend: 0.6 },
  { start: 12.15, to: caretPoint('policy'), bend: 1 },
  { start: 16.6, to: inQuickbar(story.mergeButton), bend: -1 },
  { start: 19.3, to: caretPoint('invoice'), bend: 1 },
  { start: 21.5, to: ASIDE, bend: -1 },
  { start: 27.6, to: dockIconCenter('Messages'), bend: 1 },
  { start: 29.2, to: MESSAGES_INPUT, bend: -1 },
  { start: 31.3, to: inQuickbar(story.favoritesTab), bend: 1 },
  { start: 34, to: { x: MESSAGES.x + MESSAGES.width - 120, y: MESSAGES.y + 260 }, bend: -1 },
  { start: 36.3, to: inQuickbar(story.linksFilterButton), bend: 1 },
  { start: 37.4, to: inQuickbar(QR_BUTTON), bend: -1 },
  { start: 35.9 + QR_SHOT, to: TRAY_ICON, bend: 1 },
  {
    start: 37.3 + QR_SHOT,
    to: { x: TRAY_MENU.x + 120, y: TRAY_MENU.y + 104 },
    duration: 0.45,
    bend: 0.3,
  },
  {
    start: 37.9 + QR_SHOT,
    to: { x: TRAY_MENU.x + 132, y: TRAY_MENU.y + 128 },
    duration: 0.4,
    bend: 0.3,
  },
  {
    start: 38.5 + QR_SHOT,
    to: { x: TRAY_MENU.x + 126, y: TRAY_MENU.y + 152 },
    duration: 0.4,
    bend: 0.3,
  },
];

export const DRAGS = [
  { kind: 'route' as const, down: -0.5, up: 0.25 },
  { kind: 'policy' as const, down: 10.5, up: 11.6 },
];

export const CLICKS = [
  1.55,
  9.3,
  13.1,
  17.4,
  19.9,
  MESSAGES_OPEN_AT,
  MESSAGE_EVENTS.caretFrom,
  32,
  36.9,
  38,
  36.8 + QR_SHOT,
  38.9 + QR_SHOT,
];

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
const QUICKBAR_PREVIEW: Shot = {
  x: QUICKBAR.x + 650,
  y: QUICKBAR.y + 300,
  width: 520,
  height: 470,
};
const ON_SAFARI: Shot = { x: 530, y: 360, width: 760, height: WORLD.height / 1.5 };
const ON_PREVIEW: Shot = { x: 520, y: 420, width: 600, height: WORLD.height / 1.5 };
const ON_TRAY: Shot = { x: 1300, y: 200, width: 420, height: WORLD.height / 1.6 };
const ON_MESSAGES: Shot = {
  x: MESSAGES.x + MESSAGES.width / 2,
  y: MESSAGES.y + MESSAGES.height / 2,
  width: MESSAGES.width + 40,
  height: MESSAGES.height + 40,
};
const ON_THREAD: Shot = {
  x: MESSAGES.x + (MESSAGES.width + MESSAGES_SIDEBAR) / 2,
  y: MESSAGES.y + MESSAGES.height / 2 + 30,
  width: MESSAGES.width - MESSAGES_SIDEBAR + 20,
  height: MESSAGES.height - 40,
};
const onSlot = (slot: keyof typeof DOC_SLOTS): Shot => ({
  x: DOC_TEXT_LEFT + 301,
  y: DOC_SLOTS[slot] + 40,
  width: 660,
  height: WORLD.height / 1.4,
});

const CAMERA_MOVES: { start: number; duration: number; to: Shot }[] = [
  { start: -1.6, duration: 1.2, to: ON_SAFARI },
  { start: 0.6, duration: 1.1, to: onSlot('route') },
  { start: 3.55, duration: 0.9, to: ON_QUICKBAR },
  { start: 6.5, duration: 1.0, to: onSlot('route') },
  { start: 8, duration: 1.0, to: FULL },
  { start: 9.5, duration: 1.0, to: ON_PREVIEW },
  { start: 12.1, duration: 1.0, to: onSlot('policy') },
  { start: 15.5, duration: 1.1, to: QUICKBAR_PREVIEW },
  { start: 17.55, duration: 0.65, to: onSlot('policy') },
  { start: 19.3, duration: 0.9, to: onSlot('invoice') },
  { start: 20.5, duration: 0.9, to: ON_QUICKBAR },
  { start: 26.1, duration: 1.0, to: onSlot('invoice') },
  { start: MESSAGES_OPEN_AT, duration: 0, to: ON_MESSAGES },
  { start: 30.2, duration: 0.9, to: ON_QUICKBAR },
  { start: 33.9, duration: 0.9, to: ON_THREAD },
  { start: 35.7, duration: 0.9, to: ON_QUICKBAR },
  { start: 37.1, duration: 1.0, to: QUICKBAR_PREVIEW },
  { start: 35.7 + QR_SHOT, duration: 1.0, to: ON_TRAY },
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
    const value = move.duration === 0 ? 1 : minJerk((time - move.start) / move.duration);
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
