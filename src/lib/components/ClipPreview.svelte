<script lang="ts">
  import {
    featuredActions,
    featuredLabel,
    contentActions,
    runQuickAction,
    editAction,
    type ActionHost,
  } from '$lib/actions';
  import { actionIcons } from './quickbar/action-icons';
  import { favoriteTemplate, MAX_TEXT_DETAIL_BYTES } from '$lib/utils/template';
  import { CODE_PREVIEW_CLASS } from '$lib/constants';
  import { onDestroy, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { ClipItem, ClipDetail, PreviewHighlights, RemoteFilesProgress } from '$lib/types';
  import { RequestSequencer } from '$lib/utils/request-sequencer';
  import { userError } from '$lib/utils/user-error';
  import type { PreviewTip } from '$lib/utils/quickbar-tips.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails, isRemoteFileClip, trackSplitTable } from '$lib/stores/clip-details.svelte';
  import TransferProgress from './TransferProgress.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { previewLabels } from '$lib/i18n/preview';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import {
    clipText,
    decodeFilePaths,
    highlightSegments,
    isSingleUrl,
    looksLikeCode,
    looksLikeDirectory,
    parseColorValue,
  } from '$lib/utils/clip-items';
  import Button from './ui/Button.svelte';
  import ColorPreview from './preview/ColorPreview.svelte';
  import FilePreview from './preview/FilePreview.svelte';
  import ImagePreview from './preview/ImagePreview.svelte';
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
    Pencil,
    Star,
    Trash2,
    WifiOff,
  } from 'lucide-svelte';

  const AUTO_LOAD_IMAGE_BYTES = 4 * 1024 * 1024;
  let {
    item,
    host,
    menuOpen,
    onMenu,
    multiCount,
    mergeCount,
    mergeLabel,
    previewTransfer,
    onUseSelection,
    narrow,
    onBack,
    activeTip,
    onTip,
    onLearn,
  }: {
    item: ClipItem | undefined;
    host: ActionHost;
    menuOpen: boolean;
    onMenu: (button: HTMLButtonElement) => void;
    multiCount: number;
    mergeCount: number;
    mergeLabel: string;
    previewTransfer?: RemoteFilesProgress;
    onUseSelection: () => void;
    narrow: boolean;
    onBack: () => void;
    activeTip: string | null;
    onTip: (key: PreviewTip | null) => void;
    onLearn: (key: PreviewTip) => void;
  } = $props();
  const t = $derived(i18n.t);
  const labels = $derived(previewLabels[i18n.locale]);
  const multi = $derived(multiCount > 0);
  const selectionAction = $derived.by(() => {
    if (multiCount === 1)
      return clipboardStore.autoPaste ? labels.pasteSelection : labels.copySelection;
    return i18n.format(labels.merge, { action: mergeLabel, n: mergeCount });
  });
  let detail = $state.raw<ClipDetail | null>(null);
  let loading = $state(false);
  let slowLoad = $state(false);
  let body: HTMLDivElement | undefined = $state();
  let imagePreview = $state<ImagePreview>();
  let copied = $state<string | number | null>(null);
  let copyTimer: ReturnType<typeof setTimeout>;
  let autoLoadTimer: ReturnType<typeof setTimeout>;
  let transferDoneTimer: ReturnType<typeof setTimeout>;
  let transferCompleted = $state(false);
  let wasTransferring = false;
  let trackedTransferId: string | null = null;
  let detailRequest: Promise<ClipDetail | null> | undefined;

  onDestroy(() => {
    detailRequest = undefined;
    clearTimeout(copyTimer);
    clearTimeout(transferDoneTimer);
    onTip(null);
  });

  function load(id: string): Promise<ClipDetail | null> {
    clearTimeout(autoLoadTimer);
    if (detailRequest) return detailRequest;
    loading = true;
    const request = clipDetails.fetchFullClip(id).then((loaded) => {
      if (request !== detailRequest) return null;
      detailRequest = undefined;
      detail = loaded;
      loading = false;
      return loaded;
    });
    detailRequest = request;
    return request;
  }

  const itemId = $derived(item?.id ?? null);
  const itemType = $derived(item?.contentType ?? null);
  const itemBytes = $derived(item?.contentBytes ?? 0);
  const itemTimestamp = $derived(item?.timestamp ?? 0);
  const remote = $derived(item && isRemoteFileClip(item));
  const ready = $derived(item && !clipDetails.needsDownload(item));
  const remoteStatus = $derived(remote && item ? clipDetails.remote.get(item.id) : undefined);
  const remoteChanged = $derived(!!remoteStatus?.changed);
  const remoteResumable = $derived(!!remote && !!item && clipDetails.resumable(item.id));
  const fileMessage = $derived(remote && item ? clipDetails.message(item) : '');
  const remoteNotice = $derived.by(
    (): {
      kind: 'offline' | 'interrupted' | 'deleted' | 'noSpace' | 'error';
      tone: 'neutral' | 'warn' | 'danger';
      text: string;
    } | null => {
      if (!fileMessage || previewTransfer || !item) return null;
      if (fileMessage === labels.deleted)
        return { kind: 'deleted', tone: 'danger', text: fileMessage };
      if (fileMessage === labels.noSpace)
        return { kind: 'noSpace', tone: 'danger', text: fileMessage };
      if (
        item.sourceDevice &&
        fileMessage === i18n.format(labels.offline, { name: item.sourceDevice })
      )
        return { kind: 'offline', tone: 'neutral', text: fileMessage };
      if (remoteResumable && (fileMessage === labels.interrupted || fileMessage === labels.paused))
        return { kind: 'interrupted', tone: 'warn', text: fileMessage };
      return { kind: 'error', tone: 'danger', text: fileMessage };
    }
  );
  const partialPercent = $derived.by(() => {
    if (remoteNotice?.kind !== 'interrupted') return null;
    if (!remoteStatus || !remoteStatus.total || !remoteStatus.received) return null;
    return Math.min(
      99,
      Math.max(1, Math.round((remoteStatus.received / remoteStatus.total) * 100))
    );
  });
  const showRemoteChanged = $derived(remoteChanged && remoteNotice?.kind !== 'deleted');
  const statusKey = $derived(`${remoteNotice?.kind ?? ''}:${showRemoteChanged ? 1 : 0}`);
  const editingContent = $derived(!multi && !!itemId && itemId === clipboardStore.editingClipId);
  const fileMissing = $derived(itemId !== null && clipDetails.fileMissing(itemId));

  $effect(() => {
    const id = itemId;
    const transferring = !!previewTransfer && previewTransfer.id === id;
    const isReady = !!remote && !!ready;
    if (id !== trackedTransferId) {
      trackedTransferId = id;
      wasTransferring = transferring;
      transferCompleted = false;
      clearTimeout(transferDoneTimer);
      return;
    }
    if (transferring) {
      wasTransferring = true;
      transferCompleted = false;
      clearTimeout(transferDoneTimer);
    } else if (wasTransferring) {
      wasTransferring = false;
      if (isReady) {
        transferCompleted = true;
        clearTimeout(transferDoneTimer);
        transferDoneTimer = setTimeout(() => (transferCompleted = false), 1500);
      }
    }
  });
  const canUseSelection = $derived.by(() => {
    if (multiCount > 1) return true;
    if (multiCount === 1) {
      const id = selectionStore.selectedIds.values().next().value;
      return !!id && !clipDetails.fileMissing(id);
    }
    return !fileMissing;
  });

  $effect.pre(() => {
    const id = itemId;
    const type = itemType;
    const bytes = itemBytes;
    void itemTimestamp;
    let cached = id ? (clipDetails.getCachedFullClip(id) ?? null) : null;
    if (type === 'image') {
      const version = item?.imageVersion;
      void clipboardStore.imageRevision;
      if (id && cached && cached.imageVersion !== version) {
        clipDetails.invalidate(id);
        cached = null;
      }
    }
    void ready;
    detailRequest = undefined;
    copied = null;
    detail = cached;
    loading = false;
    if (body) body.scrollTop = 0;
    if (!id || !type || cached) return;

    const shouldAutoLoad =
      remote ||
      (type === 'text' && item?.isPinned && bytes <= MAX_TEXT_DETAIL_BYTES) ||
      (type !== 'image' && bytes <= 256 * 1024) ||
      (type === 'image' && bytes <= AUTO_LOAD_IMAGE_BYTES);
    if (!shouldAutoLoad) return;

    loading = true;
    const delay = type === 'image' ? 120 : 40;
    autoLoadTimer = setTimeout(() => void load(id), delay);
    return () => clearTimeout(autoLoadTimer);
  });

  $effect(() => {
    void itemId;
    if (!loading) return;
    const timer = setTimeout(() => (slowLoad = true), 150);
    return () => {
      clearTimeout(timer);
      slowLoad = false;
    };
  });

  const full = $derived.by(() => {
    if (!detail || detail.id !== item?.id) return null;
    const qr = clipDetails.qrResult(detail.id);
    if (!qr || (!detail.qrPending && qr.qrPending)) return detail;
    return {
      ...detail,
      qrText: qr.qrText,
      qrUnreadable: qr.qrUnreadable,
      qrPending: qr.qrPending,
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
    if (!id || !query || !highlightContent?.length || !highlightMetadata) return null;
    return { id, query };
  });
  let resolved = $state.raw<{ target: typeof highlightTarget; ranges: PreviewHighlights }>();
  const highlights = $derived(resolved?.target === highlightTarget ? resolved.ranges : undefined);
  $effect(() => {
    const target = highlightTarget;
    if (!target) {
      resolved = undefined;
      return;
    }
    if (clipboardStore.interactionPending || highlights) return;
    const request = highlightRequests.next();
    void invoke<PreviewHighlights>('get_preview_highlights', target)
      .then((ranges) => {
        if (highlightRequests.isCurrent(request)) resolved = { target, ranges };
      })
      .catch((error) => {
        if (!highlightRequests.isCurrent(request)) return;
        resolved = { target, ranges: { textRanges: [], imageRanges: [] } };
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

  $effect(() => {
    if (!body || !text || !matches.length || editingContent) return;
    const first = body.querySelector('pre mark');
    if (first)
      body.scrollTop +=
        first.getBoundingClientRect().top -
        body.getBoundingClientRect().top -
        body.clientHeight / 2;
  });

  const textIsPartial = $derived(
    full && !showExcerpt ? full.truncated : new TextEncoder().encode(text).length < itemBytes
  );
  const template = $derived(item && favoriteTemplate(item, full));
  export function isTemplate() {
    return !!template;
  }
  const splitTable = trackSplitTable(
    () => (multi ? null : full),
    () => !!item?.hasHtml
  );
  const table = $derived(splitTable());
  const content = $derived(
    !multi && item && ready && !editingContent && table != null
      ? contentActions(item, actionDetail, host, { table })
      : []
  );
  export function hasContent() {
    return content.length > 0;
  }
  let featuredWidth = $state(0);
  let featuredNeeded = $state(0);
  const compact = $derived(featuredWidth < featuredNeeded);
  const featured = $derived(
    item ? featuredActions(item, actionDetail, host, content, !!table) : []
  );
  const color = $derived(item?.contentType === 'text' ? parseColorValue(text) : null);
  const isUrl = $derived(item?.contentType === 'text' && isSingleUrl(text));
  const isCode = $derived(item?.contentType === 'text' && !color && looksLikeCode(text));
  const tip = $derived.by((): PreviewTip | null => {
    if (multi || clipboardStore.interactionPending) return null;
    if (editingContent) return 'edit';
    if (full?.cleanedText && !full.originalText) return 'clean';
    if (featured[0]?.id === 'joinLines') return 'join';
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
      (full?.remoteFiles?.[0]?.directory ?? looksLikeDirectory(decodeFilePaths(item)[0] ?? ''))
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
    if (item && !full) await load(item.id);
  }

  export async function startEditContent() {
    if (!item || item.contentType !== 'text' || multi || clipboardStore.interactionPending) return;
    if (item.contentBytes > MAX_TEXT_DETAIL_BYTES || full?.truncated) {
      toastStore.add(t.cannotEditTruncated, 'error');
      return;
    }
    const targetId = item.id;
    const loaded = full ?? (await load(targetId));
    if (!item || item.id !== targetId || multi || clipboardStore.interactionPending) return;
    if (!loaded) {
      toastStore.add(t.loadContentFailed, 'error');
      return;
    }
    if (loaded.truncated) {
      toastStore.add(t.cannotEditTruncated, 'error');
      return;
    }
    clipboardStore.setContentDraft(targetId, clipboardStore.contentDrafts[targetId] ?? loaded.text);
    clipboardStore.editingClipId = targetId;
  }

  function showSavedContent(targetId: string, nextContent: string) {
    if (item?.id !== targetId) return;
    detail = {
      id: targetId,
      contentType: 'text',
      copiedAt: item.copiedAt,
      sourceUrl: item.sourceUrl,
      sourceDevice: item.sourceDevice,
      text: nextContent,
      filePaths: [],
      remoteFiles: null,
      imageVersion: null,
      imageText: [],
      qrText: null,
      qrUnreadable: false,
      qrPending: false,
      truncated: false,
      originalText: null,
      removedTracking: [],
      reportSites: [],
      reportParams: [],
      cleanedText: null,
      hasPhotos: false,
    };
    void load(targetId);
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

  export function clearImageSelection() {
    return imagePreview?.clearSelection();
  }

  export function copyImage() {
    const text = imagePreview?.selectedText();
    if (text) {
      void copyText(text, 'item');
    } else {
      const input = document.activeElement;
      if (
        multi ||
        !window.getSelection()?.isCollapsed ||
        (input instanceof HTMLInputElement && input.selectionStart !== input.selectionEnd)
      )
        return false;
      void handleCopy();
    }
    return true;
  }

  async function copyFilePath(index: number) {
    if (!item) return;
    const id = item.id;
    const loaded = full ?? (await load(id));
    if (item?.id !== id || !loaded || multi || clipboardStore.interactionPending) return;
    await copyText(loaded.filePaths[index], index);
  }

  async function copyText(value: string, key: string | number) {
    const id = itemId;
    if (id && (await clipActions.copyPlainText(value))) markCopied(id, key);
  }
</script>

{#if item}
  <fieldset
    class="flex h-full min-w-0 flex-col text-foreground"
    disabled={clipboardStore.interactionPending}
    aria-label={typeTitle}
  >
    <span class="sr-only" aria-live="polite">{copied !== null ? t.copied : ''}</span>
    <header
      class="flex flex-none items-center justify-between gap-2 border-b border-border px-4 py-2.5"
    >
      <div class="flex min-w-0 items-center gap-1.5">
        {#if narrow}
          <button
            type="button"
            class="preview-icon-btn flex-none"
            title={labels.back}
            aria-label={labels.back}
            onmousedown={(event) => event.preventDefault()}
            onclick={onBack}
          >
            <ArrowLeft class="h-4 w-4" />
          </button>
        {/if}
        {#if item.isPinned}
          <Star class="qb-pin-text h-3 w-3 flex-none fill-current" aria-hidden="true" />
        {/if}
        <span class="truncate text-[12px] font-medium text-muted-foreground">{typeTitle}</span>
        {#if transferCompleted}
          <Check
            class="qb-success-text qb-transfer-enter h-3.5 w-3.5 flex-none"
            aria-hidden="true"
          />
        {:else if slowLoad}
          <Loader2
            class="h-3.5 w-3.5 flex-none animate-spin text-muted-foreground"
            aria-label={t.loading}
          />
        {/if}
      </div>
      {#if !editingContent && !multi}
        <div class="flex flex-none items-center gap-0.5">
          <button
            type="button"
            class="preview-icon-btn {item.isPinned ? 'is-pinned animate-pin-pop' : ''}"
            title={item.isPinned ? t.unpin : t.pin}
            aria-label={item.isPinned ? t.unpin : t.pin}
            aria-pressed={item.isPinned}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => void clipboardStore.togglePin(item.id, false)}
          >
            <Star class="h-4 w-4 {item.isPinned ? 'fill-current' : ''}" />
          </button>
          {#if item.contentType === 'text'}
            {@const action = editAction(item, host.detail)}
            {@const disabled = !canEdit}
            <button
              type="button"
              class="preview-icon-btn"
              title={disabled
                ? t.cannotEditTruncated
                : action.label + ' · ' + shortcutLabel(action.shortcut!)}
              aria-label={action.label}
              {disabled}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => action.run('default', '')}
            >
              <Pencil class="h-4 w-4" />
            </button>
          {/if}
          <button
            type="button"
            class="preview-icon-btn is-danger"
            title={t.delete}
            aria-label={t.delete}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => void clipboardStore.deleteItem(item.id)}
          >
            <Trash2 class="h-4 w-4" />
          </button>
          <button
            type="button"
            class="preview-icon-btn"
            class:suggested={activeTip === 'menu'}
            title={t.actions}
            aria-label={t.actions}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            disabled={clipActions.isUsing}
            onmousedown={(event) => event.preventDefault()}
            onclick={(event) => onMenu(event.currentTarget)}
          >
            <MoreHorizontal class="h-4 w-4" />
          </button>
        </div>
      {/if}
    </header>

    <div
      bind:this={body}
      class="min-h-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-contain p-4"
      aria-busy={loading}
    >
      {#if editingContent}
        <ClipEditor
          itemId={item.id}
          suggested={activeTip === 'edit'}
          onSaved={showSavedContent}
          {onLearn}
        />
      {:else if item.contentType === 'image'}
        {#key item.id + ':' + item.imageVersion}
          <ImagePreview
            bind:this={imagePreview}
            loadTextOnly={itemBytes > AUTO_LOAD_IMAGE_BYTES}
            imageRanges={highlights?.imageRanges}
            {item}
            {full}
            {loading}
            {multi}
            copied={copied === 'qr'}
            onCopy={(value) => void copyText(value, 'qr')}
          />
        {/key}
      {:else if color}
        <ColorPreview {color} {multi} {copied} onCopy={copyText} />
      {:else if item.contentType === 'files'}
        <FilePreview {item} {full} {multi} {copied} onCopy={copyFilePath} />
      {:else}
        <pre
          class="m-0 cursor-text whitespace-pre-wrap [overflow-wrap:anywhere] select-text selection:bg-foreground/15 {isCode
            ? CODE_PREVIEW_CLASS
            : isUrl
              ? 'qb-link-text font-sans text-[13px] leading-[1.6]'
              : 'font-sans text-[13px] leading-[1.65]'}">{#each (showExcerpt ? null : template?.parts) ?? [{ text, start: 0, field: undefined }] as part, index (index)}<span
              class={part.field !== undefined ? 'rounded bg-primary/10 text-primary' : undefined}
              >{#each highlightSegments( part.text, matches, { offset: part.start } ) as segment}{#if segment.match}<mark
                    class="qb-mark">{segment.text}</mark
                  >{:else}{segment.text}{/if}{/each}</span
            >{/each}</pre>
      {/if}

      {#if !editingContent && !loading && (!full || full.truncated)}
        <div class="mt-3 flex flex-col gap-2 text-[11px] text-muted-foreground">
          {#if !full}
            <Button variant="outline" size="sm" onclick={expand}>
              {t.fullPreview}
            </Button>
            <span>{t.previewTruncated}</span>
          {:else}
            <span>{t.previewLimited}</span>
          {/if}
        </div>
      {/if}
    </div>

    {#if !editingContent}
      {#if remoteNotice || showRemoteChanged}
        {@const stripTone = remoteNotice?.tone ?? 'warn'}
        {#key statusKey}
          <div
            class="qb-status-enter flex-none border-t border-border px-4 py-2 text-xs {stripTone ===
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
                {:else if remoteNotice.kind === 'interrupted'}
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
                  {remoteNotice.text}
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

      <div class="flex-none border-t border-border px-4 py-2 text-xs">
        <ClipMetadata
          {item}
          {full}
          {text}
          {textIsPartial}
          {singleFolder}
          imageDimensions={imagePreview?.size() ?? null}
          {multi}
          {host}
        />
      </div>

      <footer
        class="flex min-h-[45px] flex-none items-center justify-end gap-2 border-t border-border px-3 py-2"
      >
        {#if previewTransfer}
          <div class="qb-transfer-enter flex min-w-0 flex-1 items-center gap-2 pl-1">
            <TransferProgress progress={previewTransfer} variant="preview" />
            <button
              type="button"
              class="preview-ghost-btn flex-none"
              onmousedown={(event) => event.preventDefault()}
              onclick={() => previewTransfer && clipDetails.cancel(previewTransfer.id)}
            >
              {t.cancel}
            </button>
          </div>
        {:else}
          <div class="qb-fade-enter flex min-w-0 flex-1 items-center justify-end gap-1.5">
            {#if !multi}
              <div
                class="featured relative flex min-w-0 flex-1 items-center gap-0.5"
                class:compact
                bind:clientWidth={featuredWidth}
              >
                {#each featured as action, index (action.id)}
                  {@const Icon = actionIcons[action.id]}
                  <button
                    type="button"
                    class="preview-ghost-btn min-w-0 gap-1"
                    title={action.label}
                    aria-label={action.label}
                    disabled={clipActions.isUsing}
                    onmousedown={(event) => event.preventDefault()}
                    class:suggested={(activeTip === 'join' && action.id === 'joinLines') ||
                      (activeTip === 'clean' && action.id === 'cleanLinks')}
                    onclick={() => runQuickAction(action, host, full?.text)}
                  >
                    <Icon size={compact && index > 0 ? 16 : 14} class="shrink-0" />
                    <span class="featured-label truncate">{featuredLabel(action)}</span>
                  </button>
                {/each}
                <div aria-hidden="true" class="featured-measure" bind:clientWidth={featuredNeeded}>
                  {#each featured as action (action.id)}
                    {@const Icon = actionIcons[action.id]}
                    <span class="preview-ghost-btn gap-1">
                      <Icon class="h-3.5 w-3.5 shrink-0" />{featuredLabel(action)}
                    </span>
                  {/each}
                </div>
              </div>
              <button
                type="button"
                class="preview-ghost-btn gap-1 transition-opacity duration-150 {clipboardStore.autoPaste &&
                copied === 'item'
                  ? 'qb-success-text'
                  : ''}"
                disabled={clipActions.isUsing || fileMissing}
                onmousedown={(event) => event.preventDefault()}
                onclick={() =>
                  clipboardStore.autoPaste
                    ? void handleCopy()
                    : void clipActions.useClip(item, 'opposite')}
              >
                {#if clipboardStore.autoPaste && copied === 'item'}
                  <Check class="h-3.5 w-3.5" />
                  {t.copied}
                {:else}
                  {clipboardStore.autoPaste ? t.copy : t.paste}
                {/if}
              </button>
            {/if}
            <button
              type="button"
              class="inline-flex h-7 items-center gap-1.5 rounded-md bg-primary px-2.5 text-xs font-medium text-primary-foreground transition-opacity duration-150 hover:opacity-90 disabled:opacity-45"
              disabled={clipActions.isUsing || !canUseSelection}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => onUseSelection()}
            >
              {copied === 'item' && (!clipboardStore.autoPaste || multi)
                ? t.copied
                : multi
                  ? selectionAction
                  : remote && remoteResumable
                    ? labels.resume
                    : clipboardStore.autoPaste
                      ? t.paste
                      : t.copy}
              <span class="text-[10px] opacity-65">{shortcutLabel('Enter')}</span>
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
  .featured {
    container-type: inline-size;
    white-space: nowrap;
  }
  .featured .preview-ghost-btn {
    padding-inline: 0.375rem;
  }
  .featured button + button {
    flex-shrink: 0;
  }
  .featured-measure {
    position: absolute;
    inset-block-start: 0;
    inset-inline-start: 0;
    display: flex;
    gap: 0.125rem;
    visibility: hidden;
    pointer-events: none;
  }
  .compact button + button .featured-label {
    display: none;
  }
  @container (width < 11rem) {
    .featured .preview-ghost-btn {
      padding-inline: 0.25rem;
    }
  }
  button.suggested,
  button.preview-icon-btn.suggested {
    color: var(--primary);
    background: var(--qb-selection);
  }
  :global(.qb-preview .preview-icon-btn) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.625rem;
    height: 1.625rem;
    border-radius: 5px;
    color: var(--muted-foreground);
  }
  :global(.qb-preview .preview-icon-btn:hover:not(:disabled)) {
    background: var(--qb-hover);
    color: var(--foreground);
  }
  :global(.qb-preview .preview-icon-btn:disabled) {
    opacity: 0.35;
    pointer-events: none;
  }
  .preview-icon-btn.is-pinned {
    color: var(--pin-accent);
  }
  .preview-icon-btn.is-pinned:hover {
    color: var(--pin-accent);
  }
  .preview-icon-btn.is-danger:hover {
    color: var(--destructive);
  }
  .preview-ghost-btn {
    display: inline-flex;
    align-items: center;
    height: 1.75rem;
    padding: 0 0.5rem;
    border-radius: 5px;
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .preview-ghost-btn:hover:not(:disabled) {
    background: var(--qb-hover);
    color: var(--foreground);
  }
  .preview-ghost-btn:disabled {
    opacity: 0.4;
  }
</style>
