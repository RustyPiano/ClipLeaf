import { invoke } from '@tauri-apps/api/core';
import { outputName } from '$lib/actions/text';
import { clipboardStore } from './clipboard.svelte';
import { clipDetails, isRemoteFileClip } from './clip-details.svelte';
import { selectionStore } from './selection.svelte';
import { toastStore } from './toast.svelte';
import { i18n } from '$lib/i18n';
import { finishTip } from '$lib/utils/quickbar-tips.svelte';
import { userError } from '$lib/utils/user-error';
import type {
  ClipItem,
  CopyAction,
  ImagePreview,
  PasteMode,
  TableLayout,
  UseOutcome,
} from '$lib/types';
import {
  favoriteTemplate,
  fillTemplate,
  templateValues,
  canBeTemplate,
  type Template,
} from '$lib/utils/template';

export interface TemplateForm {
  item: ClipItem;
  mode: PasteMode;
  template: Template;
  values: string[];
}

type SelectionOutput = { layout: TableLayout } | { separator: string } | { bundleFiles: true };

type TakeOptions = { plain?: boolean; action?: CopyAction; literal?: boolean; copyOnly?: boolean };

class ClipActions {
  form = $state.raw<TemplateForm | null>(null);
  isUsing = $state(false);
  dragging = $state(false);
  useNotice = $state('');
  useCount = $state(0);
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

