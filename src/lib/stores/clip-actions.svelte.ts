import { invoke } from '@tauri-apps/api/core';
import { clipboardStore } from './clipboard.svelte';
import { selectionStore } from './selection.svelte';
import { toastStore } from './toast.svelte';
import { i18n } from '$lib/i18n';
import { quickbarLabels } from '$lib/i18n/quickbar';
import { finishTip } from '$lib/utils/quickbar-tips.svelte';
import { userError } from '$lib/utils/user-error';
import type { ClipItem, CopyAction, PasteMode, UseOutcome } from '$lib/types';

class ClipActions {
  isUsing = $state(false);
  useNotice = $state('');
  used = $state(false);
  private noticeTimer: ReturnType<typeof setTimeout> | undefined;

  get alternateFormatLabel(): string {
    const t = i18n.t;
    if (clipboardStore.autoPaste) return this.takesPlainText ? t.pasteRich : t.pastePlain;
    return this.takesPlainText ? t.copyRich : t.copyPlain;
  }

  async openClipUrl(id: string) {
    try {
      await invoke('open_clip_url', { id });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async openUrl(url: string) {
    try {
      await invoke('open_url', { url });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async revealInFolder(path: string) {
    try {
      await invoke('reveal_in_folder', { path });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  get takesPlainText(): boolean {
    return clipboardStore.pasteFormat !== 'original';
  }

  async useClip(item: ClipItem, mode: PasteMode = 'default', options: { plain?: boolean } = {}) {
    const used = await this.performUse(
      'paste_clip',
      { id: item.id, mode, plain: options.plain ?? this.takesPlainText },
      mode
    );
    if (used && item.isPinned) finishTip('favorite');
    if (used && item.hasHtml && options.plain !== undefined) finishTip('format');
  }

  private async performUse(command: string, args: Record<string, unknown>, mode: PasteMode) {
    if (this.isUsing || clipboardStore.interactionPending) return false;
    selectionStore.cancelUse();
    this.isUsing = true;
    this.useNotice = '';
    try {
      const result = await invoke<UseOutcome>(command, args);
      this.used = true;
      clearTimeout(this.noticeTimer);
      if (result === 'copiedOnly') {
        this.useNotice = i18n.t.copiedOnly;
        this.noticeTimer = setTimeout(() => (this.useNotice = ''), 5000);
      }
      return true;
    } catch (error) {
      const isPaste = (mode === 'default') === clipboardStore.autoPaste;
      const failure = isPaste ? 'pasteFailed' : 'copyFailed';
      toastStore.add(
        userError(error, args.action === 'withoutLocation' ? 'photoCopyFailed' : failure),
        'error'
      );
      return false;
    } finally {
      this.isUsing = false;
    }
  }

  useDraft(text: string) {
    return this.performUse('use_draft', { text }, 'default');
  }

  async startSequence() {
    if (this.isUsing || clipboardStore.interactionPending || selectionStore.selectedIds.size < 2)
      return;
    selectionStore.cancelUse();
    this.isUsing = true;
    try {
      await invoke('start_paste_sequence', { ids: [...selectionStore.selectedIds] });
      selectionStore.clearSelection();
      return true;
    } catch (error) {
      toastStore.add(userError(error, 'pasteFailed'), 'error');
    } finally {
      this.isUsing = false;
    }
  }

  async useSelectedClips(mode: PasteMode = 'default') {
    const ids = [...selectionStore.selectedIds];
    if (!ids.length || clipboardStore.interactionPending) return;
    if (await this.performUse('paste_clips', { ids, mode }, mode)) {
      selectionStore.clearSelection();
    }
  }

  async copyToClipboard(item: ClipItem, action: CopyAction = 'copy'): Promise<boolean> {
    const succeeded = await this.performUse(
      'copy_to_system_clipboard',
      { clipId: item.id, action },
      clipboardStore.autoPaste ? 'opposite' : 'default'
    );
    if (succeeded && action !== 'copy') {
      toastStore.add(i18n.t.copied, 'success');
    }
    return succeeded;
  }

  async decodeQrCode(id: string): Promise<string | null> {
    try {
      return (await invoke<string | null>('decode_qr_code', { id })) ?? '';
    } catch (error) {
      toastStore.add(userError(error), 'error');
      return null;
    }
  }

  async copyQrContent(id: string) {
    const request = selectionStore.beginUse();
    const value = await this.decodeQrCode(id);
    if (!selectionStore.isCurrentUse(request) || value === null) return;
    if (!value) toastStore.add(quickbarLabels[i18n.locale].noQr);
    else if (await this.copyPlainText(value)) toastStore.add(i18n.t.copied, 'success');
  }

  async copyPlainText(text: string): Promise<boolean> {
    selectionStore.cancelUse();
    try {
      await invoke('copy_plain_text', { text });
      return true;
    } catch (error) {
      toastStore.add(userError(error), 'error');
      return false;
    }
  }
}

export const clipActions = new ClipActions();
