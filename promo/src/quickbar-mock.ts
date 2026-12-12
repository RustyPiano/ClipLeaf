import {
  APP_BUNDLES,
  HISTORY_SIZE,
  NOW,
  bundleName,
  pushedClips,
  type AppId,
  type StoryClip,
} from './story';
import { story as demoStory } from './variant';
import { FILM_STORY } from './film-story';

const film = new URLSearchParams(location.search).has('film');
const story = film ? FILM_STORY : demoStory;

interface MockClip {
  id: string;
  content: string;
  contentType: 'text' | 'image' | 'files';
  timestamp: number;
  isPinned: boolean;
  pinOrder: number | null;
  label: string | null;
  sourceApp: string | null;
  hasHtml: boolean;
  contentBytes: number;
  fileCount: number;
  isLink: boolean;
}

type Listener = (event: { event: string; payload: unknown; id: number }) => void;

const encodeText = (text: string) => btoa(String.fromCharCode(...new TextEncoder().encode(text)));
const decodeText = (content: string) =>
  new TextDecoder().decode(Uint8Array.from(atob(content), (char) => char.charCodeAt(0)));

function drawScreenshot(): string {
  const canvas = document.createElement('canvas');
  canvas.width = 640;
  canvas.height = 400;
  const context = canvas.getContext('2d')!;
  const sky = context.createLinearGradient(0, 0, 0, 400);
  sky.addColorStop(0, '#f6d7b0');
  sky.addColorStop(0.55, '#e9a77c');
  sky.addColorStop(1, '#8a6a73');
  context.fillStyle = sky;
  context.fillRect(0, 0, 640, 400);
  context.fillStyle = 'rgba(255, 244, 222, 0.9)';
  context.beginPath();
  context.arc(430, 190, 46, 0, Math.PI * 2);
  context.fill();
  context.fillStyle = '#5d4a57';
  context.beginPath();
  context.moveTo(0, 300);
  context.bezierCurveTo(140, 230, 260, 260, 360, 280);
  context.bezierCurveTo(470, 300, 560, 250, 640, 270);
  context.lineTo(640, 400);
  context.lineTo(0, 400);
  context.fill();
  context.fillStyle = '#3e3340';
  context.fillRect(0, 340, 640, 60);
  return canvas.toDataURL('image/png');
}

function toMockClip(clip: StoryClip, id: string, timestamp: number): MockClip {
  if (clip.kind === 'image') {
    return {
      id,
      content: drawScreenshot(),
      contentType: 'image',
      timestamp,
      isPinned: false,
      pinOrder: null,
      label: null,
      sourceApp: story.appNames[clip.app],
      hasHtml: false,
      contentBytes: 286_000,
      fileCount: 0,
      isLink: false,
    };
  }
  if (clip.kind === 'files') {
    return {
      id,
      content: encodeText(JSON.stringify(clip.files)),
      contentType: 'files',
      timestamp,
      isPinned: false,
      pinOrder: null,
      label: null,
      sourceApp: story.appNames[clip.app],
      hasHtml: false,
      contentBytes: 64,
      fileCount: clip.files?.length ?? 0,
      isLink: false,
    };
  }
  return {
    id,
    content: encodeText(clip.text),
    contentType: 'text',
    timestamp,
    isPinned: false,
    pinOrder: null,
    label: null,
    sourceApp: story.appNames[clip.app],
    hasHtml: clip.hasHtml ?? false,
    contentBytes: new TextEncoder().encode(clip.text).length,
    fileCount: 0,
    isLink: /^\s*https?:\/\/\S+\s*$/.test(clip.text),
  };
}

const nowSeconds = NOW / 1000;
const clips: MockClip[] = story.recentClips.map((clip, index) =>
  toMockClip(clip, `recent-${index}`, nowSeconds - clip.minutesAgo * 60)
);
const invoiceClips = story.invoiceClips.map((clip, index) =>
  toMockClip(clip, `invoice-${index}`, nowSeconds - clip.minutesAgo * 60)
);
let minutesAgo = 60;
while (clips.length < HISTORY_SIZE) {
  const filler = story.fillerClips[clips.length % story.fillerClips.length];
  minutesAgo += 7;
  clips.push(toMockClip(filler, `filler-${clips.length}`, nowSeconds - minutesAgo * 60));
}
clips.splice(400, 0, ...invoiceClips);
const favorites: MockClip[] = story.favorites.map((favorite, index) => ({
  ...toMockClip(
    { text: favorite.text, app: favorite.app, minutesAgo: 0 },
    `favorite-${index}`,
    nowSeconds - (index + 3) * 86400
  ),
  isPinned: true,
  pinOrder: index,
  label: favorite.label,
}));
const allClips = () => [...clips, ...invoiceClips, ...favorites];

const callbacks = new Map<number, Listener>();
const listeners = new Map<string, number[]>();
let nextCallbackId = 0;
let pushCount = 0;