  async revealInFolder(paths: string[]) {
    try {
      await invoke('reveal_in_folder', { paths });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  get takesPlainText(): boolean {
    return clipboardStore.pasteFormat !== 'original';
  }

  async useClip(item: ClipItem, mode: PasteMode = 'default', options: TakeOptions = {}) {
    await this.takeSingle(item, mode, options);
  }

  private async takeSingle(item: ClipItem, mode: PasteMode, options: TakeOptions) {
    if (this.isUsing || clipboardStore.interactionPending) return false;
    const action = options.action ?? 'copy';
    if (action === 'copy' && canBeTemplate(item)) {
      const revision = selectionStore.beginUse();
      const current = () =>
        selectionStore.isCurrentUse(revision) && !clipboardStore.interactionPending;
      const detail = await clipDetails.fetchFullClip(item.id);
      if (!detail || !current()) return false;
      const template = favoriteTemplate(item, detail);
      if (template) {
        if (options.literal) return this.useTemplate(item, mode);
        let clipboard = '';
        if (template.fields.some((field) => field.automatic === 'clipboard')) {
          try {
            clipboard = await invoke<string>('read_clipboard_text');
          } catch {
            if (current()) toastStore.add(i18n.t.clipboardUnavailable, 'error');
            return false;
          }
          if (!current()) return false;
        }
        const values = templateValues(template, clipboard, new Date());
        if (values.every(Boolean))
          return this.useTemplate(item, mode, fillTemplate(template, values));
        this.form = { item, template, mode, values };
        return false;
      }
    }
    if (options.copyOnly)
      return this.performUse('copy_to_system_clipboard', { clipId: item.id, action }, mode, [item]);
    const used = await this.performUse(
      'paste_clip',
      { id: item.id, mode, action: options.action, plain: options.plain ?? this.takesPlainText },
      mode,
      [item]
    );
    if (used && item.isPinned) finishTip('favorite');
    return used;
  }

  async useTemplate(item: ClipItem, mode: PasteMode, templateText?: string) {
    const used = await this.performUse(
      'paste_clip',
      { id: item.id, mode, plain: true, templateText },
      mode
    );
    if (used) {
      this.form = null;
      finishTip('favorite');
    }
    return used;
  }

  async ensureRemoteFiles(items: ClipItem[], revision: number) {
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
    return true;
  }

  private async performUse(
    command: string,
    args: Record<string, unknown>,
    mode: PasteMode,
    items: ClipItem[] = []
  ) {
    if (this.isUsing || clipboardStore.interactionPending) return false;
    const revision = selectionStore.beginUse();
    if (
      items.some(isRemoteFileClip) &&
      (!(await this.ensureRemoteFiles(items, revision)) || !selectionStore.isCurrentUse(revision))
    )
      return false;
    this.isUsing = true;
    this.useNotice = '';
    const sequence = command === 'start_paste_sequence' || command === 'start_fragment_sequence';
    try {
      if (sequence) {
        await invoke(command, args);
        return true;
      }
      const result = await invoke<UseOutcome>(command, args);
      this.useCount++;
      clearTimeout(this.noticeTimer);
      if (result === 'copiedOnly') {
        this.useNotice = i18n.t.copiedOnly;
        this.noticeTimer = setTimeout(() => (this.useNotice = ''), 5000);
      } else if (
        result === 'copied' &&
        clipboardStore.keepOpen &&
        command !== 'copy_to_system_clipboard'
      ) {
        this.useNotice = i18n.t.copied;
        this.noticeTimer = setTimeout(() => (this.useNotice = ''), 1500);
      }
      return true;
    } catch (error) {
      const isPaste = sequence || (mode === 'default') === clipboardStore.autoPaste;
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

  useCells(cells: string[][], mode: PasteMode, plain: boolean, copyOnly: boolean) {
    return this.performUse('use_draft', { cells, mode: copyOnly ? 'copy' : mode, plain }, mode);
  }

  useFiles(item: ClipItem, indices: number[], mode: PasteMode, copyOnly: boolean) {
    return this.performUse(
      'use_file_selection',
      { id: item.id, indices, mode: copyOnly ? 'copy' : mode },
      mode,
      [item]
    );
  }

  useFile(id: string, mode: PasteMode, name?: string) {
    return this.performUse('use_clip_file', { id, mode, name }, mode);
  }

  async drag(source: ClipItem) {
    if (this.isUsing || clipboardStore.interactionPending) return;
    const inSelection = selectionStore.selectedIds.has(source.id);
    const selected = inSelection
      ? selectionStore.selectedItems(clipboardStore.panelItems)
      : [source];
    if (inSelection && selected.length !== selectionStore.selectedIds.size) {
      toastStore.add(i18n.t.operationFailed, 'error');
      return;
    }
    const items = selected.map((item) => [
      item.id,
      item.contentType === 'files' ? null : outputName(item, i18n.locale === 'zh-CN'),
    ]);
    selectionStore.cancelUse();
    this.isUsing = true;
    this.dragging = true;
    try {
      await invoke('drag_clips', { sourceId: source.id, items });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      this.dragging = false;
      this.isUsing = false;
    }
  }

  async saveFile(id: string, name: string) {
    if (this.isUsing) return;
    this.isUsing = true;
    try {
      if (await invoke<boolean>('save_clip_file', { id, name }))
        toastStore.add(i18n.t.saved, 'success');
    } catch (error) {
      toastStore.add(userError(error, 'fileSaveFailed'), 'error');
    } finally {
      this.isUsing = false;
    }
  }

  prepareImage(ids: string[], horizontal: boolean, targetKb?: number) {
    return invoke<ImagePreview>('prepare_image', { ids, horizontal, targetKb });
  }

  discardImage(token: number) {
    void invoke('discard_image', { token }).catch((error) =>
      toastStore.add(userError(error), 'error')
    );
  }

  async useImage(token: number, mode: PasteMode, name?: string) {
    const used = await this.performUse('use_image_result', { token, mode, name }, mode);
    if (used && !name && !clipboardStore.keepOpen) selectionStore.clearSelection();
    return used;
  }

  async startSequence() {
    if (selectionStore.selectedIds.size < 2) return;
    return this.useSelection('start_paste_sequence', 'default');
  }

  startFragments(fragments: string[]) {
    return this.performUse('start_fragment_sequence', { fragments }, 'default');
  }

  useSelectedClips(mode: PasteMode = 'default', output?: SelectionOutput) {
    return this.useSelection('paste_clips', mode, output);
  }

  private async useSelection(
    command: 'start_paste_sequence' | 'paste_clips',
    mode: PasteMode,
    options?: SelectionOutput
  ) {
    const ids = [...selectionStore.selectedIds];
    if (!ids.length || clipboardStore.interactionPending) return;
    const selected = selectionStore.selectedItems(clipboardStore.panelItems);
    if (
      command === 'paste_clips' &&
      selected.length === ids.length &&
      selected.every((item) => item.contentType === 'image')
    ) {
      if (this.isUsing) return;
      const revision = selectionStore.beginUse();
      this.isUsing = true;
      let image: ImagePreview;
      try {
        image = await this.prepareImage(ids, localStorage.getItem('action-option-stitch') === '1');
      } catch (error) {
        if (selectionStore.isCurrentUse(revision)) toastStore.add(userError(error), 'error');
        return false;
      } finally {
        this.isUsing = false;
      }
      if (!selectionStore.isCurrentUse(revision) || clipboardStore.interactionPending) {
        this.discardImage(image.token);
        return false;
      }
      const used = await this.useImage(image.token, mode);
      if (!used) this.discardImage(image.token);
      return used;
    }
    const args = command === 'paste_clips' ? { ids, mode, ...options } : { ids };
    const used = await this.performUse(command, args, mode, selected);
    if (used && (command === 'start_paste_sequence' || !clipboardStore.keepOpen))
      selectionStore.clearSelection();
    return used;
  }

  async copyToClipboard(item: ClipItem, action: CopyAction = 'copy'): Promise<boolean> {
    const succeeded = await this.takeSingle(
      item,
      clipboardStore.autoPaste ? 'opposite' : 'default',
      { action, copyOnly: true }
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
