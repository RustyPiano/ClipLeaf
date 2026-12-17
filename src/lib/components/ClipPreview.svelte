<script lang="ts">
  import { contextualActions, canShowQr } from '$lib/actions';
  import { CODE_PREVIEW_CLASS } from '$lib/constants';
  import { onDestroy, untrack } from 'svelte';
  import type { ClipItem, ClipDetail, RemoteFilesProgress } from '$lib/types';
  import type { PreviewTip } from '$lib/utils/quickbar-tips.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails, isRemoteFileClip } from '$lib/stores/clip-details.svelte';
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
    Eraser,
    Loader2,
    MapPinOff,
    Pencil,
    Star,
    Trash2,
    WrapText,
  } from 'lucide-svelte';

  const AUTO_LOAD_IMAGE_BYTES = 4 * 1024 * 1024;
  const MAX_EDITABLE_TEXT_BYTES = 1024 * 1024;
  let {
    item,
    onFilterSource,
    multiCount,
    mergeCount,
    previewTransfer,
    onUseSelection,
    narrow,
    onBack,
    activeTip,
    onTip,
    onLearn,
  }: {
    item: ClipItem | undefined;
    onFilterSource: (app: string) => void;
    multiCount: number;
    mergeCount: number;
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
    const action = clipboardStore.autoPaste ? t.mergePaste : t.mergeCopy;
    if (!mergeCount) return action;
    return i18n.format(labels.merge, { action, n: mergeCount });
  });
  let detail = $state.raw<ClipDetail | null>(null);
  let loading = $state(false);
  let slowLoad = $state(false);
  let body: HTMLDivElement | undefined = $state();
  let imageDimensions = $state<{ width: number; height: number } | null>(null);
  let savingContent = $state(false);
  let copied = $state<string | number | null>(null);
  let showQrCode = $state(false);
  let decodedQrCode = $state.raw<{ id: string; text: string } | null>(null);
  let copyTimer: ReturnType<typeof setTimeout>;
  let autoLoadTimer: ReturnType<typeof setTimeout>;
  let detailRequest: Promise<ClipDetail | null> | undefined;

  onDestroy(() => {
    detailRequest = undefined;
    clearTimeout(copyTimer);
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
  const fileMessage = $derived(remote && item ? clipDetails.message(item) : '');
  const editingContent = $derived(!multi && !!itemId && itemId === clipboardStore.editingClipId);
  const fileMissing = $derived(itemId !== null && clipDetails.fileMissing(itemId));
  const canUseSelection = $derived.by(() => {
    if (multiCount > 1) return mergeCount > 0;
    if (multiCount === 1) {
      const id = selectionStore.selectedIds.values().next().value;
      return !!id && !clipDetails.fileMissing(id);
    }
    return !fileMissing;
  });

  $effect(() => {
    const id = itemId;
    const type = itemType;
    const bytes = itemBytes;
    void itemTimestamp;
    void ready;
    detailRequest = undefined;
    imageDimensions = null;
    copied = null;
    showQrCode = false;
    const cached = id ? (clipDetails.getCachedFullClip(id) ?? null) : null;
    detail = cached;
    loading = false;
    if (body) body.scrollTop = 0;
    if (!id || !type || cached) return;

    const shouldAutoLoad =
      remote ||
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
  const contextual = $derived(
    !multi && item && ready && !editingContent
      ? contextualActions(item, full, onLearn)[0]
      : undefined
  );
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
    item?.label ||
      (item?.contentType === 'image'
        ? t.image
        : item?.contentType === 'files'
          ? t.files
          : color
            ? t.colorPreview
            : isUrl
              ? t.filterLink
              : t.text)
  );

  const canEdit = $derived(
    item?.contentType === 'text' && !full?.truncated && item.contentBytes <= MAX_EDITABLE_TEXT_BYTES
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
    if (item.contentBytes > MAX_EDITABLE_TEXT_BYTES || full?.truncated) {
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
        {#if slowLoad}
          <Loader2
            class="h-3.5 w-3.5 flex-none animate-spin text-muted-foreground"
            aria-label={t.loading}
          />
        {/if}
      </div>
      {#if !multi && !editingContent}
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
          {#if item.contentType === 'text'}
            <button
              type="button"
              class="preview-icon-btn"
              title={canEdit ? t.editContent : t.cannotEditTruncated}
              aria-label={t.editContent}
              disabled={!canEdit}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => void startEditContent()}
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
        </div>
      {/if}
    </header>

    <div bind:this={body} class="min-h-0 flex-1 overflow-auto p-4" aria-busy={loading}>
      {#if editingContent}
        <ClipEditor
          itemId={item.id}
          suggested={activeTip === 'edit'}
          bind:savingContent
          onSaved={showSavedContent}
          {onLearn}
        />
      {:else if showQrCode && canShowQrCode}
        <QrCodePreview {text} />
      {:else if item.contentType === 'image'}
        <ImagePreview
          {item}
          {full}
          {loading}
          {multi}
          copied={copied === 'qr'}
          {imageQrText}
          bind:imageDimensions
          onCopy={(value) => void copyText(value, 'qr')}
        />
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
              : 'font-sans text-[13px] leading-[1.65]'}">{#if match}{text.slice(
              0,
              match.index
            )}<mark class="qb-mark" bind:this={matchElement}>{match[0]}</mark>{text.slice(
              match.index + match[0].length
            )}{:else}{text}{/if}</pre>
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
      <div class="flex-none border-t border-border px-4 py-2 text-xs">
        {#if remote && clipDetails.remote.get(item.id)?.changed}
          <p class="mb-1">{labels.changed}</p>
        {/if}
        {#if fileMessage && !previewTransfer}
          <p role="status" class="mb-1 [overflow-wrap:anywhere]">{fileMessage}</p>
        {/if}
        <ClipMetadata
          {item}
          {full}
          {text}
          {textIsPartial}
          {imageDimensions}
          {multi}
          {onFilterSource}
        />
        {#if contextual?.copy}
          <button
            type="button"
            class="preview-ghost-btn mt-2 gap-1"
            class:suggested={(activeTip === 'clean' && contextual.id === 'cleanLinks') ||
              (activeTip === 'join' && contextual.id === 'joinLines')}
            title={full?.cleanedText ?? undefined}
            disabled={clipActions.isUsing}
            onmousedown={(event) => event.preventDefault()}
            onclick={contextual.copy.run}
          >
            {#if contextual.id === 'cleanLinks'}<Eraser class="h-3.5 w-3.5" />
            {:else if contextual.id === 'withoutLocation'}<MapPinOff class="h-3.5 w-3.5" />
            {:else}<WrapText class="h-3.5 w-3.5" />{/if}
            {contextual.copy.label}
          </button>
        {/if}
      </div>

      <footer
        class="flex flex-none flex-wrap items-center justify-end gap-1.5 border-t border-border px-3 py-2"
      >
        {#if previewTransfer}
          <TransferProgress progress={previewTransfer} />
          <button
            type="button"
            class="preview-ghost-btn"
            onmousedown={(event) => event.preventDefault()}
            onclick={() => previewTransfer && clipDetails.cancel(previewTransfer.id)}
          >
            {t.cancel}
          </button>
        {:else}
          {#if !multi}
            <button
              type="button"
              class="preview-ghost-btn mr-auto gap-1 {clipboardStore.autoPaste && copied === 'item'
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
            class="inline-flex h-7 items-center gap-1.5 rounded-md bg-primary px-2.5 text-xs font-medium text-primary-foreground hover:opacity-90 disabled:opacity-45"
            disabled={clipActions.isUsing || !canUseSelection}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => onUseSelection()}
          >
            {multi
              ? selectionAction
              : remote && clipDetails.resumable(item.id)
                ? labels.resume
                : clipboardStore.autoPaste
                  ? t.paste
                  : t.copy}
            <span class="text-[10px] opacity-65">{shortcutLabel('Enter')}</span>
          </button>
        {/if}
      </footer>
    {/if}
  </fieldset>
{/if}

<style>
  fieldset:disabled :global(button) {
    pointer-events: none;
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
