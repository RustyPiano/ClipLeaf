import { expect, test, type Locator, type Page } from '@playwright/test';
import type { PhoneStatus, RemoteFileStatus, SyncDevice, SyncStatus } from '../src/lib/types';

type CommandHandler = (cmd: string, args: any) => unknown;
export type Call = { cmd: string; args: any };

function installTauriMock(label: string, createHandler: () => CommandHandler) {
  const w = window as any;
  const callbacks = new Map<number, (event: unknown) => void>();
  const listeners = new Map<string, number[]>();
  let nextId = 0;
  w.calls = [];
  w.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: (_event: string, id: number) => callbacks.delete(id),
  };
  const status: SyncStatus = {
    device: { id: 'local', name: 'MacBook Pro', platform: 'macos' },
    devices: [],
    receiveToClipboard: null,
    syncHistory: false,
    syncFavorites: null,
    favorites: 0,
    keptFavorites: 0,
  };
  w.syncStatus = status;
  const peer: SyncDevice = {
    id: 'office',
    name: 'Office PC',
    platform: 'windows',
    connected: true,
    lastSeen: null,
  };
  w.peer = peer;
  const remote: Record<string, RemoteFileStatus> = {};
  w.remote = remote;
  const downloads = new Map<string, { done: Promise<null>; finish: (error?: string) => void }>();
  w.progressFiles = (id: string, received: number, total: number) => {
    Object.assign(remote[id], { received, total });
    w.emitTestEvent('remote-files-progress', { id, received, total });
  };
  w.finishFiles = (id: string, error?: string) => downloads.get(id)!.finish(error);
  const publish = () => w.emitTestEvent('sync-status', structuredClone(status));
  w.finishPairing = () => {
    status.devices.push(peer);
    publish();
    w.emitTestEvent('pairing-finished', { device: peer });
  };
  const phone: PhoneStatus = { state: 'idle', phone: null, url: null, sessionId: null };
  let session = 0;
  let phoneLinks = 0;
  const outgoing = new Map<string, (error?: string) => void>();
  const publishPhone = (next: PhoneStatus) => {
    Object.assign(phone, next);
    w.emitTestEvent('phone-status', structuredClone(phone));
  };
  w.connectPhone = (name = 'iPhone') =>
    publishPhone({
      state: 'connected',
      phone: name,
      url: null,
      sessionId: phone.sessionId ?? String(++session),
    });
  w.phoneOffline = () => publishPhone({ ...phone, state: 'reconnecting' });
  w.endPhoneLink = () => publishPhone({ state: 'idle', phone: null, url: null, sessionId: null });
  w.emitTestEvent = (event: string, payload: unknown = {}) => {
    for (const handler of listeners.get(event) ?? [])
      callbacks.get(handler)?.({ event, payload, id: handler });
  };
  const handleCommand = createHandler();
  w.__TAURI_INTERNALS__ = {
    convertFileSrc: (path: string, protocol = 'asset') =>
      `${location.origin}/${protocol}/${encodeURIComponent(path)}`,
    metadata: { currentWindow: { label }, currentWebview: { label } },
    transformCallback: (callback: (event: unknown) => void) => {
      callbacks.set(++nextId, callback);
      return nextId;
    },
    unregisterCallback: (id: number) => callbacks.delete(id),
    invoke: async (cmd: string, args: any = {}, options?: { headers: Record<string, string> }) => {
      if (cmd === 'save_annotation') {
        const id = new Headers(options?.headers).get('clip-id');
        if (!id || !(args instanceof Uint8Array) || !(args.buffer instanceof ArrayBuffer))
          throw new Error('Invalid annotation request');
        const header = new DataView(args.buffer, args.byteOffset, args.byteLength);
        const length = header.getUint32(0);
        const width = header.getUint32(4);
        const height = header.getUint32(8);
        const json = new TextDecoder().decode(args.subarray(12, 12 + length));
        const pixels = new Uint8ClampedArray(
          args.buffer,
          args.byteOffset + 12 + length,
          args.byteLength - 12 - length
        );
        const image = new ImageData(pixels, width, height);
        w.calls.push({ cmd, args: { id, document: JSON.parse(json), width, height } });
        return handleCommand(cmd, { id, json, image });
      }
      w.calls.push({ cmd, args });
      if (cmd === 'plugin:event|listen') {
        listeners.set(args.event, [...(listeners.get(args.event) ?? []), args.handler]);
        return args.handler;
      }
      if (cmd === 'plugin:event|emit' || cmd === 'plugin:event|emit_to') {
        w.emitTestEvent(args.event, args.payload);
        return null;
      }
      if (cmd === 'get_sync_status') return structuredClone(status);
      if (cmd === 'get_phone_status') return structuredClone(phone);
      if (cmd === 'start_phone_link') {
        if (w.holdPhoneLink) await new Promise<void>((resolve) => (w.releasePhoneLink = resolve));
        if (w.phoneLinkError) throw w.phoneLinkError;
        if (phone.state === 'connected' || phone.state === 'reconnecting')
          throw 'Already connected';
        const secret = Array.from({ length: 150 }, (_, i) =>
          'k7Qz2LmX9pRvT4bWc8NdYh3sJf6GaE5u'.charAt((i * 7 + ++phoneLinks) % 32)
        ).join('');
        publishPhone({
          state: 'waiting',
          phone: null,
          url: 'https://clipleaf.app/m/#' + secret,
          sessionId: String(++session),
        });
        return structuredClone(phone);
      }
      if (cmd === 'cancel_phone_link') {
        if (phone.state === 'waiting' && phone.sessionId === args.sessionId) w.endPhoneLink();
        return null;
      }
      if (cmd === 'disconnect_phone') {
        if (args.sessionId !== phone.sessionId) throw 'Phone disconnected';
        w.endPhoneLink();
        return null;
      }
      if (cmd === 'cancel_phone_send') {
        if (args.sessionId !== phone.sessionId) throw 'Phone disconnected';
        outgoing.get(args.id)?.('Phone send cancelled');
        return null;
      }
      if (cmd === 'send_to_phone') {
        if (w.holdSend)
          await new Promise<void>((resolve, reject) => {
            const finish = (error?: string) => {
              outgoing.delete(args.id);
              if (error) reject(error);
              else resolve();
            };
            outgoing.set(args.id, finish);
            w.finishSend = finish;
          });
        if (phone.state !== 'connected' || args.sessionId !== phone.sessionId)
          throw 'Phone disconnected';
        if (w.sendError) throw w.sendError;
        return w.sentItems ?? 1;
      }
      if (cmd === 'get_remote_file_status') {
        if (w.statusError) throw w.statusError;
        return structuredClone(remote[args.id]);
      }
      if (cmd === 'cancel_remote_files') {
        downloads.get(args.id)?.finish('remote_cancelled');
        return null;
      }
      if (cmd === 'fetch_remote_files') {
        const id = args.id;
        const active = downloads.get(id);
        if (active) return active.done;
        const file = remote[id];
        if (!file.online) throw 'remote_device_offline';
        let finish!: (error?: string) => void;
        const done = new Promise<null>((resolve, reject) => {
          finish = (error) => {
            downloads.delete(id);
            if (error) return reject(error);
            file.received = file.total;
            file.ready = true;
            resolve(null);
          };
        });
        downloads.set(id, { done, finish });
        if (w.fastFiles) finish();
        return done;
      }
      if (cmd === 'start_pairing') {
        return {
          code: w.pairingCode ?? 'ABCD2345EFGH',
          expiresAt: Date.now() / 1000 + 600,
        };
      }
      if (cmd === 'cancel_pairing') {
        w.rejectPairing?.('pairing_cancelled');
        return null;
      }
      if (cmd === 'join_with_code') {
        if (w.pairingError) throw w.pairingError;
        if (args.code !== 'ABCD2345EFGH') throw 'pairing_code_invalid';
        if (w.holdPairing)
          await new Promise<void>((resolve, reject) => {
            w.acceptPairing = resolve;
            w.rejectPairing = reject;
          });
        status.devices.push(peer);
        publish();
        return structuredClone(peer);
      }
      if (cmd === 'set_sync_choices') {
        if (w.failChoices) throw new Error('Save failed');
        status.receiveToClipboard = args.receiveToClipboard;
        status.syncHistory = args.syncHistory;
        status.syncFavorites = args.syncFavorites;
        publish();
        return structuredClone(status);
      }
      if (cmd === 'rename_sync_device') {
        const device =
          args.id === null ? status.device : status.devices.find((d) => d.id === args.id);
        if (!device) throw new Error('Unknown device');
        device.name = args.name;
        publish();
        return null;
      }
      if (cmd === 'remove_sync_device' || cmd === 'leave_sync_group') {
        status.devices =
          cmd === 'leave_sync_group' ? [] : status.devices.filter((d) => d.id !== args.id);
        if (!status.devices.length) {
          status.receiveToClipboard = null;
          status.syncHistory = false;
          status.syncFavorites = null;
        }
        publish();
        return null;
      }
      return handleCommand(cmd, args);
    },
  };
}

