import { practice } from './practice.svelte';
import { settingsText } from '$lib/i18n/settings';
import { invoke } from '@tauri-apps/api/core';
import { outputName, transformLines } from '$lib/actions/text';
import { clipboardStore } from './clipboard.svelte';
import { remoteMessage } from '$lib/i18n/preview';
import { clipDetails, isRemoteFileClip } from './clip-details.svelte';
import { selectionKind, selectionOutput } from './selection-output.svelte';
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
  emptyField,
  favoriteTemplate,
  parseTemplate,
  fillTemplate,
  templateValues,
  templateFits,
  canBeTemplate,
  type Template,
} from '$lib/utils/template';

export interface TemplateForm {
  item: ClipItem;
  mode: PasteMode;
  template: Template;
  values: string[];
  start?: number;
  draft?: string;
}

type SelectionOutput = {
  layout?: TableLayout;
  includePaths?: boolean;
  fileName?: string;
  sort?: boolean;
};
export type SelectionRequest = {
  intent: 'start_paste_sequence' | 'paste_clips' | 'copy';
  mode: PasteMode;
  options?: SelectionOutput;
  missing?: number;
};

type TakeOptions = {
  start?: number;
  draft?: string;
  plain?: boolean;
  action?: CopyAction;
  literal?: boolean;
  copyOnly?: boolean;
};

class ClipActions {
  isUsing = $state(false);
  dragging = $state(false);
  useNotice = $state('');
  feedback = $state('');
  useCount = $state(0);
  private noticeTimer: ReturnType<typeof setTimeout> | undefined;

  mode(opposite = false): PasteMode {
    return clipboardStore.autoPaste !== opposite ? 'paste' : 'copy';
  }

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

  async useClip(item: ClipItem, mode: PasteMode = this.mode(), options: TakeOptions = {}) {
    return this.takeSingle(item, mode, options);
  }

