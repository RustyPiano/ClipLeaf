import { bundleName } from './story';

export const DEVICE_SCALE = 1.2;
export const WORLD = { width: 1512, height: 850 };
export const MENU_HEIGHT = 24;

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type FormatId = '16x9' | '9x16' | '3x4';
export const FORMAT_IDS: FormatId[] = ['16x9', '9x16', '3x4'];

export interface Format {
  width: number;
  height: number;
  screen: Rect;
  caption: { top: number; size: number };
  themes: { x: number; y: number; scale: number };
}

export const FORMATS: Record<FormatId, Format> = {
  '16x9': {
    width: 1600,
    height: 900,
    screen: { x: 120, y: 34, width: 1360, height: 765 },
    caption: { top: 825, size: 30 },
    themes: { x: 423, y: 110, scale: 0.92 },
  },
  '9x16': {
    width: 900,
    height: 1600,
    screen: { x: 30, y: 360, width: 840, height: 840 },
    caption: { top: 196, size: 44 },
    themes: { x: 60, y: 500, scale: 0.95 },
  },
  '3x4': {
    width: 900,
    height: 1200,
    screen: { x: 40, y: 96, width: 820, height: 820 },
    caption: { top: 966, size: 38 },
    themes: { x: 73, y: 170, scale: 0.92 },
  },
};

export function worldScale(format: Format): number {
  return Math.max(format.screen.width / WORLD.width, format.screen.height / WORLD.height);
}

export const SAFARI: Rect = { x: 64, y: 62, width: 880, height: 650 };
export const TEXTEDIT: Rect = { x: 770, y: 44, width: 690, height: 720 };
export const PREVIEW: Rect = { x: 104, y: 80, width: 780, height: 680 };
export const QUICKBAR: Rect = { x: 346, y: 104, width: 820, height: 600 };
export const MESSAGES: Rect = { x: 300, y: 84, width: 860, height: 640 };
export const MESSAGES_SIDEBAR = 250;
export const MESSAGES_INPUT = {
  x: MESSAGES.x + MESSAGES_SIDEBAR + 40,
  y: MESSAGES.y + MESSAGES.height - 34,
};

export const ROUTE_BLOCK = {
  left: SAFARI.x + 96,
  top: SAFARI.y + 268,
  fontSize: 17,
  lineHeight: 31,
};

export const POLICY_BLOCK = {
  left: PREVIEW.x + 134,
  top: PREVIEW.y + 290,
  columnWidth: 244,
  fontSize: 15,
  lineHeight: 28,
};

export const DOC_TEXT_LEFT = TEXTEDIT.x + 44;
export const DOC_SLOTS = {
  route: TEXTEDIT.y + 230,
  policy: TEXTEDIT.y + 406,
  invoice: TEXTEDIT.y + 532,
};

export const IME_ANCHOR = { x: QUICKBAR.x + 40, y: QUICKBAR.y + 50 };

export const DOCK_BUNDLES = [
  '/System/Library/CoreServices/Finder.app',
  '/Applications/Safari.app',
  '/System/Applications/Messages.app',
  '/System/Applications/Mail.app',
  '/System/Applications/Maps.app',
  '/System/Applications/Photos.app',
  '/System/Applications/Calendar.app',
  '/System/Applications/Notes.app',
  '/System/Applications/TextEdit.app',
  '/System/Applications/Preview.app',
  '/System/Applications/Utilities/Terminal.app',
  '/System/Applications/App Store.app',
  '/System/Applications/System Settings.app',
];
export const DOCK_APPS = DOCK_BUNDLES.map(bundleName);
export const DOCK_RUNNING = new Set(['Finder', 'Safari', 'Messages', 'TextEdit', 'Preview']);
export const DOCK = { icon: 50, gap: 3, padding: 7, separator: 13, height: 64, bottom: 6 };
const dockWidth =
  DOCK.padding * 2 +
  (DOCK_APPS.length + 1) * DOCK.icon +
  DOCK_APPS.length * DOCK.gap +
  DOCK.separator;
export const DOCK_RECT: Rect = {
  x: (WORLD.width - dockWidth) / 2,
  y: WORLD.height - DOCK.bottom - DOCK.height,
  width: dockWidth,
  height: DOCK.height,
};

export function dockIconCenter(name: string): { x: number; y: number } {
  const index = DOCK_APPS.indexOf(name);
  if (index < 0) throw new Error(`${name} is not in the Dock`);
  return {
    x: DOCK_RECT.x + DOCK.padding + index * (DOCK.icon + DOCK.gap) + DOCK.icon / 2,
    y: DOCK_RECT.y + DOCK.height / 2,
  };
}

export const MENU_EXTRAS = { right: 14, date: 132, slot: 30, gap: 8 };

export function menuExtraCenter(index: number): number {
  const dateLeft = WORLD.width - MENU_EXTRAS.right - MENU_EXTRAS.date;
  return dateLeft - MENU_EXTRAS.gap - MENU_EXTRAS.slot / 2 - MENU_EXTRAS.slot * index;
}

export const TRAY_ICON = { x: menuExtraCenter(4), y: MENU_HEIGHT / 2 };
export const TRAY_MENU = { x: TRAY_ICON.x - 16, y: MENU_HEIGHT + 4, width: 300 };
