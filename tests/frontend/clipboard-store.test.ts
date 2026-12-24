import { beforeEach, describe, expect, test } from 'bun:test';
import type { ClipItem, RecentClipsPage } from '../../src/lib/types';

type InvokeHandler = (cmd: string, args?: Record<string, unknown>) => unknown;

const state = (<T>(value: T) => value) as (<T>(value: T) => T) & {
  raw: <T>(value: T) => T;
};
state.raw = <T>(value: T) => value;

Object.defineProperty(globalThis, '$state', { configurable: true, value: state });
Object.defineProperty(globalThis, '$derived', {
  configurable: true,
  value: <T>(value: T) => value,
});

Object.defineProperty(globalThis, 'window', {
  configurable: true,
  value: {
    addEventListener() {},
    removeEventListener() {},
  },
});

const { CopyHistory } = await import('../../src/lib/stores/copy-history.svelte');
const { clipboardStore } = await import('../../src/lib/stores/clipboard.svelte');
const { clipActions } = await import('../../src/lib/stores/clip-actions.svelte');
const { clipDetails } = await import('../../src/lib/stores/clip-details.svelte');
const { selectionStore } = await import('../../src/lib/stores/selection.svelte');
const { toastStore } = await import('../../src/lib/stores/toast.svelte');
const { i18n } = await import('../../src/lib/i18n');

function recentPage(items: ClipItem[], remaining = 0): RecentClipsPage {
  return { items, remaining };
}

function clip(overrides: Partial<ClipItem>): ClipItem {
  return {
    id: 'clip',
    content: 'hello',
    contentType: 'text',
    timestamp: 1,
    isPinned: false,
    pinOrder: null,
    label: null,
    sourceApp: null,
    sourceUrl: null,
    sourceDevice: null,
    copiedAt: null,
    hasHtml: false,
    contentBytes: 5,
    fileCount: 0,
    isLink: false,
    ...overrides,
  };
}

type Listener = (event: { payload: unknown }) => void | Promise<void>;

function installTauriInvoke(
  handler: InvokeHandler,
  transformCallback: (listener: Listener) => number = () => 1
) {
  (window as Window & { __TAURI_INTERNALS__?: Record<string, unknown> }).__TAURI_INTERNALS__ = {
    invoke: handler,
    transformCallback,
    unregisterCallback: () => {},
  };
}

function resetStore() {
  clipboardStore.recentItems = [];
  clipboardStore.pinnedItems = [];
  clipboardStore.searchResults = [];
  clipboardStore.searchQuery = '';
  clipboardStore.activeSearchQuery = '';
  clipboardStore.filter = 'all';
  clipboardStore.sourceApp = null;
  clipboardStore.isLoading = false;
  clipboardStore.isSearchPending = false;
  clipboardStore.historyError = null;
  clipboardStore.searchError = null;
  clipboardStore.recentRemaining = 0;
  clipboardStore.isLoadingMore = false;
  clipboardStore.autoPaste = true;
  clipboardStore.settingsLoaded = true;
  clipboardStore.onboardingCompleted = true;
  clipboardStore.pasteFormat = 'original';
  clipboardStore.newFavoriteOpen = false;
  clipboardStore.newFavoriteLabel = '';
  clipboardStore.newFavoriteContent = '';
  clipboardStore.contentDrafts = {};
  clipboardStore.editingClipId = null;
  clipboardStore.editingLabelId = null;
  selectionStore.reset();
  toastStore.toasts = [];
}