export function useTauriMock(label: string, createHandler: () => CommandHandler) {
  test.beforeEach(async ({ page }) => {
    await page.addInitScript({
      content: `(${installTauriMock})(${JSON.stringify(label)}, ${createHandler});`,
    });
  });
  test.afterEach(async ({ page }) => {
    expect(await page.pageErrors({ filter: 'all' })).toEqual([]);
  });
}

export async function hold(page: Page, command: string) {
  const gate = await page.evaluateHandle((command) => {
    const api = (window as any).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    let release!: () => void;
    const pending = new Promise<void>((resolve) => (release = resolve));
    const state = { waiting: false, release };
    api.invoke = async (cmd: string, ...args: unknown[]) => {
      if (cmd !== command) return invoke(cmd, ...args);
      api.invoke = invoke;
      const result = await invoke(cmd, ...args);
      state.waiting = true;
      await pending;
      return result;
    };
    return state;
  }, command);
  return {
    waiting: () => page.waitForFunction((state) => state.waiting, gate),
    release: () => gate.evaluate((state) => state.release()),
  };
}

export async function expectFixedWindow(page: Page) {
  for (const root of [page.locator('html'), page.locator('body')]) {
    await expect(root).toHaveCSS('overflow', 'hidden');
    await expect(root).toHaveCSS('overscroll-behavior', 'none');
  }
}

export async function expectInternalScroll(panel: Locator, scroller: Locator) {
  const page = panel.page();
  await expect(scroller).toHaveCSS('overscroll-behavior', 'contain');
  expect(await scroller.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
  await scroller.hover();
  await scroller.evaluate((el) => (el.scrollTop = 0));
  const bounds = await panel.evaluate((el) => el.getBoundingClientRect().toJSON());
  for (const [x, y] of [
    [160, 0],
    [0, -160],
    [0, 160],
  ]) {
    await page.mouse.wheel(x, y);
    if (y > 0) await expect.poll(() => scroller.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    const position = await panel.evaluate(async (el) => {
      await new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      );
      const { scrollLeft, scrollTop } = document.scrollingElement!;
      return { scrollLeft, scrollTop, bounds: el.getBoundingClientRect().toJSON() };
    });
    expect(position).toEqual({ scrollLeft: 0, scrollTop: 0, bounds });
  }
}

export function calls(page: Page, ...cmds: string[]): Promise<Call[]> {
  return page.evaluate(
    (cmds) => (window as any).calls.filter((call: Call) => cmds.includes(call.cmd)),
    cmds
  );
}
