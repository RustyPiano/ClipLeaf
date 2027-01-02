<script lang="ts">
  import SwapLabel from '$lib/components/ui/SwapLabel.svelte';
  import {
    featuredActions,
    featuredLabel,
    contentActions,
    runQuickAction,
    editAction,
    type ActionHost,
    type Action,
  } from '$lib/actions';
  import { actionIcons } from './quickbar/action-icons';
  import { growButton } from './quickbar/grow-button';
  import { canBeTemplate, parseTemplate, MAX_TEXT_DETAIL_BYTES } from '$lib/utils/template';
  import { SEARCH_INPUT_ID } from '$lib/constants';
  import CellGrid from '$lib/split/CellGrid.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import TextPreview from './preview/TextPreview.svelte';
  import {
    colorInk,
    selectedRows,
    selectionLabel,
    selectionRange,
    textParts,
    type Unit,
  } from './preview/parts';
  import { onDestroy, untrack, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { ClipItem, PasteMode, PreviewHighlights, RemoteFilesProgress } from '$lib/types';
  import { RequestSequencer } from '$lib/utils/request-sequencer';
  import { userError } from '$lib/utils/user-error';
  import type { PreviewTip } from '$lib/utils/quickbar-tips.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import {
    AUTO_LOAD_IMAGE_BYTES,
    clipDetails,
    isRemoteFileClip,
    trackSplitContent,
    trackTransfer,
  } from '$lib/stores/clip-details.svelte';
  import TransferProgress from './TransferProgress.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { previewLabels, remoteMessage } from '$lib/i18n/preview';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import {
    clipText,
    decodeFilePaths,
    highlightSegments,
    isSingleUrl,
    looksLikeCode,
    parseColorValue,
  } from '$lib/utils/clip-items';
  import Button from './ui/Button.svelte';
  import ColorPreview from './preview/ColorPreview.svelte';
  import FilePreview from './preview/FilePreview.svelte';
  import ImagePreview from './preview/ImagePreview.svelte';
  import { HeldView } from './preview/hold-view';
  import ClipMetadata from './preview/ClipMetadata.svelte';
  import ClipEditor from './preview/ClipEditor.svelte';
  import {
    ArrowLeft,
    Check,
    CircleAlert,
    FilePenLine,
    FileX2,
    HardDrive,
    Loader2,
    MoreHorizontal,
    X,
    ListOrdered,
    Star,
    Trash2,
    WifiOff,
  } from 'lucide-svelte';

  let {
    item,
    host,
    menuOpen,
    onMenu,
    pasteTarget,
    cyclingLabel,
    onOpenImage,
    previewTransfer,
    narrow,
    onBack,
    activeTip,
    onTip,
    onLearn,
  }: {
    item: ClipItem | undefined;
    host: ActionHost;
    menuOpen: boolean;
    onMenu: () => void;
    pasteTarget?: string | null;
    cyclingLabel?: string | null;
    onOpenImage: () => void;
    previewTransfer?: RemoteFilesProgress;
    narrow: boolean;
    onBack: () => void;
    activeTip: string | null;
    onTip: (key: PreviewTip | null) => void;
    onLearn: (key: PreviewTip) => void;
  } = $props();
  const t = $derived(i18n.t);
  const labels = $derived(previewLabels[i18n.locale]);
  const detail = $derived(clipDetails.current ?? clipDetails.stale);
  const refreshing = $derived(clipDetails.stale?.id === item?.id && !!clipDetails.stale);
  const full = $derived(detail && detail.id === item?.id && 'text' in detail ? detail : null);
  let flipFormat = $state(false);
  const withoutLocation = $derived(!!item && clipDetails.withoutLocation.has(item.id));
  const loading = $derived(clipDetails.loading);
  let slowLoad = $state(false);
  let body: HTMLDivElement | undefined = $state();
  let actionWidth = $state(0);
  let imagePreview = $state<ImagePreview>();
  let copied = $state<string | number | null>(null);
  let copyTimer: ReturnType<typeof setTimeout>;

  onDestroy(() => {
    clearTimeout(copyTimer);
    onTip(null);
  });

  const itemId = $derived(item?.id ?? null);
  const itemType = $derived(item?.contentType ?? null);
  const itemBytes = $derived(item?.contentBytes ?? 0);
  const imageVersion = $derived(item?.imageVersion);
  const source = $derived(
    itemType === 'files'
      ? JSON.stringify(full?.filePaths)
      : itemType === 'text'
        ? (full?.text ?? item?.content)
        : imageVersion
  );
  const remote = $derived(item && isRemoteFileClip(item));
  const ready = $derived(item && !clipDetails.needsDownload(item));
  const remoteStatus = $derived(remote && item ? clipDetails.remote.get(item.id) : undefined);
  const remoteChanged = $derived(!!remoteStatus?.changed);
  const remoteResumable = $derived(!!remote && !!item && clipDetails.resumable(item.id));
  const remoteNotice = $derived(
    remote && item && !previewTransfer ? clipDetails.remoteNotice(item.id) : undefined
  );
  const interrupted = $derived(
    remoteNotice?.kind === 'interrupted' || remoteNotice?.kind === 'paused'
  );
  const partialPercent = $derived.by(() => {
    if (!interrupted) return null;
    if (!remoteStatus || !remoteStatus.total || !remoteStatus.received) return null;
    return Math.min(
      99,
      Math.max(1, Math.round((remoteStatus.received / remoteStatus.total) * 100))
    );
  });
  const showRemoteChanged = $derived(remoteChanged && remoteNotice?.kind !== 'deleted');
  const statusKey = $derived(`${remoteNotice?.kind ?? ''}:${showRemoteChanged ? 1 : 0}`);
  const editingContent = $derived(!!itemId && itemId === clipboardStore.editingClipId);
  const fileMissing = $derived(itemId !== null && clipDetails.fileMissing(itemId));

  const transferCompleted = trackTransfer(() => itemId);
  const held = new HeldView();
  let holding = $state(false);
  let viewport: HTMLDivElement | undefined = $state();
  let placeHeld: ((parent: HTMLElement) => void) | undefined;
  let heldId: string | null = null;
  function showNew() {
    held.release();
    holding = false;
  }
  $effect.pre(() => {
    const previous = heldId;
    heldId = itemId;
    untrack(() => {
      if (previous === itemId) return;
      placeHeld = undefined;
      holding = !!body && itemType === 'image' && !!imageVersion;
      if (holding) placeHeld = held.keep(body!);
      else held.release();
    });
  });
  $effect(() => {
    void itemId;
    if (viewport) placeHeld?.(viewport);
    placeHeld = undefined;
  });

  $effect.pre(() => {
    void itemId;
    void source;
    copied = null;
    if (body) body.scrollTop = 0;
  });

  $effect(() => {
    void itemId;
    if (!actionsPending) return;
    const timer = setTimeout(() => (slowLoad = true), 150);
    return () => {
      clearTimeout(timer);
      slowLoad = false;
    };
  });

  const actionDetail = $derived(
    itemType === 'image' ? (imagePreview?.actionDetail() ?? full) : full
  );
  const highlightRequests = new RequestSequencer();
  const highlightQuery = $derived(
    clipboardStore.quickbarOpen && !editingContent && item?.highlights?.title.length
      ? clipboardStore.displayQuery
      : ''
  );
  const highlightContent = $derived(
    itemType === 'image' && actionDetail?.id === itemId ? actionDetail.imageText : full?.text
  );
  const highlightMetadata = $derived(
    highlightQuery && item
      ? JSON.stringify([
          item.label,
          item.sourceApp,
          item.sourceDevice,
          item.sourceUrl,
          item.copiedAt ?? item.timestamp,
        ])
      : null
  );
  const highlightTarget = $derived.by(() => {
    const id = itemId;
    const query = highlightQuery;
    if (!id || !query || !highlightContent?.length) return null;
    return { id, query };
  });
  let resolved = $state.raw<{
    target: typeof highlightTarget;
    metadata: string | null;
    ranges: PreviewHighlights;
  }>();
  const highlights = $derived(resolved?.target === highlightTarget ? resolved.ranges : undefined);
  $effect(() => {
    const target = highlightTarget;
    if (!target) {
      resolved = undefined;
      return;
    }
    const metadata = highlightMetadata;
    if (
      clipboardStore.interactionPending ||
      (resolved?.target === target && resolved.metadata === metadata)
    )
      return;
    const request = highlightRequests.next();
    void invoke<PreviewHighlights>('get_preview_highlights', target)
      .then((ranges) => {
        if (highlightRequests.isCurrent(request)) resolved = { target, metadata, ranges };
      })
      .catch((error) => {
        if (!highlightRequests.isCurrent(request)) return;
        resolved = { target, metadata, ranges: { textRanges: [], imageRanges: [] } };
        toastStore.add(userError(error, 'searchFailed'), 'error');
      });
    return () => {
      highlightRequests.next();
    };
  });

  const showExcerpt = $derived(
    itemType === 'text' && (!full || (!!highlightTarget && !highlights))
  );
  const text = $derived(
    showExcerpt && item
      ? clipText(item, t.emptyContent)
      : (full?.text ?? (item ? decodeFilePaths(item).join('\n') : ''))
  );
  const matches = $derived(
    clipboardStore.displayQuery && itemType === 'text'
      ? ((showExcerpt ? item?.highlights?.title : highlights?.textRanges) ?? [])
      : []
  );

  let centered: typeof highlightTarget;
  $effect(() => {
    if (!body || !text || !matches.length || editingContent || layoutPending) return;
    const first = body.querySelector('pre mark');
    if (!first || (centered && centered === highlightTarget)) return;
    centered = highlights ? highlightTarget : null;
    body.scrollTop +=
      first.getBoundingClientRect().top - body.getBoundingClientRect().top - body.clientHeight / 2;
  });

  const textIsPartial = $derived(
    full && !showExcerpt ? !!full.truncated : new TextEncoder().encode(text).length !== itemBytes
  );
  const template = $derived(
    item && canBeTemplate(item) && !textIsPartial ? parseTemplate(text) : null
  );
  const splitTable = trackSplitContent(
    () => (template ? null : full),
    () => !!item?.hasHtml
  );
  const split = $derived(splitTable());
  const layoutPending = $derived.by(() => {
    if (item?.contentType !== 'text' || template) return false;
    if (split === undefined) return true;
    if (!showExcerpt || (!loading && !full)) return false;
    return item.hasHtml || text.includes('\t') || (canBeTemplate(item) && textIsPartial);
  });
  const actionsPending = $derived(loading || layoutPending);
  const sourceTable = $derived(split && split.columns && !showExcerpt ? split : null);
  const plain = $derived(flipFormat !== clipActions.takesPlainText);
  const table = $derived(
    plain && (flipFormat || (item?.hasHtml && sourceTable?.text.trim() !== text.trim()))
      ? null
      : sourceTable
  );
  const content = $derived(
    item && ready && !editingContent && split != null
      ? contentActions(item, actionDetail, host, { table: !!sourceTable })
      : []
  );
  export function hasContent() {
    return content.length > 0;
  }
  const restore = $derived(
    content.find((action): action is Action => action.id === 'restoreImage' && 'run' in action)
  );
  const featured = $derived.by(() => {
    if (!item) return [];
    const actions = featuredActions(item, actionDetail, host, content, !!sourceTable);
    if (itemType !== 'text' || isUrl || sourceTable) return actions;
    const edit = { ...editAction(item, host.detail), disabled: !canEdit };
    const second =
      actions.find((action) => action.id === 'sendToPhone') ??
      actions.find((action) => action.id === 'format') ??
      actions[0];
    return second ? [edit, second] : [edit];
  });
  const actionGroup = $derived(item?.isLink ? 'link' : itemType);
  let settled:
    | {
        group: typeof actionGroup;
        buttons: Pick<Action, 'id' | 'label' | 'disabled'>[];
      }
    | undefined;
  $effect(() => {
    if (actionsPending) return;
    settled = {
      group: actionGroup,
      buttons: featured.map(({ id, label, disabled }) => ({ id, label, disabled })),
    };
  });
  const buttons = $derived(
    actionsPending && !slowLoad && settled?.group === actionGroup ? settled.buttons : featured
  );

  function fitActionLabels(group: HTMLElement) {
    void buttons;
    const labels = [...group.querySelectorAll('span')].reverse();
    const observer = new ResizeObserver(() => {
      for (const label of labels) label.classList.remove('invisible');
      for (const label of labels) {
        if (group.scrollWidth <= group.clientWidth) break;
        label.classList.add('invisible');
      }
    });
    observer.observe(group);
    for (const label of labels) observer.observe(label);
    return () => observer.disconnect();
  }

  const color = $derived(
    itemType === 'text' && !textIsPartial && !layoutPending ? parseColorValue(text) : null
  );
  const isUrl = $derived(item?.contentType === 'text' && isSingleUrl(text));
  const isCode = $derived(
    item?.contentType === 'text' && !color && !template && looksLikeCode(text)
  );
  const tint = $derived(!editingContent && color?.hex.length === 7 ? color.hex : undefined);
  const targetIcon = $derived(
    clipboardStore.autoPaste && pasteTarget && appIconStore.get(pasteTarget)
  );
  const primary = $derived.by(() => {
    if (cyclingLabel) return cyclingLabel;
    if (remote && remoteResumable) return labels.resume;
    if (remote && !ready)
      return clipboardStore.autoPaste
        ? chinese
          ? '接收并粘贴'
          : 'Receive and paste'
        : chinese
          ? '接收并复制'
          : 'Receive and copy';
    if (!clipboardStore.autoPaste) return copied === 'item' ? t.copied : t.copy;
    if (pasteTarget) return i18n.format(quickbarLabels[i18n.locale].pasteTo, { app: pasteTarget });
    return t.paste;
  });
  const tip = $derived.by((): PreviewTip | null => {
    if (clipboardStore.interactionPending) return null;
    if (editingContent) return 'edit';
    if (full?.cleanedText && !full.originalText) return 'clean';
    if (featured.some((action) => action.id === 'joinLines')) return 'join';
    return null;
  });
  $effect(() => {
    const key = tip;
    untrack(() => onTip(key));
  });

  $effect(() => {
    if (full?.qrUnreadable) untrack(() => toastStore.add(i18n.t.qrUnreadable, 'error'));
  });

  const singleFolder = $derived(
    item?.contentType === 'files' &&
      item.fileCount === 1 &&
      !!(full?.remoteFiles?.[0]?.directory ?? clipDetails.fileInfo(item.id)?.[0]?.directory)
  );
  const typeTitle = $derived.by(() => {
    if (item?.contentType === 'image') return t.image;
    if (item?.contentType === 'files') {
      if (item.fileCount !== 1) return t.files;
      return singleFolder && i18n.locale === 'en' ? labels.folder : labels.file;
    }
    if (color) return t.colorPreview;
    return isUrl ? labels.link : t.text;
  });

  const canEdit = $derived(
    item?.contentType === 'text' && !full?.truncated && item.contentBytes <= MAX_TEXT_DETAIL_BYTES
  );

  async function expand(): Promise<void> {
    if (item && !full) await clipDetails.load(item.id);
  }

  export async function startEditContent() {
    if (!item || item.contentType !== 'text' || clipboardStore.interactionPending) return;
    if (item.contentBytes > MAX_TEXT_DETAIL_BYTES || full?.truncated) {
      toastStore.add(t.cannotEditTruncated, 'error');
      return;
    }
    const targetId = item.id;
    const loaded = await clipDetails.ready(targetId);
    if (!item || item.id !== targetId || clipboardStore.interactionPending) return;
    if (!loaded) {
      toastStore.add(t.loadContentFailed, 'error');
      return;
    }
    if (loaded.truncated) {
      toastStore.add(t.cannotEditTruncated, 'error');
      return;
    }
    selectionStore.selectedId = targetId;
    clipboardStore.setContentDraft(
      targetId,
      clipboardStore.contentDrafts[targetId]?.text ?? loaded.text
    );
    clipboardStore.editingClipId = targetId;
  }

  function markCopied(id: string, key: string | number) {
    if (id !== itemId) return;
    copied = key;
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => (copied = null), 1500);
  }

  async function handleCopy() {
    if (!item) return;
    const id = item.id;
    if (await clipActions.copyToClipboard(item)) markCopied(id, 'item');
  }

  const chinese = $derived(i18n.locale === 'zh-CN');
  const unit = $derived.by((): Unit => {
    if (table) return 'cell';
    if (itemType === 'image') return 'area';
    if (itemType === 'files') return 'file';
    if (color) return 'format';
    if (isCode) return 'line';
    if (item?.hasHtml) return 'paragraph';
    return /[\n\r\u2028\u2029]/.test(text) ? 'line' : 'sentence';
  });
  const parts = $derived(
    itemType === 'text' &&
      !isUrl &&
      !template &&
      !color &&
      !table &&
      !layoutPending &&
      (!showExcerpt || (item?.content && !clipboardStore.displayQuery)) &&
      !textIsPartial &&
      split != null
      ? textParts(text, unit === 'sentence')
      : []
  );
  const lines = $derived(imagePreview?.actionDetail()?.imageText ?? []);
  const count = $derived.by(() => {
    if (table) return table.cells.length;
    if (color) return 3;
    if (itemType === 'files') return ready ? (full?.filePaths.length ?? 0) : 0;
    if (itemType === 'image') return lines.length;
    return parts.length;
  });
  let grid = $state<CellGrid>();
  let selected = $state.raw(new Set<number>());
  let cursor = -1;
  let anchor = -1;
  let native = $state('');
  const exact = $derived(native || imagePreview?.range()?.text || '');
  const ordered = $derived([...selected].sort((a, b) => a - b));
  const fragments = $derived.by(() => {
    if (exact) return [exact];
    if (ordered.some((index) => index >= count)) return [];
    return ordered.map((index) => {
      if (table) {
        const cell = table.cells[index];
        return table.text.slice(cell.start, cell.end);
      }
      if (color) return [color.hex, color.rgb, color.hsl][index];
      if (itemType === 'image') return lines[index].text;
      if (itemType === 'files') return full!.filePaths[index];
      const span = parts[index];
      return text.slice(span.start, span.end).replace(/[\r\n\u2028\u2029]+$/u, '');
    });
  });
  const active = $derived(!!exact || !!selected.size);
  const selectedLabel = $derived(
    exact
      ? selectionLabel('character', [...exact].length, chinese)
      : selectionLabel(unit, selected.size, chinese)
  );
  const blocked = $derived(
    active
      ? !fragments.length ||
          (itemType === 'files' && itemId
            ? ordered.some((index) => clipDetails.fileInfo(itemId)?.[index]?.missing)
            : fragments.length === 1 && !fragments[0].trim())
      : !!fileMissing
  );

  export function hasSelection() {
    return active || flipFormat;
  }

  export function imageSelection() {
    if (itemType === 'image') return { rows: ordered, range: imagePreview?.range() ?? null };
  }

  export function clearSelection() {
    const had = active;
    const image = imagePreview?.clearSelection();
    if (native) window.getSelection()?.removeAllRanges();
    native = '';
    anchor = cursor = -1;
    selected = new Set();
    return had || image;
  }

  export function escapeSelection() {
    if (clearSelection()) return true;
    if (!flipFormat) return false;
    flipFormat = false;
    return true;
  }

  const cellText = $derived(sourceTable?.text);
  const columns = $derived(sourceTable?.columns);
  $effect.pre(() => {
    void itemId;
    void source;
    void cellText;
    void columns;
    void clipboardStore.quickbarOpen;
    void editingContent;
    untrack(() => {
      clearSelection();
      flipFormat = false;
    });
  });

  $effect.pre(() => {
    if (hasSelection() && itemId && !selectionStore.selectedId) selectionStore.selectedId = itemId;
  });

  function readSelection() {
    const range = window.getSelection();
    const pre = body?.querySelector('[data-select-text]');
    native =
      pre &&
      range &&
      !range.isCollapsed &&
      pre.contains(range.anchorNode) &&
      pre.contains(range.focusNode)
        ? range.toString()
        : '';
    if (native && selected.size) selected = new Set();
  }

  function togglePart(index: number | null) {
    if (index === null) {
      selected = new Set();
      return;
    }
    const next = new Set(color ? [] : selected);
    if (selected.has(index)) next.delete(index);
    else next.add(index);
    selected = next;
    cursor = anchor = index;
  }

  function hitPart(event: MouseEvent) {
    if (clipboardStore.interactionPending || !body?.contains(event.target as Node)) return;
    const target = (event.target as Element).closest<HTMLElement>('[data-part]');
    if (target && !target.matches(':disabled')) return Number(target.dataset.part);
  }

  function clickPart(event: MouseEvent) {
    const index = hitPart(event);
    if (index === undefined || table) return;
    readSelection();
    if (!native) togglePart(index);
  }

  let dragging: number | undefined;
  function startCell(event: PointerEvent) {
    if (!table || event.button !== 0) return;
    const index = hitPart(event);
    if (index === undefined) return;
    event.preventDefault();
    dragging = event.pointerId;
    togglePart(index);
  }

  function dragCell(event: PointerEvent) {
    if (!table || event.pointerId !== dragging) return;
    const index = hitPart(event);
    if (index === undefined || index === cursor) return;
    cursor = index;
    selected = selectionRange(anchor, cursor, table.columns);
  }

  async function movePart(key: string, extend: boolean) {
    const columns = table?.columns ?? 1;
    let next = cursor;
    if (!selected.size) next = 0;
    else if (key === 'ArrowLeft') {
      if (cursor % columns === 0) return clearSelection();
      next--;
    } else if (key === 'ArrowRight') {
      if ((cursor + 1) % columns === 0) return;
      next++;
    } else next += key === 'ArrowDown' ? columns : -columns;
    if (next < 0 || next >= count) return;
    if (!selected.size || !extend || color) anchor = next;
    cursor = next;
    selected = selectionRange(anchor, cursor, columns);
    grid?.reveal(cursor);
    await tick();
    if (itemType === 'image') return imagePreview?.revealLine(cursor);
    body
      ?.querySelector(`[data-part="${cursor}"]`)
      ?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }

  const localSelection = $derived({ itemId, selected, exact, flipFormat });

  export async function take(
    mode: PasteMode = clipActions.mode(),
    alternate = false,
    copyOnly = false
  ) {
    if (!item || blocked || clipboardStore.interactionPending || clipActions.isUsing) return;
    const plainCopy = !active && flipFormat && !alternate && copyOnly && plain;
    if (refreshing || (active && (loading || split)) || plainCopy) {
      const revision = selectionStore.beginUse();
      const selection = localSelection;
      try {
        const loaded = await clipDetails.ready(item.id);
        if (!loaded || loaded.id !== selection.itemId) return;
        if (active && split) await clipDetails.forSplit(loaded, item.hasHtml);
        const complete =
          plainCopy && loaded.truncated ? await clipDetails.forActions(loaded.id) : loaded;
        await tick();
        if (
          !complete ||
          !selectionStore.isCurrentUse(revision) ||
          localSelection !== selection ||
          refreshing ||
          blocked ||
          clipboardStore.interactionPending
        )
          return;
        if (plainCopy) return copyText(complete.text, 'item');
      } catch (error) {
        if (selectionStore.isCurrentUse(revision))
          toastStore.add(userError(error, 'loadContentFailed'), 'error');
        return;
      }
    }
    if (!active) {
      if (flipFormat && !alternate) {
        await clipActions.useClip(item, mode, { plain });
      } else if (copyOnly) await handleCopy();
      else await clipActions.useClip(item, mode);
      return;
    }
    const id = item.id;
    let used: boolean;
    if (itemType === 'files') {
      used = await clipActions.useFiles(item, ordered, mode, copyOnly);
    } else if (table && selected.size > 1) {
      const rows = selectedRows(table, ordered);
      used = await clipActions.useCells(rows, mode, alternate !== plain, copyOnly);
    } else {
      const value = fragments.join(unit === 'sentence' ? '' : '\n');
      if (copyOnly) return copyText(value, 'item');
      return clipActions.useDraft(value, mode);
    }
    if (copyOnly && used) markCopied(id, 'item');
  }

  export function handleKey(event: KeyboardEvent) {
    if (!item || editingContent || clipboardStore.interactionPending || event.defaultPrevented)
      return false;
    const target = event.target as HTMLElement;
    const search = target.id === SEARCH_INPUT_ID ? (target as HTMLInputElement) : null;
    if (imagePreview?.zoomKey(event)) return true;
    if (!search && target.closest('button,a,input,textarea,select,[contenteditable]')) return false;
    const action = quickbarAction(event);
    const plainKey = !event.ctrlKey && !event.metaKey && !event.altKey;
    if (action === 'copy') {
      if (search && search.selectionStart !== search.selectionEnd) return false;
      if (!active && !window.getSelection()?.isCollapsed) return false;
      if (!event.repeat) void take('copy', false, true);
    } else if ((hasSelection() || refreshing) && event.key === 'Enter') {
      if (!event.repeat) void take(clipActions.mode(action === 'oppositeAction'), event.altKey);
    } else if (
      plainKey &&
      event.key.startsWith('Arrow') &&
      count &&
      !exact &&
      (selected.size ||
        (event.key === 'ArrowRight' &&
          !event.shiftKey &&
          (!search || search.selectionStart === search.value.length)))
    ) {
      void movePart(event.key, event.shiftKey);
    } else if (
      plainKey &&
      event.key === ' ' &&
      !clipboardStore.searchQuery &&
      itemType === 'image'
    ) {
      if (!event.repeat) onOpenImage();
    } else return false;
    event.preventDefault();
    return true;
  }

  async function copyFilePath(index: number, path: string) {
    if (!item || clipboardStore.interactionPending) return;
    const id = item.id;
    const revision = selectionStore.beginUse();
    const loaded = await clipDetails.ready(id);
    if (
      !selectionStore.isCurrentUse(revision) ||
      item?.id !== id ||
      clipboardStore.interactionPending
    )
      return;
    if (loaded?.filePaths[index] === path) await copyText(path, index);
  }

  async function copyText(value: string, key: string | number) {
    const id = itemId;
    if (id && (await clipActions.copyPlainText(value))) markCopied(id, key);
  }
