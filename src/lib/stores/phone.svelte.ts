import { invoke } from '@tauri-apps/api/core';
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
  sending = $state(0);
  private reads = new RequestSequencer();
  private subscription: Promise<unknown> | null = null;
  private disconnecting = false;

  get connected() {
    return this.status.state === 'connected';
  }

  async initialize() {
    const request = this.reads.next();
    try {
      this.subscription ??= listen<PhoneStatus>('phone-status', ({ payload }) =>
        this.update(payload)
      );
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

  private async transmit(item: ClipItem) {
    const phone = this.status.phone ?? '';
    this.sending++;
    try {
      if (isRemoteFileClip(item)) {
        const ready = await clipDetails.ensureFiles(item);
        if (ready === null) return;
        if (!ready) {
          const reason = clipDetails.message(item);
          if (reason) toastStore.add(reason, 'error');
          return;
        }
      }
      await invoke('send_to_phone', { id: item.id });
      toastStore.add(i18n.format(phoneText[i18n.locale].sent, { phone }), 'success');
    } catch (error) {
      toastStore.add(userError(error, 'sendToPhoneFailed'), 'error');
    } finally {
      this.sending--;
    }
  }
}

export const phoneLink = new PhoneLink();
