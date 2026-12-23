import { invoke } from '@tauri-apps/api/core';
import { SvelteMap } from 'svelte/reactivity';
import { listen } from '@tauri-apps/api/event';
import { i18n } from '$lib/i18n';
import { phoneText } from '$lib/i18n/phone';
import { RequestSequencer } from '$lib/utils/request-sequencer';
import { userError } from '$lib/utils/user-error';
import { clipDetails, isRemoteFileClip } from './clip-details.svelte';
import { toastStore } from './toast.svelte';
import type { ClipItem, PhoneStatus } from '$lib/types';

const IDLE: PhoneStatus = { state: 'idle', phone: null, url: null };

class PhoneLink {
  status = $state.raw<PhoneStatus>(IDLE);
  dialog = $state.raw<{ pending: ClipItem | null } | null>(null);
  readonly progress = new SvelteMap<string, number>();
  private preparing = new Set<string>();

  get sending() {
    return this.progress.size;
  }
  private reads = new RequestSequencer();
  private subscription: Promise<unknown> | null = null;
  private disconnecting = false;

  get connected() {
    return this.status.state === 'connected';
  }

  async initialize() {
    const request = this.reads.next();
    try {
      this.subscription ??= Promise.all([
        listen<PhoneStatus>('phone-status', ({ payload }) => this.update(payload)),
        listen<[string, number]>('phone-send-progress', ({ payload: [id, percent] }) => {
          if (this.progress.has(id)) this.progress.set(id, percent);
        }),
      ]);
      await this.subscription;
      const status = await invoke<PhoneStatus>('get_phone_status');
      if (this.reads.isCurrent(request)) this.update(status);
    } catch (error) {
      if (this.reads.isCurrent(request)) toastStore.add(userError(error), 'error');
    }
  }

  private update(next: PhoneStatus) {
    this.reads.next();
    this.status = next;
    if (next.state !== 'connected' || !this.dialog) return;
    const pending = this.dialog.pending;
    this.dialog = null;
    toastStore.add(
      i18n.format(phoneText[i18n.locale].connected, { phone: next.phone ?? '' }),
      'success'
    );
    if (pending) void this.transmit(pending);
  }

  async start() {
    const request = this.reads.next();
    const status = await invoke<PhoneStatus>('start_phone_link');
    if (this.reads.isCurrent(request)) this.update(status);
  }

  cancel() {
    void invoke('cancel_phone_link').catch((error) => toastStore.add(userError(error), 'error'));
  }

  connect() {
    if (!this.connected) this.dialog = { pending: null };
  }

  closeDialog() {
    this.dialog = null;
  }

  send(item: ClipItem) {
    if (this.connected) return this.transmit(item);
    this.dialog = { pending: item };
  }

  async disconnect() {
    if (this.disconnecting) return;
    this.disconnecting = true;
    try {
      await invoke('disconnect_phone');
      this.update(IDLE);
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      this.disconnecting = false;
    }
  }

  async stop(id: string) {
    if (!this.progress.has(id)) return;
    if (this.preparing.has(id)) {
      clipDetails.cancel(id);
      return;
    }
    try {
      await invoke('cancel_phone_send', { id });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  private async transmit(item: ClipItem) {
    const { id } = item;
    if (this.progress.has(id)) return;
    const phone = this.status.phone ?? '';
    this.progress.set(id, 0);
    try {
      if (isRemoteFileClip(item)) {
        this.preparing.add(id);
        const ready = await clipDetails.ensureFiles(item);
        this.preparing.delete(id);
        if (ready === null) return;
        if (!ready) {
          const reason = clipDetails.message(item);
          if (reason) toastStore.add(reason, 'error');
          return;
        }
      }
      await invoke('send_to_phone', { id });
      toastStore.add(i18n.format(phoneText[i18n.locale].sent, { phone }), 'success');
    } catch (error) {
      const labels = phoneText[i18n.locale];
      if (error === 'Phone send cancelled') toastStore.add(labels.stopped, 'info');
      else if (error === 'Phone disconnected') {
        if (!this.disconnecting)
          toastStore.action(i18n.t.phoneDisconnected, labels.reconnect, () => this.send(item));
      } else toastStore.add(userError(error, 'sendToPhoneFailed'), 'error');
    } finally {
      this.preparing.delete(id);
      this.progress.delete(id);
    }
  }
}

export const phoneLink = new PhoneLink();