describe('clipboard store races', () => {
  beforeEach(() => {
    resetStore();
  });

  test('a late settings read cannot restore an outdated capture state', async () => {
    let release!: () => void;
    const pending = new Promise<void>((resolve) => (release = resolve));
    let reads = 0;
    installTauriInvoke(async () => {
      const capturePaused = ++reads === 1;
      if (capturePaused) await pending;
      return { capturePaused, autoPaste: true, locale: 'en', onboardingCompleted: true };
    });
    const earlier = clipboardStore.refreshSettings();
    await clipboardStore.refreshSettings();
    release();
    await earlier;
    expect(clipboardStore.capturePaused).toBe(false);
  });

  test('image text refresh keeps the selected result when a new image ranks first', async () => {
    const current = clip({ id: 'current' });
    const image = clip({ id: 'photo', contentType: 'image' });
    const calls: string[] = [];
    installTauriInvoke((cmd) => {
      calls.push(cmd);
      return [image, current];
    });
    selectionStore.selectedId = null;
    await clipboardStore.imageTextReady(image.id);
    expect(calls).toEqual([]);
    clipboardStore.searchQuery = clipboardStore.activeSearchQuery = 'sample';
    clipboardStore.searchResults = [current];
    selectionStore.selectedIds.add(current.id);
    await clipboardStore.imageTextReady(image.id);
    expect(calls).toEqual(['search_clips']);
    expect(clipboardStore.searchResults).toEqual([image, current]);
    expect(selectionStore.selectedId).toBe(current.id);
    expect([...selectionStore.selectedIds]).toEqual([current.id]);
    selectionStore.reset();
  });

  test('image detail loads immediately and QR updates without reading the image again', async () => {
    const id = 'new-qr';
    const pending = {
      id,
      contentType: 'image',
      imageVersion: 'version-1',
      imageText: [],
      qrText: null,
      qrUnreadable: false,
      qrPending: true,
    };
    const calls: Array<{ cmd: string; args?: Record<string, unknown> }> = [];
    installTauriInvoke((cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'get_clip') return pending;
      if (cmd === 'get_image_qr') return { qrText: 'code', qrUnreadable: false, qrPending: false };
      return null;
    });
    const preview = clipDetails.fetchFullClip(id);
    const menu = clipDetails.fetchFullClip(id);
    expect(await preview).toEqual(pending);
    expect(await menu).toEqual(pending);
    await clipDetails.qrReady(id);
    expect(await preview).toBe(clipDetails.getCachedFullClip(id));
    expect(clipDetails.getCachedFullClip(id)).toEqual({
      ...pending,
      qrText: 'code',
      qrPending: false,
    });
    expect(calls).toEqual([
      { cmd: 'get_clip', args: { id } },
      { cmd: 'get_image_qr', args: { id } },
    ]);
  });

  test('QR and text notifications update the same in-flight image detail', async () => {
    const id = 'recognizing';
    let finish!: (detail: unknown) => void;
    const lines = [{ text: 'Ready', segments: [] }];
    installTauriInvoke((cmd) => {
      if (cmd === 'get_clip') return new Promise((resolve) => (finish = resolve));
      if (cmd === 'get_image_text') return lines;
      if (cmd === 'get_image_qr') return { qrText: 'code', qrPending: false, qrUnreadable: false };
      throw new Error(cmd);
    });
    const preview = clipDetails.fetchFullClip(id);
    const qr = clipDetails.qrReady(id);
    const text = clipDetails.imageTextReady(id);
    finish({ id, contentType: 'image', imageVersion: 'v1', imageText: [], qrPending: true });
    await Promise.all([qr, text]);
    expect(await preview).toBe(clipDetails.getCachedFullClip(id));
    expect(await preview).toMatchObject({ imageText: lines, qrText: 'code', qrPending: false });
  });

  test('an invalidated QR request cannot overwrite the next image state', async () => {
    const id = 'edited-qr';
    let reads = 0;
    let finishQr!: (value: unknown) => void;
    installTauriInvoke(() =>
      ++reads <= 2
        ? {
            id,
            contentType: 'image',
            imageVersion: `image-${reads}`,
            qrText: null,
            qrUnreadable: false,
            qrPending: true,
          }
        : { id, contentType: 'image', imageVersion: 'new', qrPending: true }
    );
    const stale = await clipDetails.fetchFullClip(id);
    expect(stale?.imageVersion).toBe('image-1');
    const qrInvoke = (window as any).__TAURI_INTERNALS__.invoke;
    (window as any).__TAURI_INTERNALS__.invoke = (cmd: string, args: Record<string, unknown>) =>
      cmd === 'get_image_qr' ? new Promise((resolve) => (finishQr = resolve)) : qrInvoke(cmd, args);
    const pendingQr = clipDetails.qrReady(id);
    clipDetails.remove(id);
    const current = await clipDetails.fetchFullClip(id);
    expect(current?.imageVersion).toBe('image-2');
    expect(reads).toBe(2);
    finishQr({ qrText: 'stale', qrUnreadable: false, qrPending: false });
    await pendingQr;
    expect(current?.qrPending).toBe(true);
    expect(clipDetails.getCachedFullClip(id)?.qrText).toBeNull();
  });

  test('image recognition overtakes an old detail response without reading the image again', async () => {
    const id = 'in-flight-photo';
    let finish!: (detail: unknown) => void;
    const calls: string[] = [];
    const lines = [{ text: 'Ready', segments: [] }];
    installTauriInvoke((cmd) => {
      calls.push(cmd);
      if (cmd === 'get_clip') return new Promise((resolve) => (finish = resolve));
      if (cmd === 'get_image_text') return lines;
      throw new Error(cmd);
    });
    const pending = clipDetails.fetchFullClip(id);
    let received!: (value: unknown) => void;
    const result = new Promise((resolve) => (received = resolve));
    const stop = clipDetails.watchImageText(id, false, received);
    await clipDetails.imageTextReady('unrelated');
    const ready = clipDetails.imageTextReady(id);
    finish({ id, contentType: 'image', imageVersion: 'version-1', imageText: [] });
    await Promise.all([pending, ready]);
    expect(await result).toEqual(lines);
    stop();
    await clipDetails.imageTextReady(id);
    expect(calls).toEqual(['get_clip', 'get_image_text']);
  });

  test('ignores a stale debounced search after the query was externally cleared', async () => {
    const invoked: string[] = [];
    installTauriInvoke((cmd) => {
      invoked.push(cmd);
      if (cmd === 'search_clips') return [clip({ id: 'stale' })];
      if (cmd === 'get_recent_clips') return recentPage([]);
      if (cmd === 'get_pinned_clips') return [];
      return null;
    });

    clipboardStore.setSearchQuery('abc');
    await clipboardStore.clearSearch({ reload: false });

    await clipboardStore.search('abc');

    expect(clipboardStore.searchQuery).toBe('');
    expect(clipboardStore.searchResults).toEqual([]);
    expect(invoked).not.toContain('search_clips');
  });

  test('fetchFullClip caches by id and drops the entry on delete', async () => {
    let getClipCalls = 0;
    installTauriInvoke((cmd, args) => {
      if (cmd === 'get_clip') {
        getClipCalls += 1;
        return { id: String(args?.id), contentType: 'text', text: 'full', imageVersion: null };
      }
      if (cmd === 'delete_clip') return null;
      if (cmd === 'get_recent_clips') return recentPage([]);
      if (cmd === 'get_pinned_clips') return [];
      return null;
    });

    const first = await clipDetails.fetchFullClip('x');
    const second = await clipDetails.fetchFullClip('x');
    expect(getClipCalls).toBe(1);
    expect(second).toEqual(first);

    await clipboardStore.deleteItem('x');
    await clipDetails.fetchFullClip('x');
    expect(getClipCalls).toBe(2);
  });

  test('deleteItem removes the deleted clip locally without reloading history', async () => {
    const invoked: string[] = [];
    const deleted = clip({ id: 'deleted' });
    const keptRecent = clip({ id: 'kept-recent' });
    const keptPinned = clip({ id: 'kept-pinned', isPinned: true, pinOrder: 1 });

    installTauriInvoke((cmd) => {
      invoked.push(cmd);
      if (cmd === 'delete_clip') return null;
      if (cmd === 'get_recent_clips') return recentPage([deleted, keptRecent]);
      if (cmd === 'get_pinned_clips') return [keptPinned];
      return null;
    });

    clipboardStore.recentItems = [deleted, keptRecent];
    clipboardStore.pinnedItems = [deleted, keptPinned];
    clipboardStore.searchResults = [deleted, keptRecent, keptPinned];
    clipboardStore.activeSearchQuery = 'del';
    selectionStore.toggleSelected('kept-recent');
    selectionStore.toggleSelected('deleted');

    await clipboardStore.deleteItem('deleted');

    expect(invoked).toEqual(['delete_clip']);
    expect(clipboardStore.recentItems.map((item) => item.id)).toEqual(['kept-recent']);
    expect(clipboardStore.pinnedItems.map((item) => item.id)).toEqual(['kept-pinned']);
    expect(clipboardStore.searchResults.map((item) => item.id)).toEqual([
      'kept-recent',
      'kept-pinned',
    ]);
    expect(clipboardStore.isLoading).toBe(false);
    expect([...selectionStore.selectedIds]).toEqual(['kept-recent']);
  });

  test('failed deletes keep their rows and do not replace the last undo', async () => {
    const ids = ['first', 'second', 'third'];
    const deleted: string[] = [];
    const restored: string[] = [];
    const rows = ids.map((id) => clip({ id }));
    clipboardStore.recentItems = rows;
    installTauriInvoke(async (cmd, args) => {
      if (cmd === 'delete_clip') {
        deleted.push(String(args?.id));
        if (args?.id !== 'second') throw new Error('failed');
      }
      if (cmd === 'undo_delete_clip') restored.push(String(args?.id));
      if (cmd === 'get_recent_clips') return recentPage(rows);
      if (cmd === 'get_pinned_clips') return [];
      return null;
    });
    const pending = ids.map((id) => clipboardStore.deleteItem(id));
    expect(deleted).toEqual(['first']);
    await Promise.all(pending);
    expect(deleted).toEqual(ids);
    expect(clipboardStore.recentItems.map((row) => row.id)).toEqual(['first', 'third']);
    expect(clipboardStore.undo()).toBe(true);
    expect(restored).toEqual(['second']);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(clipboardStore.recentItems).toEqual(rows);
  });

  test('late delete removes stale matches without cancelling the next search or filter', async () => {
    let finishDelete!: () => void;
    let finishSearch!: (items: ClipItem[]) => void;
    let finishFilter!: (items: ClipItem[]) => void;
    installTauriInvoke((cmd) => {
      if (cmd === 'delete_clip') return new Promise<void>((resolve) => (finishDelete = resolve));
      if (cmd === 'get_recent_clips')
        return new Promise<RecentClipsPage>(
          (resolve) => (finishFilter = (items) => resolve(recentPage(items)))
        );
      if (cmd === 'search_clips')
        return new Promise<ClipItem[]>((resolve) => (finishSearch = resolve));
      return [];
    });
    const deleted = clip({ id: 'deleted' });
    const kept = clip({ id: 'kept' });
    clipboardStore.recentItems = [deleted];
    const deletion = clipboardStore.deleteItem(deleted.id);
    clipboardStore.setFilter('text');
    clipboardStore.setSearchQuery('match');
    const search = clipboardStore.search('match');
    finishDelete();
    await deletion;
    expect(clipboardStore.interactionPending).toBe(true);
    finishSearch([deleted, kept]);
    await search;
    expect(clipboardStore.isSearchPending).toBe(false);
    expect(clipboardStore.activeSearchQuery).toBe('match');
    expect(clipboardStore.searchResults).toEqual([kept]);
    finishFilter([deleted, kept]);
    expect(await clipboardStore.waitForFilter()).toBe(true);
    expect(clipboardStore.recentItems).toEqual([kept]);
  });

  test('actions read unabridged text and cleaning originals without expanding the detail cache', async () => {
    for (const id of ['limited', 'cleaned']) {
      const calls: unknown[] = [];
      const limited = {
        id,
        contentType: 'text',
        text: 'prefix',
        truncated: id === 'limited',
        originalText: id === 'cleaned' ? 'before' : null,
      };
      const full = {
        ...limited,
        text: 'prefix and tail',
        truncated: false,
        originalText: 'before cleaning',
      };
      installTauriInvoke(async (cmd, args) => {
        calls.push({ cmd, args });
        return args?.forActions ? full : limited;
      });
      const signal = new AbortController().signal;
      expect(await clipDetails.forActions(id, signal)).toEqual(
        limited.truncated ? { ...full, previewTruncated: true } : full
      );
      expect(clipDetails.getCachedFullClip(id)).toEqual(limited);
      expect(calls).toEqual([
        { cmd: 'get_clip', args: { id } },
        { cmd: 'get_clip', args: { id, forActions: true } },
      ]);
    }
  });

  test('action results use the requested paste mode and never save the draft', async () => {
    const calls: unknown[] = [];
    installTauriInvoke(async (cmd, args) => {
      calls.push({ cmd, args });
      return 'copied';
    });
    expect(await clipActions.useDraft('converted', 'copy')).toBe(true);
    expect(calls).toEqual([{ cmd: 'use_draft', args: { text: 'converted', mode: 'copy' } }]);
  });

  test('fragments retain blank cells without consuming the record selection', async () => {
    const calls: unknown[] = [];
    installTauriInvoke(async (cmd, args) => {
      calls.push({ cmd, args });
    });
    selectionStore.toggleSelected('retained');
    const fragments = ['001', '', '001', ' a\nb '];
    expect(await clipActions.startFragments(fragments)).toBe(true);
    expect(calls).toEqual([{ cmd: 'start_fragment_sequence', args: { fragments } }]);
    expect(clipActions.isUsing).toBe(false);
    expect([...selectionStore.selectedIds]).toEqual(['retained']);
    selectionStore.clearSelection();
  });

  test('row and column output use paste_clips and keep the selection order', async () => {
    const calls: unknown[] = [];
    installTauriInvoke(async (cmd, args) => {
      calls.push({ cmd, args });
      return 'copied';
    });
    for (const layout of ['row', 'column'] as const) {
      selectionStore.toggleSelected('second');
      selectionStore.toggleSelected('first');
      selectionStore.retain([...selectionStore.selectedIds].map((id) => clip({ id })));
      await clipActions.useSelectedClips('copy', { layout });
      expect(calls.at(-1)).toEqual({
        cmd: 'paste_clips',
        args: { ids: ['second', 'first'], mode: 'copy', layout },
      });
      expect(selectionStore.selectedIds.size).toBe(0);
    }
  });

  test('replays incoming clipboard events over an older in-flight history response', async () => {
    const oldItem = clip({ id: 'old', timestamp: 1 });
    const incoming = clip({ id: 'new', timestamp: 2 });
    let resolveRecent: (items: ClipItem[]) => void = () => {};
    let resolvePinned: (items: ClipItem[]) => void = () => {};

    installTauriInvoke((cmd) => {
      if (cmd === 'get_recent_clips') {
        return new Promise<RecentClipsPage>((resolve) => {
          resolveRecent = (items) => resolve(recentPage(items));
        });
      }
      if (cmd === 'get_pinned_clips') {
        return new Promise<ClipItem[]>((resolve) => {
          resolvePinned = resolve;
        });
      }
      return null;
    });

    clipboardStore.recentItems = [oldItem];
    const load = clipboardStore.loadHistory({ showLoading: false });

    (
      clipboardStore as unknown as { applyIncomingItem: (item: ClipItem) => void }
    ).applyIncomingItem(incoming);
    resolveRecent([oldItem]);
    resolvePinned([]);

    await load;

    expect(clipboardStore.recentItems.map((item) => item.id)).toEqual(['new', 'old']);
  });

  test('reloadFromBackend refreshes history while search is active', async () => {
    const oldItem = clip({ id: 'old', timestamp: 1 });
    const copied = clip({ id: 'copied', timestamp: 20 });
    const invoked: string[] = [];

    installTauriInvoke((cmd) => {
      invoked.push(cmd);
      if (cmd === 'get_recent_clips') return recentPage([copied, oldItem]);
      if (cmd === 'get_pinned_clips') return [];
      if (cmd === 'search_clips') return [copied];
      return null;
    });

    clipboardStore.recentItems = [oldItem, clip({ id: 'copied', timestamp: 2 })];
    clipboardStore.searchQuery = 'needle';
    clipboardStore.activeSearchQuery = 'needle';
    clipboardStore.isSearchPending = false;

    await (
      clipboardStore as unknown as { reloadFromBackend: () => Promise<void> }
    ).reloadFromBackend();

    expect(invoked).toEqual(['get_recent_clips', 'get_pinned_clips', 'search_clips']);
    expect(clipboardStore.recentItems.map((item) => item.id)).toEqual(['copied', 'old']);
    expect(clipboardStore.searchResults.map((item) => item.id)).toEqual(['copied']);
    expect(clipboardStore.isSearchPending).toBe(false);
  });

  test('a template reads once, honors explicit copy and never saves the result', async () => {
    const original = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
    const saved: string[] = [];
    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      value: { setItem: (key: string, value: string) => saved.push(key + '=' + value) },
    });
    const item = clip({ id: 'auto-template', isPinned: true, hasHtml: true });
    const calls: Array<[string, Record<string, unknown> | undefined]> = [];
    let clipboard = 'private';
    installTauriInvoke(async (cmd, args) => {
      calls.push([cmd, args]);
      if (cmd === 'get_clip')
        return { ...item, text: '{{clipboard}} / {{剪贴板}}', truncated: false };
      if (cmd === 'read_clipboard_text') return clipboard;
      return 'copied';
    });
    try {
      expect(await clipActions.copyToClipboard(item)).toBe(true);
      expect(calls).toEqual([
        ['get_clip', { id: item.id }],
        ['read_clipboard_text', {}],
        [
          'paste_clip',
          { id: item.id, mode: 'copy', plain: true, templateText: 'private / private' },
        ],
      ]);
      expect(saved).toEqual(['learned-favorite=3']);
      clipboard = '';
      calls.length = 0;
      await clipActions.useClip(item, 'paste', { plain: false });
      expect(selectionStore.pendingTake).toMatchObject({ item, values: ['', ''] });
      expect(calls.map(([cmd]) => cmd)).toEqual(['read_clipboard_text']);
      await clipActions.useClip(item, 'paste', { literal: true });
      expect(calls.map(([cmd]) => cmd)).toEqual(['read_clipboard_text', 'paste_clip']);
      expect(calls.at(-1)?.[1]?.templateText).toBeUndefined();
    } finally {
      selectionStore.cancelUse();
      if (original) Object.defineProperty(globalThis, 'localStorage', original);
      else Reflect.deleteProperty(globalThis, 'localStorage');
    }
  });

  test('incomplete favorites bypass templates and cancelled clipboard reads cannot paste', async () => {
    const calls: string[] = [];
    installTauriInvoke(async (cmd, args) => {
      calls.push(cmd);
      if (cmd === 'get_clip')
        return {
          id: args?.id,
          contentType: 'text',
          text: '{{clipboard}}',
          truncated: args?.id === 'partial',
        };
      if (cmd === 'read_clipboard_text') {
        selectionStore.cancelUse();
        return 'private';
      }
      return 'copied';
    });
    await clipActions.copyToClipboard(clip({ id: 'partial', isPinned: true }));
    expect(selectionStore.pendingTake).toBeUndefined();
    await clipActions.useClip(clip({ id: 'cancelled', isPinned: true }));
    expect(calls).toEqual([
      'get_clip',
      'copy_to_system_clipboard',
      'get_clip',
      'read_clipboard_text',
    ]);
    expect(selectionStore.pendingTake).toBeUndefined();
  });

  test('QuickBar cannot send output before settings and onboarding are complete', async () => {
    const calls: string[] = [];
    installTauriInvoke((cmd) => calls.push(cmd));
    clipboardStore.settingsLoaded = false;
    expect(await clipActions.useClip(clip({}))).toBe(false);
    clipboardStore.onboardingCompleted = false;
    clipboardStore.settingsLoaded = true;
    expect(await clipActions.copyPlainText('private')).toBe(false);
    expect(await clipActions.copyToClipboard(clip({}))).toBe(false);
    expect(await clipActions.useDraft('private')).toBe(false);
    expect(await clipActions.startFragments(['one', 'two'])).toBe(false);
    expect(calls).toEqual([]);
  });

  test('useClip forwards the plain flag, defaulting to the paste format', async () => {
    const calls: Array<{ cmd: string; args?: Record<string, unknown> }> = [];
    installTauriInvoke((cmd, args) => {
      calls.push({ cmd, args });
      return null;
    });

    const item = clip({ id: 'c1' });
    await clipActions.useClip(item, 'paste', { plain: true });
    await clipActions.useClip(item, 'paste');
    clipboardStore.pasteFormat = 'takePlain';
    await clipActions.useClip(item, 'paste');
    clipboardStore.pasteFormat = 'globalPlain';
    await clipActions.useClip(item, 'paste');

    const pastes = calls.filter((entry) => entry.cmd === 'paste_clip');
    expect(pastes[0].args).toEqual({ id: 'c1', mode: 'paste', plain: true });
    expect(pastes.map((entry) => entry.args?.plain)).toEqual([true, false, true, true]);
  });

  test('cancelled paste and stale sequence startup leave no feedback in the new window', async () => {
    const before = clipActions.useCount;
    installTauriInvoke(async (cmd) => {
      if (cmd === 'start_fragment_sequence') selectionStore.reset();
      if (cmd === 'paste_clip' || cmd === 'start_fragment_sequence') throw 'use_cancelled';
    });
    expect(await clipActions.useClip(clip({}))).toBe(false);
    expect(await clipActions.startFragments(['a', 'b'])).toBe(false);
    expect(clipActions.useCount).toBe(before);
    expect(clipActions.feedback).toBe('');
    expect(clipActions.useNotice).toBe('');
    expect(toastStore.toasts).toEqual([]);
  });

  test('useClip toasts paste vs copy on failure based on the resolved action', async () => {
    installTauriInvoke((cmd) => {
      if (cmd === 'paste_clip') throw new Error('boom');
      return null;
    });

    const item = clip({ id: 'c1' });

    clipboardStore.autoPaste = true;
    await clipActions.useClip(item, 'paste');
    expect(toastStore.toasts.at(-1)?.message).toContain(i18n.t.pasteFailed);
    expect(toastStore.toasts.at(-1)?.type).toBe('error');

    await clipActions.useClip(item, 'copy');
    expect(toastStore.toasts.at(-1)?.message).toContain(i18n.t.copyFailed);

    clipboardStore.autoPaste = false;
    await clipActions.useClip(item, 'copy');
    expect(toastStore.toasts.at(-1)?.message).toContain(i18n.t.copyFailed);

    await clipActions.useClip(item, 'paste');
    expect(toastStore.toasts.at(-1)?.message).toContain(i18n.t.pasteFailed);
  });

  test('dragging follows selection order, leaves unselected rows independent and preserves cancelled selections', async () => {
    selectionStore.reset();
    const panel = clipboardStore.panelItems;
    const text = clip({ id: 'text', label: 'Notes' });
    const image = clip({ id: 'image', label: 'Photo', contentType: 'image' });
    const files = clip({ id: 'files', contentType: 'files' });
    panel.push(text, image, files);
    const calls: unknown[] = [];
    installTauriInvoke((cmd, args) => {
      calls.push([cmd, args]);
    });
    try {
      selectionStore.toggleSelected(files.id);
      selectionStore.toggleSelected(text.id);
      const pending = clipActions.drag(text);
      expect(clipActions.dragging).toBe(true);
      await clipActions.drag(image);
      await pending;
      expect(clipActions.dragging).toBe(false);
      await clipActions.drag(image);
      expect(calls).toEqual([
        [
          'drag_clips',
          {
            sourceId: 'text',
            items: [
              ['files', null],
              ['text', 'Notes.txt'],
            ],
          },
        ],
        ['drag_clips', { sourceId: 'image', items: [['image', 'Photo.png']] }],
      ]);
      expect([...selectionStore.selectedIds]).toEqual(['files', 'text']);
    } finally {
      panel.splice(-3);
      selectionStore.reset();
    }
  });

  test('phone files in Downloads need no remote transfer even with a device name', () => {
    const item = clip({ contentType: 'files', sourceDevice: 'iPhone', localFiles: true });
    expect(clipDetails.needsDownload(item)).toBe(false);
    expect(clipDetails.needsDownload(clip({ contentType: 'files', sourceDevice: 'iPhone' }))).toBe(
      true
    );
  });

  test('drag errors explain unavailable files without downloading or pasting', async () => {
    const item = clip({ contentType: 'files', sourceDevice: 'Office PC' });
    for (const [reason, message] of [
      ['remote_files_not_ready', i18n.t.filesNotReady],
      ['File or folder no longer exists', i18n.t.fileMissing],
    ]) {
      const commands: string[] = [];
      installTauriInvoke(async (cmd) => {
        if (cmd.startsWith('plugin:log')) return;
        commands.push(cmd);
        throw new Error(reason);
      });
      await clipActions.drag(item);
      expect(commands).toEqual(['drag_clips']);
      expect(toastStore.toasts.at(-1)?.message).toBe(message);
      expect(clipActions.isUsing).toBe(false);
    }
  });

  test('stitching follows the last direction and drops the image after selection changes', async () => {
    const original = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      value: { getItem: (key: string) => (key === 'action-option-stitch' ? '1' : null) },
    });
    selectionStore.reset();
    const panel = clipboardStore.panelItems;
    panel.push(...['a', 'b'].map((id) => clip({ id, contentType: 'image' })));
    try {
      const calls: Array<[string, Record<string, unknown> | undefined]> = [];
      selectionStore.toggleSelected('b');
      selectionStore.toggleSelected('a');
      installTauriInvoke((cmd, args) => {
        calls.push([cmd, args]);
        if (cmd === 'begin_image') return 7;
        if (cmd === 'prepare_image') return { token: 7, tier: null };
        return 'copied';
      });
      const pending = clipActions.useSelectedClips();
      selectionStore.toggleSelected('b');
      await pending;
      expect(calls).toEqual([
        ['begin_image', { ids: ['b', 'a'] }],
        ['prepare_image', { horizontal: true, token: 7 }],
        ['discard_image', { token: 7 }],
      ]);
      expect([...selectionStore.selectedIds]).toEqual(['a']);
      selectionStore.toggleSelected('b');
      await clipActions.useSelectedClips('copy');
      expect(calls.slice(3)).toEqual([
        ['begin_image', { ids: ['a', 'b'] }],
        ['prepare_image', { horizontal: true, token: 7 }],
        ['use_image_result', { token: 7, tier: null, mode: 'copy', name: undefined }],
      ]);
      expect(selectionStore.selectedIds.size).toBe(0);
    } finally {
      panel.splice(-2);
      if (original) Object.defineProperty(globalThis, 'localStorage', original);
      else Reflect.deleteProperty(globalThis, 'localStorage');
    }
  });

  test('merge size errors log only their category even when the error includes private text', async () => {
    const detail = 'Merge exceeds the 50 MB content limit: private clipboard text';
    const logged: unknown[] = [];
    installTauriInvoke((cmd, args) => {
      if (cmd === 'paste_clips') throw new Error(detail);
      if (cmd === 'plugin:log|log') logged.push(args?.message);
      return null;
    });
    selectionStore.toggleSelected('first');
    selectionStore.toggleSelected('second');
    selectionStore.retain([...selectionStore.selectedIds].map((id) => clip({ id })));
    await clipActions.useSelectedClips();
    expect(toastStore.toasts.at(-1)?.message).toBe(i18n.t.mergeTooLarge);
    expect(logged).toEqual(['mergeTooLarge']);
  });

  test('the photo location switch changes only after the command succeeds', async () => {
    const id = 'photo';
    let finish!: () => void;
    installTauriInvoke((cmd, args) => {
      if (cmd !== 'set_without_location') return null;
      if (!args?.enabled) throw new Error('Cannot change setting');
      return new Promise<void>((resolve) => (finish = resolve));
    });
    const enabling = clipDetails.toggleLocation(id);
    expect(clipDetails.withoutLocation.has(id)).toBe(false);
    finish();
    await enabling;
    expect(clipDetails.withoutLocation.has(id)).toBe(true);
    await clipDetails.toggleLocation(id);
    expect(clipDetails.withoutLocation.has(id)).toBe(true);
    expect(toastStore.toasts.at(-1)?.message).toBe(i18n.t.operationFailed);
    installTauriInvoke(() => null);
    await clipDetails.toggleLocation(id);
    expect(clipDetails.withoutLocation.has(id)).toBe(false);
  });

  test('photo processing errors show the specific message and only log its key', async () => {
    const logged: unknown[] = [];
    installTauriInvoke((cmd, args) => {
      if (cmd === 'copy_to_system_clipboard') {
        throw new Error('Failed to remove photo location');
      }
      if (cmd === 'plugin:log|log') logged.push(args?.message);
      return null;
    });
    await clipActions.copyToClipboard(clip({ id: 'photo' }));
    expect(toastStore.toasts.at(-1)?.message).toBe(i18n.t.photoCopyFailed);
    expect(logged).toEqual(['photoCopyFailed']);
  });

  test('loadHistory clears isLoading even when a search becomes active mid-load', async () => {
    let resolveRecent: (items: ClipItem[]) => void = () => {};
    installTauriInvoke((cmd) => {
      if (cmd === 'get_recent_clips') {
        return new Promise<RecentClipsPage>((resolve) => {
          resolveRecent = (items) => resolve(recentPage(items));
        });
      }
      if (cmd === 'get_pinned_clips') return [];
      return null;
    });

    const load = clipboardStore.loadHistory();
    expect(clipboardStore.isLoading).toBe(true);

    clipboardStore.searchQuery = 'abc';

    resolveRecent([clip({ id: 'r1' })]);
    await load;

    expect(clipboardStore.isLoading).toBe(false);
  });

  test('loadHistory preserves visible items and exposes a retryable error', async () => {
    const existing = clip({ id: 'existing' });
    installTauriInvoke((cmd) => {
      if (cmd === 'get_recent_clips') throw new Error('database busy');
      if (cmd === 'get_pinned_clips') return [];
      return null;
    });
    clipboardStore.recentItems = [existing];

    await clipboardStore.loadHistory({ showLoading: false });

    expect(clipboardStore.recentItems).toEqual([existing]);
    expect(clipboardStore.historyError).toBe(i18n.t.loadHistoryFailed);
    expect(toastStore.toasts.at(-1)?.type).toBe('error');
  });

  test('useSelectedClips merges selected ids in order and keeps the selection on failure', async () => {
    const calls: Array<Record<string, unknown> | undefined> = [];
    let fail = false;
    installTauriInvoke((cmd, args) => {
      if (cmd !== 'paste_clips') return null;
      calls.push(args);
      if (fail) throw new Error('boom');
      return null;
    });

    await clipActions.useSelectedClips();
    expect(calls).toHaveLength(0);

    selectionStore.toggleSelected('first');
    selectionStore.toggleSelected('second');
    selectionStore.toggleSelected('third');
    selectionStore.retain([...selectionStore.selectedIds].map((id) => clip({ id })));
    await clipActions.useSelectedClips('copy');
    expect(calls).toEqual([{ ids: ['first', 'second', 'third'], mode: 'copy' }]);
    expect(selectionStore.selectedIds.size).toBe(0);

    fail = true;
    clipboardStore.autoPaste = true;
    selectionStore.toggleSelected('a');
    selectionStore.toggleSelected('b');
    selectionStore.retain([...selectionStore.selectedIds].map((id) => clip({ id })));
    await clipActions.useSelectedClips('paste');
    expect(toastStore.toasts.at(-1)?.message).toContain(i18n.t.pasteFailed);
    expect(toastStore.toasts.at(-1)?.type).toBe('error');
    expect([...selectionStore.selectedIds]).toEqual(['a', 'b']);
  });

  test('failed search cannot present results from an older query as current', async () => {
    installTauriInvoke((cmd) => {
      if (cmd === 'search_clips') throw new Error('search unavailable');
      return null;
    });
    clipboardStore.searchResults = [clip({ id: 'old-match' })];
    clipboardStore.activeSearchQuery = 'old';

    clipboardStore.setSearchQuery('new');
    await clipboardStore.search('new');

    expect(clipboardStore.searchResults).toEqual([]);
    expect(clipboardStore.activeSearchQuery).toBe('new');
    expect(clipboardStore.searchError).toBe(i18n.t.searchFailed);
    expect(clipboardStore.isSearchPending).toBe(false);
    expect(toastStore.toasts.at(-1)?.type).toBe('error');
  });

  test('failed silent refresh keeps results for the unchanged active query', async () => {
    installTauriInvoke((cmd) => {
      if (cmd === 'search_clips') throw new Error('search unavailable');
      return null;
    });
    const existing = clip({ id: 'existing-match' });
    clipboardStore.searchQuery = 'same';
    clipboardStore.activeSearchQuery = 'same';
    clipboardStore.searchResults = [existing];

    await clipboardStore.search('same', { silent: true });

    expect(clipboardStore.searchResults).toEqual([existing]);
    expect(clipboardStore.activeSearchQuery).toBe('same');
    expect(clipboardStore.searchError).toBe(i18n.t.searchFailed);
  });

  test('loadMoreRecent pages by the last item cursor and appends older rows', async () => {
    const calls: Array<Record<string, unknown> | undefined> = [];
    installTauriInvoke((cmd, args) => {
      if (cmd === 'get_recent_clips') {
        calls.push(args);
        return recentPage([
          clip({ id: 'p1a', timestamp: 5 }),
          clip({ id: 'p2a', timestamp: 3 }),
          clip({ id: 'p2b', timestamp: 2 }),
        ]);
      }
      return null;
    });

    clipboardStore.recentItems = [
      clip({ id: 'p1a', timestamp: 5 }),
      clip({ id: 'p1b', timestamp: 4 }),
    ];
    clipboardStore.recentRemaining = 3;

    await clipboardStore.loadMoreRecent();

    expect(calls).toEqual([{ limit: 100, beforeTimestamp: 4, beforeId: 'p1b' }]);
    expect(clipboardStore.recentItems.map((item) => item.id)).toEqual(['p1a', 'p1b', 'p2a', 'p2b']);
    expect(clipboardStore.recentRemaining).toBe(0);
    expect(clipboardStore.isLoadingMore).toBe(false);
  });

  test('loadMoreRecent is a no-op without more pages or while searching', async () => {
    let calls = 0;
    installTauriInvoke((cmd) => {
      if (cmd === 'get_recent_clips') calls += 1;
      return [];
    });

    clipboardStore.recentItems = [clip({ id: 'only' })];

    clipboardStore.recentRemaining = 0;
    await clipboardStore.loadMoreRecent();
    expect(calls).toBe(0);

    clipboardStore.recentRemaining = 3;
    clipboardStore.searchQuery = 'needle';
    clipboardStore.activeSearchQuery = 'needle';
    await clipboardStore.loadMoreRecent();
    expect(calls).toBe(0);
  });

  test('resetRecentPagination collapses accumulated pages to the first page', () => {
    const many = Array.from({ length: 150 }, (_, index) =>
      clip({ id: `item-${index}`, timestamp: 1000 - index })
    );
    clipboardStore.recentItems = many;
    clipboardStore.recentRemaining = 7;
    clipboardStore.isLoadingMore = true;

    clipboardStore.resetRecentPagination();

    expect(clipboardStore.recentItems.length).toBe(100);
    expect(clipboardStore.recentItems[0].id).toBe('item-0');
    expect(clipboardStore.recentItems[99].id).toBe('item-99');
    expect(clipboardStore.recentRemaining).toBe(57);
    expect(clipboardStore.isLoadingMore).toBe(false);
  });

  test('loadHistory fetches only the first page on a fresh load', async () => {
    const calls: Array<Record<string, unknown> | undefined> = [];
    installTauriInvoke((cmd, args) => {
      if (cmd === 'get_recent_clips') {
        calls.push(args);
        return recentPage(
          Array.from({ length: 100 }, (_, index) =>
            clip({ id: `r-${index}`, timestamp: 1000 - index })
          ),
          901
        );
      }
      if (cmd === 'get_pinned_clips') return [];
      return null;
    });

    await clipboardStore.loadHistory({ showLoading: false });

    expect(calls).toEqual([{ limit: 100 }]);
    expect(clipboardStore.recentRemaining).toBe(901);
    expect(clipboardStore.recentItems.length).toBe(100);
  });

  test('keeping QuickBar open defers usage order until a capture or hide', async () => {
    const callbacks: Listener[] = [];
    const events = new Map<string, Listener>();
    let rows = [clip({ id: 'a' }), clip({ id: 'b' })];
    let reads = 0;
    let finishPin!: () => void;
    installTauriInvoke(
      (cmd, args) => {
        if (cmd === 'plugin:event|listen') {
          events.set(String(args?.event), callbacks[Number(args?.handler)]);
          return args?.handler;
        }
        if (cmd === 'get_recent_clips') {
          reads++;
          return recentPage(rows);
        }
        if (cmd === 'get_pinned_clips') return [];
        if (cmd === 'get_settings')
          return {
            autoPaste: true,
            pasteFormat: 'original',
            locale: 'en',
            onboardingCompleted: true,
          };
        if (cmd === 'set_quickbar_keep_open')
          return new Promise<void>((resolve) => (finishPin = resolve));
        return null;
      },
      (listener) => callbacks.push(listener) - 1
    );
    const emit = (name: string, payload: unknown = null) => events.get(name)!({ payload });

    await clipboardStore.initialize();
    const pin = clipboardStore.setKeepOpen(true);
    finishPin();
    await pin;
    expect(clipboardStore.keepOpen).toBe(true);
    selectionStore.selectedId = 'b';
    rows = [rows[1], rows[0]];
    await emit('clips-used');
    expect(reads).toBe(1);
    expect(clipboardStore.recentItems.map((item) => item.id)).toEqual(['a', 'b']);
    expect(selectionStore.selectedId).toBe('b');
    rows = [clip({ id: 'new' }), ...rows];
    await emit('clipboard-changed', rows[0]);
    expect(clipboardStore.recentItems).toEqual(rows);
    expect(reads).toBe(2);

    await emit('clips-used');
    const latePin = clipboardStore.setKeepOpen(true);
    await emit('quickbar-hidden');
    finishPin();
    await latePin;
    expect(reads).toBe(3);
    expect(clipboardStore.keepOpen).toBe(false);
    expect(selectionStore.selectedId).toBeNull();
  });

  test('initialize subscribes before issuing the initial history query', async () => {
    const calls: string[] = [];
    installTauriInvoke((cmd, args) => {
      if (cmd === 'plugin:event|listen') {
        calls.push(`listen:${String(args?.event)}`);
        return calls.length;
      }
      calls.push(cmd);
      if (cmd === 'get_settings')
        return {
          autoPaste: true,
          maxHistoryItems: 100,
          capturePaused: false,
          pasteFormat: 'original',
          locale: 'en',
        };
      if (cmd === 'get_recent_clips') return recentPage([]);
      if (cmd === 'get_pinned_clips') return [];
      return null;
    });

    await clipboardStore.initialize();

    expect(calls.indexOf('listen:clipboard-changed')).toBeLessThan(
      calls.indexOf('get_recent_clips')
    );
  });
  test('a silent refresh shares an active search and clears the pending state', async () => {
    let finish!: (items: ClipItem[]) => void;
    let calls = 0;
    installTauriInvoke(() => {
      calls++;
      return new Promise<ClipItem[]>((resolve) => {
        finish = resolve;
      });
    });
    clipboardStore.setSearchQuery('needle');
    const foreground = clipboardStore.search('needle');
    const refresh = clipboardStore.search('needle', { silent: true });
    finish([clip({ id: 'result' })]);
    await Promise.all([foreground, refresh]);
    expect(calls).toBe(1);
    expect(clipboardStore.isSearchPending).toBe(false);
    expect(clipboardStore.searchResults[0].id).toBe('result');
  });

  test('opening during the initial history request cannot discard that request', async () => {
    let finish!: (items: ClipItem[]) => void;
    installTauriInvoke((cmd) =>
      cmd === 'get_recent_clips'
        ? new Promise<RecentClipsPage>((resolve) => {
            finish = (items) => resolve(recentPage(items));
          })
        : []
    );
    const loading = clipboardStore.loadHistory();
    clipboardStore.resetRecentPagination();
    finish([clip({ id: 'first' })]);
    await loading;
    expect(clipboardStore.isLoading).toBe(false);
    expect(clipboardStore.recentItems[0].id).toBe('first');
  });

  test('an older status response cannot undo a download or repeat a superseded action', async () => {
    const item = clip({ id: 'remote-race', contentType: 'files', sourceDevice: 'Office' });
    const status = { online: true, ready: false, changed: false, received: 0, total: 512 };
    let release!: (value: typeof status) => void;
    const stale = new Promise<typeof status>((resolve) => {
      release = resolve;
    });
    const calls: string[] = [];
    installTauriInvoke((cmd) => {
      calls.push(cmd);
      if (cmd === 'get_remote_file_status') return calls.length === 1 ? stale : status;
      return null;
    });
    const reading = clipDetails.checkFiles(item, new AbortController().signal, true);
    const first = clipActions.useClip(item);
    const second = clipActions.copyToClipboard(item);
    await Promise.all([first, second]);
    release(status);
    await reading;
    expect(calls).toEqual([
      'get_remote_file_status',
      'get_remote_file_status',
      'fetch_remote_files',
      'copy_to_system_clipboard',
    ]);
    expect(clipDetails.needsDownload(item)).toBe(false);
    clipDetails.remove(item.id);
  });

  test('cancel wins even if the backend completes the file transfer successfully', async () => {
    const item = clip({ id: 'remote-cancel', contentType: 'files', sourceDevice: 'Office' });
    const calls: string[] = [];
    let finish!: () => void;
    const download = new Promise<void>((resolve) => {
      finish = resolve;
    });
    installTauriInvoke((cmd) => {
      calls.push(cmd);
      if (cmd === 'get_remote_file_status')
        return { online: true, ready: false, changed: false, received: 0, total: 512 };
      if (cmd === 'fetch_remote_files') {
        clipDetails.cancel(item.id);
        return download;
      }
      if (cmd === 'cancel_remote_files') finish();
      return null;
    });
    await clipActions.useClip(item);
    expect(calls).toEqual(['get_remote_file_status', 'fetch_remote_files', 'cancel_remote_files']);
    expect(clipActions.isUsing).toBe(false);
    expect(clipDetails.needsDownload(item)).toBe(false);
    clipDetails.remove(item.id);
  });

  test('a failed remote file stops a batch before any paste or later download', async () => {
    const items = ['one', 'two', 'three'].map((id) =>
      clip({ id, contentType: 'files', sourceDevice: 'Office' })
    );
    const panel = clipboardStore.panelItems;
    panel.push(...items);
    const fetched: unknown[] = [];
    const commands: string[] = [];
    installTauriInvoke((cmd, args) => {
      if (cmd === 'get_remote_file_status')
        return { online: true, ready: false, changed: false, received: 0, total: 512 };
      if (cmd === 'fetch_remote_files') {
        fetched.push(args?.id);
        if (args?.id === 'two') throw new Error('remote_no_space');
      } else commands.push(cmd);
      return null;
    });
    try {
      for (const id of ['three', 'two', 'one']) selectionStore.toggleSelected(id);
      await clipActions.startSequence();
      await clipActions.useSelectedClips();
      expect(fetched).toEqual(['three', 'two', 'three', 'two']);
      expect(commands).toEqual([]);
      expect([...selectionStore.selectedIds]).toEqual(['three', 'two', 'one']);
    } finally {
      panel.splice(-items.length);
      for (const item of items) clipDetails.remove(item.id);
    }
  });

  test('only one clipboard action can run, including copy and merge entry points', async () => {
    let finish!: (result: string) => void;
    let calls = 0;
    installTauriInvoke(() => {
      calls++;
      return new Promise<string>((resolve) => {
        finish = resolve;
      });
    });
    const first = clipActions.useClip(clip({ id: 'first' }));
    await clipActions.useClip(clip({ id: 'second' }));
    await clipActions.copyToClipboard(clip({ id: 'third' }));
    finish('copiedOnly');
    await first;
    expect(calls).toBe(1);
    expect(clipActions.isUsing).toBe(false);
    expect(clipActions.useNotice).toBe(i18n.t.copiedOnly);
  });

  test('search exposes the sentinel without rendering it', async () => {
    installTauriInvoke(() => Array.from({ length: 1001 }, (_, i) => clip({ id: String(i) })));
    clipboardStore.setSearchQuery('many');
    await clipboardStore.search('many');
    expect(clipboardStore.searchHasMore).toBe(true);
    expect(clipboardStore.searchResults.length).toBe(1000);
    await clipboardStore.clearSearch({ reload: false });
    expect(clipboardStore.searchHasMore).toBe(false);
  });
  test('shared detail requests cannot resurrect a deleted item or invalidate another item', async () => {
    const reads = new Map<string, (value: unknown) => void>();
    installTauriInvoke((cmd, args) => {
      if (cmd !== 'get_clip') return null;
      const id = String(args?.id);
      expect(reads.has(id)).toBe(false);
      return new Promise((resolve) => {
        reads.set(id, resolve);
      });
    });
    const detail = clipDetails.fetchFullClip('deleted-while-loading');
    const menu = clipDetails.fetchFullClip('deleted-while-loading');
    const kept = clipDetails.fetchFullClip('kept');
    await clipboardStore.deleteItem('deleted-while-loading');
    reads.get('kept')!({ id: 'kept', contentType: 'text', text: 'kept' });
    reads.get('deleted-while-loading')!({
      id: 'deleted-while-loading',
      contentType: 'text',
      text: 'private text',
      imageVersion: null,
    });
    expect(await detail).toBe(null);
    expect(await menu).toBe(null);
    expect((await kept)?.text).toBe('kept');
    expect(clipDetails.getCachedFullClip('deleted-while-loading')).toBe(undefined);
  });
  test('detail cache bounds text at sixteen, skips large text, and bounds images at four', async () => {
    installTauriInvoke((_cmd, args) =>
      String(args?.id).startsWith('image')
        ? {
            id: String(args?.id),
            contentType: 'image',
            text: '',
            imageVersion: 'version-1',
            truncated: false,
          }
        : {
            id: String(args?.id),
            contentType: 'text',
            text: 'x'.repeat(args?.id === 'large' ? 256 * 1024 + 1 : 10),
            imageVersion: null,
            truncated: false,
          }
    );
    for (let i = 0; i < 17; i++) await clipDetails.fetchFullClip(`bounded-${i}`);
    expect(clipDetails.getCachedFullClip('bounded-0')).toBeUndefined();
    expect(clipDetails.getCachedFullClip('bounded-16')).toBeDefined();
    await clipDetails.fetchFullClip('large');
    expect(clipDetails.getCachedFullClip('large')).toBeUndefined();
    for (let i = 0; i < 5; i++) {
      expect((await clipDetails.fetchFullClip(`image-${i}`))?.imageVersion).toBe('version-1');
    }
    expect(clipDetails.getCachedFullClip('image-0')).toBeUndefined();
    expect(clipDetails.getCachedFullClip('image-4')?.imageVersion).toBe('version-1');
  });

  test('a burst during history and search refreshes is coalesced without losing the last update', async () => {
    const reload = () =>
      (clipboardStore as unknown as { reloadFromBackend(): Promise<void> }).reloadFromBackend();
    let finishHistory!: (items: ClipItem[]) => void;
    let finishSearch!: (items: ClipItem[]) => void;
    let historyCalls = 0;
    let searchCalls = 0;
    installTauriInvoke((cmd) => {
      if (cmd === 'get_recent_clips') {
        historyCalls++;
        if (historyCalls === 1)
          return new Promise<RecentClipsPage>((resolve) => {
            finishHistory = (items) => resolve(recentPage(items));
          });
        return recentPage([clip({ id: 'latest' })]);
      }
      if (cmd === 'search_clips') {
        searchCalls++;
        if (searchCalls === 1)
          return new Promise<ClipItem[]>((resolve) => {
            finishSearch = resolve;
          });
        return [clip({ id: 'latest' })];
      }
      return [];
    });
    clipboardStore.searchQuery = 'needle';
    const first = reload();
    const burst = Array.from({ length: 20 }, reload);
    expect(historyCalls).toBe(1);
    finishHistory([]);
    while (!finishSearch) await Promise.resolve();
    expect(historyCalls).toBe(2);
    const last = reload();
    finishSearch([]);
    await Promise.all([first, ...burst, last]);
    expect(historyCalls).toBe(3);
    expect(searchCalls).toBe(2);
    expect(clipboardStore.searchResults[0].id).toBe('latest');
    await reload();
    expect(historyCalls).toBe(4);
  });

  test('togglePin updates optimistically, toasts only after success, and reloads on failure', async () => {
    let fail = false;
    const item = clip({ id: 'pin-me', timestamp: 10 });
    const freshItem = clip({ id: 'arrived-during-pin', timestamp: 20 });
    installTauriInvoke((cmd) => {
      if (cmd === 'toggle_pin' && fail) throw new Error('db locked');
      if (cmd === 'get_recent_clips') return recentPage(fail ? [freshItem] : []);
      if (cmd === 'get_pinned_clips') return [{ ...item, isPinned: true, pinOrder: 1 }];
      return null;
    });

    clipboardStore.recentItems = [item];
    await clipboardStore.togglePin('pin-me');
    expect(clipboardStore.pinnedItems.map((c) => c.id)).toEqual(['pin-me']);
    expect(toastStore.toasts.at(-1)?.type).toBe('pin');

    toastStore.toasts = [];
    fail = true;
    await clipboardStore.togglePin('pin-me');
    expect(clipboardStore.pinnedItems.map((c) => c.id)).toEqual(['pin-me']);
    expect(clipboardStore.recentItems.map((c) => c.id)).toEqual(['arrived-during-pin']);
    expect(toastStore.toasts.map((t) => t.type)).toEqual(['error']);
  });

  test('batchTogglePin sends only items changing state and reloads on error', async () => {
    const batchCalls: Array<Record<string, unknown> | undefined> = [];
    let fail = false;
    const pinned = clip({ id: 'p1', isPinned: true, pinOrder: 1, timestamp: 10 });
    const recent = clip({ id: 'r1', isPinned: false, pinOrder: null, timestamp: 20 });

    installTauriInvoke((cmd, args) => {
      if (cmd === 'batch_toggle_pin') {
        batchCalls.push(args);
        if (fail) throw new Error('write failed');
        return (args?.ids as string[]).length;
      }
      if (cmd === 'get_recent_clips') return recentPage(fail ? [recent] : []);
      if (cmd === 'get_pinned_clips')
        return fail ? [pinned] : [pinned, { ...recent, isPinned: true, pinOrder: 2 }];
      return null;
    });

    clipboardStore.pinnedItems = [pinned];
    clipboardStore.recentItems = [recent];
    await clipboardStore.batchTogglePin(['p1', 'r1']);
    expect(batchCalls).toEqual([{ ids: ['r1'], isPinned: true }]);
    expect(toastStore.toasts.at(-1)?.type).toBe('pin');

    toastStore.toasts = [];
    fail = true;
    await clipboardStore.batchTogglePin(['p1', 'r1']);
    expect(clipboardStore.recentItems.map((c) => c.id)).toEqual(['r1']);
    expect(clipboardStore.pinnedItems.map((c) => c.id)).toEqual(['p1']);
    expect(toastStore.toasts.map((t) => t.type)).toEqual(['error']);
  });

  test('switching the category during a search sends a new query for the new category', async () => {
    const filters: unknown[] = [];
    const pending: Array<(items: ClipItem[]) => void> = [];
    installTauriInvoke((cmd, args) => {
      if (cmd !== 'search_clips') return [];
      filters.push(args?.filter);
      return new Promise<ClipItem[]>((resolve) => pending.push(resolve));
    });
    clipboardStore.setSearchQuery('needle');
    const textSearch = clipboardStore.search('needle');
    clipboardStore.setFilter('text');
    clipboardStore.setFilter('files');
    expect(filters).toEqual([undefined, 'text', 'files']);
    pending[2]([clip({ id: 'file-hit', contentType: 'files' })]);
    pending[1]([clip({ id: 'text-hit' })]);
    pending[0]([clip({ id: 'any-hit' })]);
    await textSearch;
    await Promise.resolve();
    expect(clipboardStore.searchResults.map((item) => item.id)).toEqual(['file-hit']);
  });

  test('setFilter forwards category filter to backend history and search queries', async () => {
    const calls: Array<{ cmd: string; args?: Record<string, unknown> }> = [];
    installTauriInvoke((cmd, args) => {
      calls.push({ cmd, args });
      return cmd === 'get_recent_clips' ? recentPage([]) : [];
    });

    clipboardStore.setFilter('image', 'Editor');
    await Promise.resolve();
    expect(calls.find((c) => c.cmd === 'get_recent_clips')?.args).toEqual({
      limit: 100,
      filter: 'image',
      sourceApp: 'Editor',
    });

    calls.length = 0;
    clipboardStore.setSearchQuery('cat');
    await clipboardStore.search('cat');
    expect(calls.find((c) => c.cmd === 'search_clips')?.args).toEqual({
      query: 'cat',
      filter: 'image',
      sourceApp: 'Editor',
    });
  });
});

