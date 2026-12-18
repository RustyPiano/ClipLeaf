<script lang="ts">
  import {
    featuredActions,
    runQuickAction,
    canShowQr,
    editAction,
    type ActionHost,
  } from '$lib/actions';
  import { actionIcons } from './quickbar/action-icons';
  import { favoriteTemplate, MAX_TEXT_DETAIL_BYTES } from '$lib/utils/template';
  import { CODE_PREVIEW_CLASS } from '$lib/constants';
  import { onDestroy, untrack } from 'svelte';
  import type { ClipItem, ClipDetail, RemoteFilesProgress } from '$lib/types';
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
    decodeClipText,
    decodeFilePaths,
    firstTextMatch,
    isSingleUrl,
    looksLikeCode,
    parseColorValue,
  } from '$lib/utils/clip-items';
  import Button from './ui/Button.svelte';
  import QrCodePreview from './preview/QrCodePreview.svelte';
  import ColorPreview from './preview/ColorPreview.svelte';
  import FilePreview from './preview/FilePreview.svelte';
  import ImagePreview from './preview/ImagePreview.svelte';
  import ClipMetadata from './preview/ClipMetadata.svelte';
  import ClipEditor from './preview/ClipEditor.svelte';
  import {
    ArrowLeft,
    Check,
    CircleAlert,
    Copy,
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
  let imageDimensions = $state<{ width: number; height: number } | null>(null);
  let imagePreview = $state<ImagePreview>();
  let copied = $state<string | number | null>(null);
  let showQrCode = $state(false);
  let decodedQrCode = $state.raw<{ id: string; text: string } | null>(null);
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

  $effect(() => {
    void itemId;
    void clipboardStore.imageRevision;
    imageDimensions = null;
    decodedQrCode = null;
  });

  $effect(() => {
    const id = itemId;
    const type = itemType;
    const bytes = itemBytes;
    void itemTimestamp;
    if (type === 'image') {
      void item?.content;
      void clipboardStore.imageRevision;
    }
    void ready;
    detailRequest = undefined;
    copied = null;
    showQrCode = false;
    const cached = id ? (clipDetails.getCachedFullClip(id) ?? null) : null;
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

  const full = $derived(detail?.id === item?.id ? detail : null);
  const text = $derived(
    full?.text ??
      (item?.contentType === 'text'
        ? decodeClipText(item, t.emptyContent)
        : item
          ? decodeFilePaths(item).join('\n')
          : '')
  );
  const query = $derived(clipboardStore.displayQuery);
  const match = $derived(itemType === 'text' ? firstTextMatch(text, query) : null);
  let matchElement: HTMLElement | undefined = $state();

  $effect(() => {
    if (!body || !match || !matchElement) return;
    body.scrollTop +=
      matchElement.getBoundingClientRect().top -
      body.getBoundingClientRect().top -
      body.clientHeight / 2;
  });

  const textIsPartial = $derived(
    full ? full.truncated : new TextEncoder().encode(text).length < itemBytes
  );
  const template = $derived(item && favoriteTemplate(item, full));
  export function isTemplate() {
    return !!template;
  }
  const isTable = trackSplitTable(
    () => (multi ? null : full),
    () => !!item?.hasHtml
  );
  const featured = $derived(
    !multi && item && ready && !editingContent
      ? featuredActions(item, full, host, {
          learn: onLearn,
          table: isTable(),
          imageText: imagePreview?.recognizedText(),
        })
      : []
  );
  const primary = $derived(featured[0]);
  const contextual = $derived(featured.find((action) => action.copy));
  const color = $derived(item?.contentType === 'text' ? parseColorValue(text) : null);
  const isUrl = $derived(item?.contentType === 'text' && isSingleUrl(text));
  const isCode = $derived(item?.contentType === 'text' && !color && looksLikeCode(text));
  const canShowQrCode = $derived(
    !multi && isUrl && !textIsPartial && !editingContent && canShowQr(text)
  );
  const imageQrText = $derived(
    decodedQrCode && decodedQrCode.id === item?.id ? decodedQrCode.text : null
  );
  const tip = $derived.by((): PreviewTip | null => {
    if (multi || clipboardStore.interactionPending) return null;
    if (editingContent) return 'edit';
    if (contextual?.id === 'cleanLinks') return 'clean';
    if (canShowQrCode && !showQrCode) return 'qr';
    if (contextual?.id === 'joinLines') return 'join';
    return null;
  });
  $effect(() => {
    const key = tip;
    untrack(() => onTip(key));
  });

  $effect(() => {
    const id = full?.contentType === 'image' ? full.id : null;
    if (!id) return;
    let active = true;
    const timer = setTimeout(async () => {
      const decoded = await clipActions.decodeQrCode(id);
      if (active && decoded) decodedQrCode = { id, text: decoded };
    }, 250);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  });

  const typeTitle = $derived(
    item?.contentType === 'image'
      ? t.image
      : item?.contentType === 'files'
        ? t.files
        : color
          ? t.colorPreview
          : isUrl
            ? t.filterLink
            : t.text
  );

  const canEdit = $derived(
    item?.contentType === 'text' && !full?.truncated && item.contentBytes <= MAX_TEXT_DETAIL_BYTES
  );

  export async function expand(): Promise<void> {
    if (item && !full) await load(item.id);
  }

  export async function showQr() {
    if (!item || multi || clipboardStore.interactionPending) return;
    const id = item.id;
    if (!full && !(await load(id))) return;
    if (item?.id !== id || !canShowQrCode || clipboardStore.interactionPending) return;
    showQrCode = true;
    onLearn('qr');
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
    showQrCode = false;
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
      imageUrl: null,
      imageText: [],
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
            <Star class="h-3.5 w-3.5 {item.isPinned ? 'fill-current' : ''}" />
          </button>
          {#if item.contentType === 'text' || item.contentType === 'image'}
            {@const action = editAction(item, host.detail)}
            {@const disabled = item.contentType === 'text' && !canEdit}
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
              <Pencil class="h-3.5 w-3.5" />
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
            <Trash2 class="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            class="preview-icon-btn"
            title={t.actions}
            aria-label={t.actions}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            disabled={clipActions.isUsing}
            onmousedown={(event) => event.preventDefault()}
            onclick={(event) => onMenu(event.currentTarget)}
          >
            <MoreHorizontal class="h-3.5 w-3.5" />
          </button>
        </div>
      {/if}
    </header>

    <div bind:this={body} class="min-h-0 flex-1 overflow-auto p-4" aria-busy={loading}>
      {#if editingContent}
        <ClipEditor
          itemId={item.id}
          suggested={activeTip === 'edit'}
          onSaved={showSavedContent}
          {onLearn}
        />
      {:else if showQrCode && canShowQrCode}
        <QrCodePreview {text} />
      {:else if item.contentType === 'image'}
        {#key item.id + ':' + clipboardStore.imageRevision}
          <ImagePreview
            bind:this={imagePreview}
            loadTextOnly={itemBytes > AUTO_LOAD_IMAGE_BYTES}
            {item}
            {full}
            {loading}
            {multi}
            copied={copied === 'qr'}
            {imageQrText}
            bind:imageDimensions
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
              : 'font-sans text-[13px] leading-[1.65]'}">{#each template?.parts ?? [{ text, start: 0, field: undefined }] as part, index (index)}{@const offset =
              match ? match.index - part.start : -1}<span
              class={part.field !== undefined ? 'rounded bg-primary/10 text-primary' : undefined}
              >{#if match && offset < part.text.length && offset + match[0].length > 0}{part.text.slice(
                  0,
                  Math.max(0, offset)
                )}<mark class="qb-mark" bind:this={matchElement}
                  >{part.text.slice(Math.max(0, offset), offset + match[0].length)}</mark
                >{part.text.slice(offset + match[0].length)}{:else}{part.text}{/if}</span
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
          {imageDimensions}
          {multi}
          onFilterSource={host.filter}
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
              {#if primary}
                {@const Icon = actionIcons[primary.id]}
                {@const label = primary.id === 'split' ? labels.split : primary.label}
                <div class="featured flex min-w-0 flex-1 items-center gap-0.5">
                  <button
                    type="button"
                    class="preview-ghost-btn gap-1"
                    title={label}
                    aria-label={label}
                    disabled={clipActions.isUsing}
                    onmousedown={(event) => event.preventDefault()}
                    onclick={() => runQuickAction(primary, host)}
                  >
                    <Icon class="h-3.5 w-3.5 shrink-0" />
                    <span
                      class="featured-label"
                      class:long={primary.id === 'cleanLinks' || primary.id === 'withoutLocation'}
                    >
                      {label}
                    </span>
                  </button>
                  {#if contextual?.copy}
                    <button
                      type="button"
                      class="preview-ghost-btn gap-1"
                      class:suggested={(activeTip === 'clean' && contextual.id === 'cleanLinks') ||
                        (activeTip === 'join' && contextual.id === 'joinLines')}
                      title={contextual.copy.label}
                      aria-label={contextual.copy.label}
                      disabled={clipActions.isUsing}
                      onmousedown={(event) => event.preventDefault()}
                      onclick={contextual.copy.run}
                    >
                      <Copy class="h-3.5 w-3.5 shrink-0" />
                      <span class="copy-label">{contextual.copy.label}</span>
                    </button>
                  {/if}
                </div>
              {/if}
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
  @container (width < 9rem) {
    .featured-label {
      display: none;
    }
  }
  @container (width < 11rem) {
    .featured:has(.copy-label) .featured-label {
      display: none;
    }
  }
  @container (width < 14rem) {
    .featured:has(.copy-label) .featured-label.long {
      display: none;
    }
  }
  @container (width < 27rem) {
    .copy-label {
      display: none;
    }
  }
  button.suggested {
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