</script>

<svelte:window
  onclick={clickPart}
  onpointerdown={startCell}
  onpointermove={dragCell}
  onpointerup={() => (dragging = undefined)}
  onpointercancel={() => (dragging = undefined)}
/>
<svelte:document onselectionchange={readSelection} />

{#if item}
  <fieldset
    class="flex h-full min-w-0 flex-col text-foreground [container-type:inline-size]"
    class:tinted={!!tint}
    style:--tint={tint}
    style:--ink={tint ? colorInk(tint) : undefined}
    disabled={clipboardStore.interactionPending}
    aria-label={typeTitle}
  >
    <span class="sr-only" aria-live="polite">{copied !== null ? t.copied : ''}</span>
    <header
      class="flex h-[46px] flex-none items-center gap-2 pr-2 pl-[22px] text-[12.5px] text-muted-foreground"
    >
      {#if narrow}
        <button
          type="button"
          class="preview-icon-btn"
          data-tip={labels.back}
          aria-label={labels.back}
          onmousedown={(event) => event.preventDefault()}
          onclick={onBack}
        >
          <ArrowLeft size={16} />
        </button>
      {/if}
      <ClipMetadata
        {item}
        {full}
        {text}
        {textIsPartial}
        {singleFolder}
        {table}
        imageDimensions={imagePreview?.size() ?? null}
        {host}
      />
      {#if transferCompleted()}
        <Check class="qb-success-text qb-fade-enter h-3.5 w-3.5 flex-none" aria-hidden="true" />
      {:else if slowLoad}
        <Loader2 class="h-3.5 w-3.5 flex-none animate-spin" aria-label={t.loading} />
      {/if}
      {#if !editingContent}
        {#if restore}
          <button
            class="qb-action"
            type="button"
            disabled={clipActions.isUsing}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => restore && runQuickAction(restore, host)}
          >
            {restore.label}
          </button>
        {/if}
        <div class="flex flex-none gap-0.5">
          <button
            type="button"
            class="preview-icon-btn"
            class:pinned={item.isPinned}
            data-tip={item.isPinned ? t.unpin : t.pin}
            data-tip-keys={quickbarLabel('pin')}
            aria-label={item.isPinned ? t.unpin : t.pin}
            aria-pressed={item.isPinned}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => void clipboardStore.togglePin(item.id)}
          >
            <Star class="h-4 w-4 {item.isPinned ? 'fill-current' : ''}" />
          </button>
          <button
            type="button"
            class="preview-icon-btn is-danger"
            data-tip={t.delete}
            data-tip-keys={quickbarLabel('delete')}
            aria-label={t.delete}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => void clipboardStore.deleteItem(item.id)}
          >
            <Trash2 class="h-4 w-4" />
          </button>
        </div>
      {/if}
    </header>

    {#if editingContent}
      <ClipEditor {item} original={full?.text} {onLearn} />
    {:else}
      <div bind:this={viewport} class="relative min-h-0 flex-1">
        {#key item.id}
          <div
            bind:this={body}
            class="preview-body h-full overflow-auto overscroll-contain pl-[22px] pt-1 pb-5"
            class:invisible={holding}
            aria-busy={actionsPending}
          >
            {#if item.contentType === 'image'}
              <ImagePreview
                bind:this={imagePreview}
                loadTextOnly={itemBytes > AUTO_LOAD_IMAGE_BYTES}
                imageRanges={highlights?.imageRanges}
                {item}
                {full}
                {loading}
                {selected}
                onSelect={togglePart}
                onReady={showNew}
                onOpen={onOpenImage}
                copied={copied === 'qr'}
                onCopy={(value) => void copyText(value, 'qr')}
              />
            {:else if color}
              <ColorPreview {color} {selected} {copied} onCopy={copyText} />
            {:else if item.contentType === 'files'}
              <FilePreview
                {item}
                {full}
                {selected}
                {copied}
                {withoutLocation}
                onCopy={copyFilePath}
              />
            {:else if table}
              {@const data = table}
              <CellGrid bind:this={grid} content={table} scroller={body}>
                {#snippet render(index: number)}
                  {@const cell = data.cells[index]}
                  <button
                    type="button"
                    data-part={index}
                    class="cell-value"
                    class:first={index % data.columns === 0}
                    class:heading={index < data.columns}
                    aria-pressed={selected.has(index)}
                    data-tip={data.text.slice(cell.start, cell.end)}
                    data-tip-clipped
                    onmousedown={(event) => event.preventDefault()}
                    onclick={(event) => {
                      if (event.detail === 0) togglePart(index);
                    }}
                  >
                    {#each highlightSegments( data.text.slice(cell.start, cell.end), matches, { offset: cell.start } ) as segment (segment)}{#if segment.match}<mark
                          class="qb-mark"
                        >
                          {segment.text}
                        </mark>{:else}{segment.text}{/if}{/each}
                  </button>
                {/snippet}
              </CellGrid>
            {:else if !layoutPending}
              <TextPreview
                {text}
                {parts}
                {selected}
                {matches}
                {template}
                code={isCode}
                blocks={split ? split.blocks : undefined}
                rich={!!item.hasHtml && !plain && !isCode && !isUrl && !template}
                link={isUrl}
                onFill={(start) => void clipActions.useClip(item, clipActions.mode(), { start })}
              />
            {/if}

            {#if !loading && (!full || full.truncated)}
              <div class="mt-3 flex flex-col gap-2 text-[11px] text-muted-foreground">
                {#if !full}
                  <Button variant="outline" size="sm" class="preview-expand" onclick={expand}>
                    {t.fullPreview}
                  </Button>
                  <span>{t.previewTruncated}</span>
                {:else}
                  <span>{t.previewLimited}</span>
                {/if}
              </div>
            {/if}
          </div>
        {/key}
      </div>
      {#if remoteNotice || showRemoteChanged}
        {@const stripTone =
          !remoteNotice || interrupted
            ? 'warn'
            : remoteNotice.kind === 'offline'
              ? 'neutral'
              : 'danger'}
        {#key statusKey}
          <div
            class="qb-fade-enter flex-none border-t border-border px-4 py-2 text-xs {stripTone ===
            'danger'
              ? 'qb-status-danger'
              : stripTone === 'warn'
                ? 'qb-status-warn'
                : 'qb-status-neutral'}"
          >
            {#if remoteNotice}
              <div class="flex items-start gap-2" role="status">
                {#if remoteNotice.kind === 'offline'}
                  <WifiOff
                    class="mt-0.5 h-3.5 w-3.5 flex-none text-muted-foreground"
                    aria-hidden="true"
                  />
                {:else if remoteNotice.kind === 'deleted'}
                  <FileX2
                    class="mt-0.5 h-3.5 w-3.5 flex-none text-destructive"
                    aria-hidden="true"
                  />
                {:else if remoteNotice.kind === 'noSpace'}
                  <HardDrive
                    class="mt-0.5 h-3.5 w-3.5 flex-none text-destructive"
                    aria-hidden="true"
                  />
                {:else if interrupted}
                  <CircleAlert
                    class="qb-pin-text mt-0.5 h-3.5 w-3.5 flex-none"
                    aria-hidden="true"
                  />
                {:else}
                  <CircleAlert
                    class="mt-0.5 h-3.5 w-3.5 flex-none text-destructive"
                    aria-hidden="true"
                  />
                {/if}
                <span
                  class="min-w-0 flex-1 leading-[1.45] text-foreground [overflow-wrap:anywhere]"
                >
                  {remoteMessage(remoteNotice, item.sourceDevice!)}
                </span>
                {#if partialPercent !== null}
                  <span
                    class="flex-none text-[11px] leading-[1.45] tabular-nums text-muted-foreground"
                  >
                    {partialPercent}%
                  </span>
                {/if}
              </div>
              {#if partialPercent !== null}
                <div
                  class="mt-1.5 h-[2px] w-full overflow-hidden rounded-full bg-[var(--qb-progress-track)]"
                  aria-hidden="true"
                >
                  <div
                    class="h-full rounded-full bg-[var(--pin-accent)] opacity-75"
                    style:width={`${partialPercent}%`}
                  ></div>
                </div>
              {/if}
            {/if}
            {#if showRemoteChanged}
              <p
                class="flex items-start gap-2 leading-[1.45] {remoteNotice
                  ? 'mt-1.5 text-[11px] text-muted-foreground'
                  : 'text-foreground/90'}"
              >
                <span class="mt-0.5 inline-flex w-3.5 flex-none justify-center" aria-hidden="true">
                  <FilePenLine class="qb-pin-text {remoteNotice ? 'h-3 w-3' : 'h-3.5 w-3.5'}" />
                </span>
                <span>{labels.changed}</span>
              </p>
            {/if}
          </div>
        {/key}
      {/if}

      <footer class="qb-takebar">
        {#if previewTransfer}
          <div class="qb-fade-enter flex min-w-0 flex-1 items-center gap-2 pl-1">
            <TransferProgress progress={previewTransfer} variant="preview" />
            <button
              type="button"
              class="qb-action shrink-0"
              onmousedown={(event) => event.preventDefault()}
              onclick={() => previewTransfer && clipDetails.cancel(previewTransfer.id)}
            >
              {t.cancel}
            </button>
          </div>
        {:else}
          <div class="flex min-w-0 flex-1 items-center gap-0.5" bind:clientWidth={actionWidth}>
            {#if active}
              <button
                type="button"
                class="qb-action"
                data-tip={selectedLabel}
                data-tip-keys="Esc"
                onmousedown={(event) => event.preventDefault()}
                onclick={clearSelection}
              >
                <X size={15} class="shrink-0" /><span class="truncate" aria-live="polite">
                  {selectedLabel}
                </span>
              </button>
              {#if fragments.length > 1 && clipboardStore.autoPaste}
                <button
                  type="button"
                  class="qb-action shrink-0"
                  aria-label={t.sequence}
                  data-tip={t.sequence}
                  disabled={refreshing ||
                    blocked ||
                    clipActions.isUsing ||
                    fragments.length > 10000}
                  onmousedown={(event) => event.preventDefault()}
                  onclick={() =>
                    itemType === 'files'
                      ? clipActions.startFiles(item, ordered)
                      : clipActions.startFragments(fragments)}
                >
                  {#if actionWidth < 207}
                    <ListOrdered size={16} />
                  {:else}
                    {chinese ? '逐条粘贴' : t.sequence}
                  {/if}
                </button>
              {/if}
            {:else}
              <div class="featured flex min-w-0 flex-1 gap-0.5" {@attach fitActionLabels}>
                {#each buttons as action (action.id)}
                  {@const current = featured.find((entry) => entry.id === action.id)}
                  {@const Icon = actionIcons[action.id]}
                  <button
                    type="button"
                    class="qb-action"
                    inert={!current}
                    data-tip={action.disabled ? t.cannotEditTruncated : action.label}
                    aria-label={action.label}
                    aria-pressed={action.id === 'format'
                      ? flipFormat
                      : action.id === 'withoutLocation'
                        ? withoutLocation
                        : undefined}
                    disabled={refreshing || clipActions.isUsing || action.disabled}
                    onmousedown={(event) => event.preventDefault()}
                    class:suggested={(activeTip === 'join' && action.id === 'joinLines') ||
                      (activeTip === 'clean' && action.id === 'cleanLinks')}
                    onclick={() => {
                      if (!current) return;
                      if (action.id === 'format') flipFormat = !flipFormat;
                      else void runQuickAction(current, host, full?.text);
                    }}
                  >
                    <Icon size={16} class="shrink-0" />
                    <span>
                      {action.id === 'edit'
                        ? chinese
                          ? '编辑'
                          : 'Edit'
                        : action.id === 'withoutLocation' && withoutLocation
                          ? action.label
                          : featuredLabel(action)}
                    </span>
                  </button>
                {/each}
              </div>
              <button
                type="button"
                class="qb-action shrink-0"
                class:suggested={activeTip === 'menu'}
                data-tip={t.actions}
                data-tip-keys={quickbarLabel('moreActions')}
                aria-label={t.actions}
                aria-haspopup="menu"
                aria-expanded={menuOpen}
                disabled={clipActions.isUsing}
                onmousedown={(event) => event.preventDefault()}
                onclick={onMenu}
              >
                <MoreHorizontal size={16} />
              </button>
            {/if}
          </div>
          <div class="take flex min-w-0 items-center gap-1">
            <button
              type="button"
              class="qb-action shrink-0"
              data-tip={clipboardStore.autoPaste ? t.copy : t.paste}
              data-tip-keys={quickbarLabel('oppositeAction')}
              disabled={clipActions.isUsing || blocked}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => take(clipActions.mode(true), false, clipboardStore.autoPaste)}
            >
              <SwapLabel
                value={!clipboardStore.keepOpen && clipboardStore.autoPaste && copied === 'item'}
                instant={copied === 'item'}
                class="gap-1"
              >
                {#if !clipboardStore.keepOpen && clipboardStore.autoPaste && copied === 'item'}
                  <Check size={14} />{t.copied}
                {:else}
                  {clipboardStore.autoPaste ? t.copy : t.paste}
                {/if}
              </SwapLabel>
            </button>
            <button
              type="button"
              class="qb-go"
              {@attach growButton}
              data-tip={(clipboardStore.keepOpen && clipActions.feedback) || primary}
              data-tip-clipped
              disabled={clipActions.isUsing || blocked}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => take()}
            >
              {#if targetIcon}<img src={targetIcon} alt="" width="18" height="18" />{/if}
              {#if clipboardStore.keepOpen}
                <SwapLabel
                  value={clipActions.feedback}
                  instant={!!clipActions.feedback}
                  reserve={[primary === t.copied ? t.copy : primary, t.copied]}
                >
                  <span>{clipActions.feedback || primary}</span>
                </SwapLabel>
              {:else}
                <span>{primary}</span>
              {/if}
              {#if !cyclingLabel}<kbd>{shortcutLabel('Enter')}</kbd>{/if}
            </button>
          </div>
        {/if}
      </footer>
    {/if}
  </fieldset>
{/if}

<style>
  fieldset:disabled :global(button) {
    pointer-events: none;
  }
  .tinted {
    background: var(--tint);
    --foreground: rgb(var(--ink));
    --muted-foreground: rgb(var(--ink)/0.86);
    --color-foreground: var(--foreground);
    --color-muted-foreground: var(--muted-foreground);
    --pin-accent: var(--foreground);
    --qb-hover: rgb(var(--ink)/0.1);
    --qb-pick: rgb(var(--ink)/0.18);
    --primary: var(--foreground);
    --primary-foreground: var(--tint);
  }
  .preview-body {
    --content-width: calc(100cqw - 44px);
    scrollbar-width: thin;
    scrollbar-color: var(--qb-divider) transparent;
  }
  .preview-body > :global(:not(.cells)) {
    width: var(--content-width);
  }
  .preview-body :global(.cells) {
    border: 0;
    border-radius: 0;
    background: none;
    min-width: var(--content-width);
  }
  .preview-body :global(.single-col) {
    max-width: var(--content-width);
  }
  .preview-body :global(.cell) {
    border-right: 0;
    padding: 0;
  }
  .cell-value {
    display: block;
    width: 100%;
    height: 100%;
    padding: 0 10px;
    font-size: 13.5px;
    font-variant-numeric: tabular-nums;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: cell;
    text-align: right;
  }
  .cell-value.first {
    text-align: left;
  }
  .cell-value.heading {
    color: var(--muted-foreground);
    font-size: 12.5px;
  }
  .cell-value:hover {
    background: var(--qb-hover);
  }
  .cell-value[aria-pressed='true'] {
    background: var(--qb-pick);
  }
  .preview-body :global(.last-row .cell-value) {
    font-weight: 600;
  }
  :global(.qb-preview .preview-icon-btn) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    color: var(--muted-foreground);
  }
  :global(.qb-preview .preview-icon-btn:hover:not(:disabled)) {
    background: var(--qb-hover);
    color: var(--foreground);
  }
  .preview-icon-btn.pinned {
    color: var(--pin-accent);
  }
  .preview-icon-btn.is-danger:hover {
    color: var(--destructive);
  }
  button.suggested {
    color: var(--primary);
    background: var(--qb-selection);
  }
  .take {
    max-width: 62%;
  }
  .qb-takebar .qb-action {
    gap: 4px;
    padding-inline: 5px;
    font-size: 12px;
  }
  .take .qb-go {
    padding-inline: 10px;
    gap: 4px;
  }
  .featured .qb-action {
    position: relative;
    overflow: hidden;
    flex: none;
  }
  .featured span:global(.invisible) {
    position: absolute;
  }
  @media (prefers-reduced-motion: no-preference) {
    .pinned :global(svg) {
      animation: preview-pop var(--motion-base) var(--qb-ease);
    }
    @keyframes preview-pop {
      from {
        scale: 0.6;
      }
    }
  }
</style>