describe('copy history', () => {
  const anchor = clip({ id: 'anchor', timestamp: 30, copiedAt: 4.125 });
  const newer = clip({ id: 'newer', timestamp: 5 });
  const older = clip({ id: 'older', timestamp: 2.75 });

  test('merges concurrent pages by copy time and excludes removals during the read', async () => {
    const history = new CopyHistory(anchor, 2);
    const cursors: unknown[] = [];
    installTauriInvoke((_cmd, args) => {
      cursors.push(args?.cursor);
      if (!args?.cursor) return { items: [anchor, older], hasNewer: true, hasOlder: true };
      if ('newer' in (args.cursor as object))
        return { items: [newer], hasNewer: false, hasOlder: true };
      return { items: [clip({ id: 'trimmed' })], hasOlder: false, hasNewer: true };
    });
    await history.load();
    history.capture(clip({ id: 'outside', timestamp: 7 }));
    expect(history.items).toEqual([anchor, older]);
    const up = history.loadMore('newer');
    const down = history.loadMore('older');
    const incoming = clip({ id: 'new', timestamp: 8 });
    history.capture(incoming);
    history.remove(new Set(['trimmed', 'anchor']));
    expect(await up).toBe(2);
    expect(await down).toBe(0);
    expect(cursors).toEqual([
      null,
      { newer: { time: 4.125, id: 'anchor' } },
      { older: { time: 2.75, id: 'older' } },
    ]);
    expect(history.items).toEqual([incoming, newer, older]);
    expect(history.hasNewer || history.hasOlder).toBe(false);
    const repeated = { ...older, copiedAt: 9 };
    history.capture(repeated);
    expect(history.items).toEqual([repeated, incoming, newer]);
  });

  test('orders late images by copy time and ID both during and after the initial read', async () => {
    const history = new CopyHistory(anchor, 0);
    installTauriInvoke(() => ({ items: [anchor], hasNewer: false, hasOlder: false }));
    const image = clip({ id: 'image', contentType: 'image', timestamp: 10, copiedAt: 4.5 });
    const initial = history.load();
    history.capture(newer);
    history.capture(image);
    await initial;
    expect(history.items).toEqual([newer, image, anchor]);
    history.capture(older);
    const tied = { ...image, id: 'abc' };
    history.capture(tied);
    expect(history.items).toEqual([newer, image, tied, anchor, older]);
  });

  test('keeps captures at the newest end and discards pages after leaving', async () => {
    const history = new CopyHistory(anchor, 0);
    installTauriInvoke((_cmd, args) =>
      args?.cursor
        ? { items: [older], hasNewer: true, hasOlder: false }
        : { items: [anchor], hasNewer: false, hasOlder: true }
    );
    const initial = history.load();
    history.capture(newer);
    await initial;
    expect(history.items).toEqual([newer, anchor]);
    const page = history.loadMore('older');
    history.cancel();
    await page;
    expect(history.items).toEqual([newer, anchor]);
  });
});