  private async takeSingle(item: ClipItem, mode: PasteMode, options: TakeOptions) {
    if (this.isUsing || clipboardStore.interactionPending) return false;
    const { action } = options;
    if ((!action || action === 'copy') && canBeTemplate(item)) {
      const revision = selectionStore.beginUse();
      const current = () =>
        selectionStore.isCurrentUse(revision) && !clipboardStore.interactionPending;
      const { draft, start } = options;
      const detail = draft === undefined ? await clipDetails.fetchFullClip(item.id) : null;
      if ((!detail && draft === undefined) || !current()) return false;
      const template = draft !== undefined ? parseTemplate(draft) : favoriteTemplate(item, detail);
      if (template) {
        if (options.literal) return this.useTemplate(item, mode);
        let clipboard = '';
        if (template.fields.some((field) => field.automatic === 'clipboard')) {
          try {
            clipboard = await invoke<string>('read_clipboard_text');
          } catch (error) {
            if (current()) toastStore.add(userError(error, 'clipboardUnavailable'), 'error');
            return false;
          }
          if (!current()) return false;
        }
        const values = templateValues(template, clipboard, new Date());
        if (!templateFits(template, values)) {
          toastStore.add(i18n.t.mergeTooLarge, 'error');
          return false;
        }
        if (values.every(Boolean)) {
          const text = fillTemplate(template, values);
          return draft === undefined
            ? this.useTemplate(item, mode, text)
            : this.useDraft(text, mode);
        }
        selectionStore.pendingTake = { item, template, mode, values, start, draft };
        return false;
      }
    }
    if (options.draft !== undefined) return this.useDraft(options.draft, mode);
    if (options.copyOnly)
      return this.performUse(
        'copy_to_system_clipboard',
        { clipId: item.id, action: action ?? 'copy' },
        mode,
        [item]
      );
    const used = await this.performUse(
      'paste_clip',
      { id: item.id, mode, action, plain: options.plain ?? this.takesPlainText },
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
      mode,
      [item]
    );
    if (used) finishTip('favorite');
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
        const notice = clipDetails.remoteNotice(item.id);
        if (notice) toastStore.add(remoteMessage(notice, item.sourceDevice!), 'error');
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
    if (this.isUsing || clipboardStore.interactionPending || !clipboardStore.settingsLoaded)
      return false;
    const revision = selectionStore.beginUse();
    if (!clipboardStore.onboardingCompleted) {
      if (!practice.open) return false;
      if (typeof args.templateText === 'string') return practice.take(args.templateText);
      if (
        (command === 'use_draft' || command === 'copy_plain_text') &&
        typeof args.text === 'string'
      )
        return practice.take(args.text);
      if (
        (command === 'paste_clip' || command === 'copy_to_system_clipboard') &&
        (!args.action || args.action === 'copy')
      ) {
        const item = items[0];
        if (item.contentType !== 'text') return practice.take(item);
        try {
          const detail = await clipDetails.forActions(item.id);
          return !!detail && selectionStore.isCurrentUse(revision) && practice.take(detail.text);
        } catch (error) {
          if (selectionStore.isCurrentUse(revision)) toastStore.add(userError(error), 'error');
          return false;
        }
      }
      toastStore.add(settingsText[i18n.locale].chooseRecent, 'info');
      return false;
    }
    if (
      items.some(isRemoteFileClip) &&
      (!(await this.ensureRemoteFiles(items, revision)) || !selectionStore.isCurrentUse(revision))
    )
      return false;
    selectionStore.pendingTake = undefined;
    this.isUsing = true;
    this.useNotice = '';
    this.feedback = '';
    const sequence =
      command === 'start_paste_sequence' ||
      command === 'start_fragment_sequence' ||
      command === 'start_file_sequence';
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
      } else if (clipboardStore.keepOpen && (result === 'copied' || result === 'pasteRequested')) {
        this.feedback =
          result === 'copied' ? i18n.t.copied : i18n.locale === 'zh-CN' ? '已粘贴' : 'Pasted';
        this.noticeTimer = setTimeout(() => (this.feedback = ''), 900);
      }
      return true;
    } catch (error) {
      if (error === 'use_cancelled') return false;
      const isPaste = sequence || mode === 'paste';
      const failure = isPaste ? 'pasteFailed' : 'copyFailed';
      toastStore.add(userError(error, failure), 'error');
      return false;
    } finally {
      this.isUsing = false;
    }
  }

  useDraft(text: string, mode: PasteMode = this.mode()) {
    return this.performUse('use_draft', { text, mode }, mode);
  }

  useCells(cells: string[][], mode: PasteMode, plain: boolean, copyOnly: boolean) {
    return this.performUse(
      'use_draft',
      { cells, mode: copyOnly ? 'copyAndStay' : mode, plain },
      mode
    );
  }

  startFiles(item: ClipItem, indices: number[]) {
    return this.performUse('start_file_sequence', { id: item.id, indices }, 'paste', [item]);
  }

  useFiles(item: ClipItem, indices: number[], mode: PasteMode, copyOnly: boolean) {
    return this.performUse(
      'use_file_selection',
      {
        id: item.id,
        indices,
        mode: copyOnly ? 'copyAndStay' : mode,
      },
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
      await invoke('drag_clips', {
        sourceId: source.id,
        items,
      });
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

  private async beginImage(signal: AbortSignal, ids: string[]) {
    const token = await invoke<number>('begin_image', { ids });
    const release = () => {
      void invoke('discard_image', { token }).catch((error) =>
        toastStore.add(userError(error), 'error')
      );
    };
    if (signal.aborted) {
      release();
      return;
    }
    signal.addEventListener('abort', release, { once: true });
    return token;
  }

  async prepareImage(signal: AbortSignal, id: string) {
    const token = await this.beginImage(signal, [id]);
    if (token === undefined) return;
    const image = await invoke<ImagePreview | null>('prepare_image', { token });
    if (signal.aborted) return;
    return image ?? undefined;
  }

  async prepareStitch(signal: AbortSignal, ids: string[], horizontal: boolean, align: boolean) {
    const token = await this.beginImage(signal, ids);
    if (token === undefined) return;
    await invoke('prepare_stitch', { token, horizontal, align });
    if (!signal.aborted) return token;
  }

  finishCompression(token: number) {
    return invoke<ImagePreview[]>('finish_compression', { token });
  }

  async useImage(
    { token, tier }: Pick<ImagePreview, 'token' | 'tier'>,
    mode: PasteMode,
    name?: string
  ) {
    const clear = selectionStore.selectionCleanup();
    const used = await this.performUse('use_image_result', { token, tier, mode, name }, mode);
    if (used && !name && !clipboardStore.keepOpen) clear();
    return used;
  }

  selectionMode(opposite = false): PasteMode {
    const mode = selectionStore.pendingSelection?.mode ?? this.mode();
    return opposite ? (mode === 'paste' ? 'copy' : 'paste') : mode;
  }

  submitSelection(mode: PasteMode) {
    const pending = selectionStore.pendingSelection;
    return this.useSelection(pending?.intent ?? 'paste_clips', mode, pending?.options);
  }

  async startSequence() {
    if (selectionStore.selectedIds.size < 2) return;
    return this.useSelection('start_paste_sequence', 'paste');
  }

  startFragments(fragments: string[]) {
    return this.performUse('start_fragment_sequence', { fragments }, 'paste');
  }

  copySelectedClips() {
    return this.useSelection('copy', 'copy');
  }

  useSelectedClips(mode: PasteMode = this.mode(), output?: SelectionOutput) {
    return this.useSelection('paste_clips', mode, output);
  }

  private async useSelection(
    intent: SelectionRequest['intent'],
    mode: PasteMode,
    options?: SelectionOutput
  ) {
    if (!selectionStore.selectedIds.size || this.isUsing || clipboardStore.interactionPending)
      return false;
    const selected = selectionStore.selectedItems(clipboardStore.panelItems);
    if (selected.length !== selectionStore.selectedIds.size) {
      toastStore.add(i18n.t.operationFailed, 'error');
      return false;
    }
    const clear = selectionStore.selectionCleanup();
    const kind = selectionKind(selected);
    const sequence = intent === 'start_paste_sequence' || (kind === 'sequence' && !options);
    const command = sequence ? 'start_paste_sequence' : 'paste_clips';
    if (sequence && intent === 'copy') {
      toastStore.add(
        i18n.locale === 'zh-CN'
          ? '这些内容不能一起复制，可以逐条粘贴'
          : 'Paste these items in order instead of copying them together.'
      );
      return false;
    }
    const items =
      sequence || kind === 'bundle' || kind === 'stitch'
        ? selected
        : selected.filter(
            (item) =>
              item.contentType === 'text' || (options?.includePaths && item.contentType === 'files')
          );
    const ids = items.map((item) => item.id);
    const warned = selectionStore.pendingSelection?.missing;
    const revision = selectionStore.beginUse();
    if (!sequence && kind === 'stitch') {
      const controller = new AbortController();
      this.isUsing = true;
      let token;
      try {
        const { horizontal, align } = selectionOutput;
        token = await this.prepareStitch(controller.signal, ids, horizontal, align);
      } catch (error) {
        if (selectionStore.isCurrentUse(revision)) toastStore.add(userError(error), 'error');
        return false;
      } finally {
        this.isUsing = false;
      }
      if (
        token !== undefined &&
        selectionStore.isCurrentUse(revision) &&
        !clipboardStore.interactionPending &&
        (await this.useImage({ token, tier: null }, mode))
      )
        return true;
      controller.abort();
      return false;
    }
    const withTemplates = selected.some(canBeTemplate);
    if (
      selectionOutput.pending ||
      selectionOutput.error ||
      withTemplates ||
      options?.fileName ||
      options?.sort !== undefined
    ) {
      try {
        if (!(await selectionOutput.check(revision)) || !selectionStore.isCurrentUse(revision))
          return false;
      } catch (error) {
        if (selectionStore.isCurrentUse(revision)) toastStore.add(userError(error), 'error');
        return false;
      }
      const missing = emptyField(selectionOutput.values, warned);
      if (missing !== undefined) {
        selectionStore.pendingTake = {
          intent: sequence ? 'start_paste_sequence' : intent,
          mode: sequence ? 'paste' : mode,
          options,
          missing,
        };
        return false;
      }
    }
    const templates = withTemplates ? selectionOutput.replacements : undefined;
    if (kind === 'single') {
      const item = selected[0];
      const replacement = templates?.[item.id];
      return replacement !== undefined
        ? this.useTemplate(item, mode, replacement)
        : this.useClip(item, mode);
    }
    if (options?.fileName)
      return this.performUse(
        'use_clip_file',
        { id: ids[0], name: options.fileName, text: selectionOutput.text, mode },
        mode
      );
    if (options?.sort !== undefined)
      return this.useDraft(transformLines(selectionOutput.text, options.sort), mode);
    let used;
    if (sequence) {
      used = await this.performUse(
        command,
        {
          ids,
          ...(templates && { templates }),
        },
        mode,
        items
      );
      if (used) finishTip('sequence');
    } else if (kind === 'bundle' && !options) {
      used = await this.performUse(command, { ids, mode, bundleFiles: true }, mode, items);
    } else if (templates) {
      let lines = selectionOutput.lines;
      if (options?.includePaths) {
        if (!(await this.ensureRemoteFiles(items, revision))) return false;
        try {
          const values = await invoke<string[]>('preview_table_cells', { ids });
          if (!selectionStore.isCurrentUse(revision)) return false;
          lines = values.map((value, index) => templates[ids[index]] ?? value);
        } catch (error) {
          if (selectionStore.isCurrentUse(revision)) toastStore.add(userError(error), 'error');
          return false;
        }
      }
      used = options?.layout
        ? await this.useCells(
            options.layout === 'row' ? [lines] : lines.map((value) => [value]),
            mode,
            false,
            false
          )
        : await this.useDraft(lines.join(selectionOutput.separator), mode);
    } else {
      const args: Record<string, unknown> = { ids, mode };
      if (options?.layout) args.layout = options.layout;
      else if (selectionOutput.option) args.separator = selectionOutput.separator;
      used = await this.performUse(command, args, mode, items);
    }
    if (used && (sequence || !clipboardStore.keepOpen)) clear();
    return used;
  }

  async copyToClipboard(item: ClipItem, action: CopyAction = 'copy'): Promise<boolean> {
    const succeeded = await this.takeSingle(item, 'copy', { action, copyOnly: true });
    if (succeeded && action !== 'copy') {
      toastStore.add(i18n.t.copied, 'success');
    }
    return succeeded;
  }

  copyPlainText(text: string) {
    return this.performUse('copy_plain_text', { text }, 'copy');
  }
}

export const clipActions = new ClipActions();
