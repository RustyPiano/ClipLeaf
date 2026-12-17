import { expect, test, type Page } from '@playwright/test';
import type { SyncDevice, SyncStatus } from '../src/lib/types';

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
    device: { name: 'MacBook Pro', platform: 'macos' },
    devices: [],
    receiveToClipboard: null,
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
  const publish = () => w.emitTestEvent('sync-status', structuredClone(status));
  w.finishPairing = () => {
    status.devices.push(peer);
    publish();
    w.emitTestEvent('pairing-finished', { device: peer });
  };
  w.emitTestEvent = (event: string, payload: unknown = {}) => {
    for (const handler of listeners.get(event) ?? [])
      callbacks.get(handler)?.({ event, payload, id: handler });
  };
  const handleCommand = createHandler();
  w.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label }, currentWebview: { label } },
    transformCallback: (callback: (event: unknown) => void) => {
      callbacks.set(++nextId, callback);
      return nextId;
    },
    unregisterCallback: (id: number) => callbacks.delete(id),
    invoke: async (cmd: string, args: any = {}) => {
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

export function calls(page: Page, ...cmds: string[]): Promise<Call[]> {
  return page.evaluate(
    (cmds) => (window as any).calls.filter((call: Call) => cmds.includes(call.cmd)),
    cmds
  );
}
