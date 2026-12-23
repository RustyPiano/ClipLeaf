import { invoke } from '@tauri-apps/api/core';
import { SvelteMap } from 'svelte/reactivity';
import { listen } from '@tauri-apps/api/event';
import { i18n } from '$lib/i18n';
import { phoneText } from '$lib/i18n/phone';
import { RequestSequencer } from '$lib/utils/request-sequencer';
import { decodeFilePaths, fileBasename } from '$lib/utils/clip-items';
import { userError } from '$lib/utils/user-error';
import { clipDetails, isRemoteFileClip } from './clip-details.svelte';
import { toastStore } from './toast.svelte';
import type { ClipItem, PhoneStatus } from '$lib/types';

type Send = { item: ClipItem; withoutLocation: boolean };

export function sendSummary(item: ClipItem) {
  if (item.label) return item.label;
  if (item.contentType === 'files') {
    const name = fileBasename(decodeFilePaths(item)[0]);
    return item.fileCount > 1 ? name + ' +' + (item.fileCount - 1) : name;
  }
  if (item.contentType === 'image')
    return [
      i18n.t.image,
      item.imageWidth && item.imageWidth + ' × ' + item.imageHeight,
      item.sourceApp,
    ]
      .filter(Boolean)
      .join(' · ');
  const text = item.content.trim().replace(/\s+/g, ' ');
  const characters = Array.from(text);
  return characters.length > 32 ? characters.slice(0, 32).join('') + '…' : text;
}

class PhoneLink {
  status = $state.raw<PhoneStatus>({ state: 'idle', phone: null, url: null, sessionId: null });
  dialog = $state.raw<{ pending: Send; sessionId?: string } | null>(null);
  readonly progress = new SvelteMap<string, number>();
  private preparing = new Map<string, Send>();
  private retries = new Map<string, () => void>();
  private reads = new RequestSequencer();
  private subscription: Promise<unknown> | null = null;
  private disconnecting = false;

  get connected() {
    return this.status.state === 'connected';
  }

  get reconnecting() {
    return this.status.state === 'reconnecting';
  }

  get title() {
    const key = this.reconnecting ? 'reconnecting' : this.progress.size ? 'sending' : 'connected';
    return i18n.format(phoneText[i18n.locale][key], { phone: this.status.phone ?? '' });
  }

  async initialize() {
    const request = this.reads.next();
    try {
      this.subscription ??= Promise.all([
        listen<PhoneStatus>('phone-status', ({ payload }) => this.update(payload)),
        listen<[string, string, number]>(
          'phone-send-progress',
          ({ payload: [session, id, percent] }) => {
            if (this.status.sessionId === session && this.progress.has(id))
              this.progress.set(id, percent);
          }
        ),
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
    if (next.sessionId !== this.status.sessionId) {
      if (!next.sessionId && !this.disconnecting)
        for (const send of this.preparing.values()) this.offerRetry(send);
      this.progress.clear();
      this.preparing.clear();
    }
    this.status = next;
    if (!this.connected) return;
    for (const dismiss of this.retries.values()) dismiss();
    this.retries.clear();
    this.sendAfterPairing();
  }

  private sendAfterPairing() {
    if (!this.connected || !this.dialog || this.dialog.sessionId !== this.status.sessionId) return;
    const { pending } = this.dialog;
    this.closeDialog();
    toastStore.add(this.title, 'success');
    void this.transmit(pending);
  }

  async start() {
    const dialog = this.dialog;
    const request = this.reads.next();
    const status = await invoke<PhoneStatus>('start_phone_link');
    if (dialog && dialog === this.dialog && status.sessionId)
      this.dialog = { pending: dialog.pending, sessionId: status.sessionId };
    if (this.reads.isCurrent(request)) this.update(status);
    else this.sendAfterPairing();
    return status.sessionId;
  }

  cancel(sessionId: string) {
    void invoke('cancel_phone_link', { sessionId }).catch((error) =>
      toastStore.add(userError(error), 'error')
    );
  }

  closeDialog() {
    this.dialog = null;
  }

  send(item: ClipItem) {
    const pending = { item, withoutLocation: clipDetails.withoutLocation.has(item.id) };
    if (this.connected) return this.transmit(pending);
    if (this.reconnecting) {
      toastStore.add(this.title, 'info');
      return;
    }
    this.dialog = { pending };
  }

  async disconnect() {
    if (this.disconnecting) return;
    this.disconnecting = true;
    try {
      await invoke('disconnect_phone', { sessionId: this.status.sessionId });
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
      await invoke('cancel_phone_send', { id, sessionId: this.status.sessionId });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  invalidate(id: string) {
    this.retries.get(id)?.();
    this.retries.delete(id);
    if (this.dialog?.pending.item.id === id) this.closeDialog();
    this.preparing.delete(id);
  }

  private offerRetry(pending: Send) {
    const id = pending.item.id;
    this.retries.get(id)?.();
    const message = sendSummary(pending.item) + ' · ' + i18n.t.phoneDisconnected;
    const dismiss = toastStore.action(
      message,
      phoneText[i18n.locale].reconnect,
      () => {
        this.retries.delete(id);
        this.dialog = { pending };
      },
      () => this.retries.delete(id)
    );
    this.retries.set(id, dismiss);
  }

  private async transmit(pending: Send) {
    const { item } = pending;
    const { id } = item;
    const { sessionId, phone } = this.status;
    if (!sessionId || !phone || this.progress.has(id)) return;
    this.progress.set(id, 0);
    try {
      if (isRemoteFileClip(item)) {
        this.preparing.set(id, pending);
        const ready = await clipDetails.ensureFiles(item);
        if (this.status.sessionId !== sessionId || this.preparing.get(id) !== pending) return;
        this.preparing.delete(id);
        if (ready === null) return;
        if (!ready) {
          const reason = clipDetails.message(item);
          if (reason) toastStore.add(reason, 'error');
          return;
        }
      }
      const withoutLocation = pending.withoutLocation || clipDetails.withoutLocation.has(id);
      const sent = await invoke<number>('send_to_phone', { id, sessionId, withoutLocation });
      if (this.status.sessionId !== sessionId) return;
      const labels = phoneText[i18n.locale];
      if (item.contentType === 'files' && sent < item.fileCount)
        toastStore.add(labels.sentFiles(phone, sent, item.fileCount - sent), 'info');
      else toastStore.add(i18n.format(labels.sent, { phone }), 'success');
    } catch (error) {
      const labels = phoneText[i18n.locale];
      if (error === 'Phone send cancelled') toastStore.add(labels.stopped, 'info');
      else if (error === 'Phone disconnected') {
        if (this.disconnecting || (this.status.sessionId && this.status.sessionId !== sessionId))
          return;
        this.offerRetry(pending);
      } else toastStore.add(userError(error, 'sendToPhoneFailed'), 'error');
    } finally {
      if (this.status.sessionId === sessionId) {
        this.preparing.delete(id);
        this.progress.delete(id);
      }
    }
  }
}

export const phoneLink = new PhoneLink();