function emit(event: string, payload: unknown = {}) {
  for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, payload, id });
}

function detail(clip: MockClip) {
  if (clip.contentType === 'image') {
    return {
      id: clip.id,
      contentType: 'image',
      text: '',
      filePaths: [],
      imageUrl: clip.content,
      truncated: false,
    };
  }
  const text = decodeText(clip.content);
  if (clip.contentType === 'files') {
    const filePaths: string[] = JSON.parse(text);
    return {
      id: clip.id,
      contentType: 'files',
      text: filePaths.join('\n'),
      filePaths,
      imageUrl: null,
      truncated: false,
    };
  }
  return {
    id: clip.id,
    contentType: 'text',
    text,
    filePaths: [],
    imageUrl: null,
    truncated: false,
  };
}

function matchesFilter(clip: MockClip, filter: string | undefined, sourceApp: string | undefined) {
  if (sourceApp && clip.sourceApp !== sourceApp) return false;
  if (filter === 'image') return clip.contentType === 'image';
  if (filter === 'files') return clip.contentType === 'files';
  if (filter === 'text') return clip.contentType === 'text';
  if (filter === 'link') return clip.isLink;
  return true;
}

function handleCommand(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'get_settings':
      return {
        globalShortcut: 'CommandOrControl+Shift+V',
        autoPaste: true,
        pasteFormat: film ? 'original' : 'takePlain',
        ignoreConcealed: true,
        pinnedShortcut: null,
        maxHistoryItems: 20000,
        trayTextLength: 30,
        maxPinnedInTray: 5,
        maxRecentInTray: 10,
        customDataPath: null,
        enableAutostart: true,
        locale: story.locale,
        maxTextBytes: 1048576,
        maxImageDimension: 4096,
        skipSecrets: true,
        ignoredApps: [],
        capturePaused: false,
        onboardingCompleted: true,
        autoCheckUpdates: true,
      };
    case 'get_update_status':
      return {
        available: false,
        currentVersion: '2.6.1',
        latestVersion: null,
        body: null,
        date: null,
      };
    case 'check_accessibility_permission':
    case 'check_clipboard_permission':
      return true;
    case 'get_app_icon': {
      const app = (Object.keys(story.appNames) as AppId[]).find(
        (id) => story.appNames[id] === args.name
      );
      return app ? `/promo/out/system/icons/${bundleName(APP_BUNDLES[app])}.png` : null;
    }
    case 'get_pinned_clips':
      return structuredClone(favorites);
    case 'get_recent_clips': {
      const pool = clips.filter((clip) =>
        matchesFilter(clip, args.filter as string, args.sourceApp as string)
      );
      const start = args.beforeId ? pool.findIndex((clip) => clip.id === args.beforeId) + 1 : 0;
      return structuredClone(pool.slice(start, start + Number(args.limit)));
    }
    case 'search_clips': {
      const query = String(args.query).toLowerCase();
      const pool = [...clips.slice(0, 400), ...invoiceClips];
      return structuredClone(
        pool.filter(
          (clip) =>
            clip.contentType === 'text' && decodeText(clip.content).toLowerCase().includes(query)
        )
      );
    }
    case 'get_clip': {
      const clip = allClips().find((entry) => entry.id === args.id);
      return clip ? detail(clip) : null;
    }
    case 'paste_clip':
    case 'paste_clips':
    case 'copy_to_system_clipboard':
      return 'pasteRequested';
    default:
      return null;
  }
}

const forcedTheme = new URLSearchParams(location.search).get('theme');
if (forcedTheme) {
  const getItem = Storage.prototype.getItem;
  const setItem = Storage.prototype.setItem;
  Storage.prototype.getItem = function (key: string) {
    return key === 'theme' ? forcedTheme : getItem.call(this, key);
  };
  Storage.prototype.setItem = function (key: string, value: string) {
    if (key !== 'theme') setItem.call(this, key, value);
  };
  window.addEventListener('storage', (event) => {
    if (event.key === 'theme') event.stopImmediatePropagation();
  });
}

const w = window as unknown as Record<string, unknown>;
w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
w.__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
  transformCallback: (callback: Listener) => {
    callbacks.set(++nextCallbackId, callback);
    return nextCallbackId;
  },
  unregisterCallback: (id: number) => callbacks.delete(id),
  invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd === 'plugin:event|listen') {
      const event = String(args.event);
      listeners.set(event, [...(listeners.get(event) ?? []), Number(args.handler)]);
      return args.handler;
    }
    if (cmd === 'plugin:event|emit' || cmd === 'plugin:event|emit_to') {
      emit(String(args.event), args.payload);
      return null;
    }
    return handleCommand(cmd, args);
  },
};
w.__promo = {
  emit,
  push(name: 'route' | 'policy') {
    const clip = toMockClip(pushedClips(story)[name], `pushed-${++pushCount}`, Date.now() / 1000);
    clips.unshift(clip);
    emit('clipboard-changed', structuredClone(clip));
  },
};
