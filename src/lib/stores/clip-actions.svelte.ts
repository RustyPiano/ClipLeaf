import { invoke } from '@tauri-apps/api/core';
import { clipboardStore } from './clipboard.svelte';
import { clipDetails, isRemoteFileClip } from './clip-details.svelte';
import { selectionStore } from './selection.svelte';
import { toastStore } from './toast.svelte';
import { i18n } from '$lib/i18n';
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

  async useClip(
    item: ClipItem,
    mode: PasteMode = 'default',
    options: { plain?: boolean; action?: CopyAction } = {}
  ) {
    const used = await this.performUse(
      'paste_clip',
      { id: item.id, mode, action: options.action, plain: options.plain ?? this.takesPlainText },
      mode,
      [item]
    );
    if (used && item.isPinned) finishTip('favorite');
    if (used && item.hasHtml && options.plain !== undefined) finishTip('format');
  }

  private async performUse(
    command: string,
    args: Record<string, unknown>,
    mode: PasteMode,
    items: ClipItem[] = []
  ) {
    if (this.isUsing || clipboardStore.interactionPending) return false;
    const revision = selectionStore.beginUse();
    for (const item of items) {
      if (!isRemoteFileClip(item)) continue;
      const ready = await clipDetails.ensureFiles(item);
      if (
        ready === null ||
        !selectionStore.isCurrentUse(revision) ||
        clipboardStore.interactionPending
      )
        return false;
      if (!ready) {
        const reason = clipDetails.message(item);
        if (reason) toastStore.add(reason, 'error');
        return false;
      }
    }
    this.isUsing = true;
    this.useNotice = '';
    try {
      if (command === 'start_paste_sequence') {
        await invoke(command, args);
        return true;
      }
      const result = await invoke<UseOutcome>(command, args);
      this.used = true;
      clearTimeout(this.noticeTimer);
      if (result === 'copiedOnly') {
        this.useNotice = i18n.t.copiedOnly;
        this.noticeTimer = setTimeout(() => (this.useNotice = ''), 5000);
      }
      return true;
    } catch (error) {
      const isPaste =
        command === 'start_paste_sequence' || (mode === 'default') === clipboardStore.autoPaste;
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

  useDraft(text: string, mode: PasteMode = 'default') {
    return this.performUse('use_draft', { text, mode }, mode);
  }

  async startSequence() {
    if (selectionStore.selectedIds.size < 2) return;
    return this.useSelection('start_paste_sequence', 'default');
  }

  useSelectedClips(mode: PasteMode = 'default') {
    return this.useSelection('paste_clips', mode);
  }

  private async useSelection(command: 'start_paste_sequence' | 'paste_clips', mode: PasteMode) {
    const ids = [...selectionStore.selectedIds];
    if (!ids.length || clipboardStore.interactionPending) return;
    const selected = selectionStore.selectedItems(clipboardStore.panelItems);
    const args = command === 'paste_clips' ? { ids, mode } : { ids };
    const used = await this.performUse(command, args, mode, selected);
    if (used) selectionStore.clearSelection();
    return used;
  }

  async copyToClipboard(item: ClipItem, action: CopyAction = 'copy'): Promise<boolean> {
    const succeeded = await this.performUse(
      'copy_to_system_clipboard',
      { clipId: item.id, action },
      clipboardStore.autoPaste ? 'opposite' : 'default',
      [item]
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
