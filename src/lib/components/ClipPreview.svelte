<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { ClipItem, ClipDetail } from '$lib/types';
  import type { PreviewTip } from '$lib/utils/quickbar-tips.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { previewLabels } from '$lib/i18n/preview';
  import { getNow } from '$lib/utils/now.svelte';
  import { isMac } from '$lib/utils/platform';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { SEARCH_INPUT_ID } from '$lib/constants';
  import {
    decodeClipText,
    decodeFilePaths,
    fileBasename,
    fileDirname,
    formatBytes,
    formatClipTime,
    firstTextMatch,
    isSingleUrl,
    looksLikeCode,
    looksLikeDirectory,
    parseColorValue,
  } from '$lib/utils/clip-items';
  import Button from './ui/Button.svelte';
  import { encode as encodeQrCode } from 'uqr';
  import {
    ArrowLeft,
    Check,
    Copy,
    Eraser,
    ExternalLink,
    File as FileIcon,
    Flag,
    Folder,
    FolderOpen,
    Loader2,
    MapPinOff,
    Pencil,
    QrCode,
    Star,
    Trash2,
    Undo2,
    WrapText,
    X,
  } from 'lucide-svelte';

  const AUTO_LOAD_IMAGE_BYTES = 4 * 1024 * 1024;
  const MAX_EDITABLE_TEXT_BYTES = 1024 * 1024;
  const MAX_QR_CODE_BYTES = 2000;
  const ISSUES_URL = 'https://github.com/RustyPiano/ClipLeaf/issues/new';

  let {
    item,
    missingFiles,
    onFilterSource,
    multiCount,
    mergeCount,
    onUseSelection,
    narrow,
    onBack,
    activeTip,
    onTip,
    onLearn,
  }: {
    item: ClipItem | undefined;
    missingFiles: ReadonlySet<number>;
    onFilterSource: (app: string) => void;
    multiCount: number;
    mergeCount: number;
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
    const request = clipboardStore.fetchFullClip(id).then((loaded) => {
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
  const editingContent = $derived(!multi && !!itemId && itemId === clipboardStore.editingClipId);
  const contentDraft = $derived(itemId ? (clipboardStore.contentDrafts[itemId] ?? '') : '');
  const fileMissing = $derived(itemId !== null && clipboardStore.fileMissing(itemId));
  const canUseSelection = $derived.by(() => {
    if (multiCount > 1) return mergeCount > 0;
    if (multiCount === 1) {
      const id = selectionStore.selectedIds.values().next().value;
      return !!id && !clipboardStore.fileMissing(id);
    }
    return !fileMissing;
  });

  $effect(() => {
    const id = itemId;
    const type = itemType;
    const bytes = itemBytes;
    void itemTimestamp;
    detailRequest = undefined;
    imageDimensions = null;
    copied = null;
    showQrCode = false;
    const cached = id ? (clipboardStore.getCachedFullClip(id) ?? null) : null;
    detail = cached;
    loading = false;
    if (body) body.scrollTop = 0;
    if (!id || !type || cached) return;

    const shouldAutoLoad =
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
  const query = $derived(clipboardStore.activeSearchQuery);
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
  const canJoinLines = $derived(
    item?.contentType === 'text' &&
      (textIsPartial || /\S[ \t]*(?:\r\n|[\r\n\u2028])[ \t]*\S/.test(text))
  );
  const filePaths = $derived(
    item?.contentType === 'files' ? (full?.filePaths ?? decodeFilePaths(item)) : []
  );
  const imageUrl = $derived(full?.imageUrl || item?.content || '');
  const color = $derived(item?.contentType === 'text' ? parseColorValue(text) : null);
  const isUrl = $derived(item?.contentType === 'text' && isSingleUrl(text));
  const isCode = $derived(item?.contentType === 'text' && !color && looksLikeCode(text));
  const appIcon = $derived(item?.sourceApp ? appIconStore.get(item.sourceApp) : null);
  const canShowQrCode = $derived(
    !multi &&
      isUrl &&
      !textIsPartial &&
      !editingContent &&
      new TextEncoder().encode(text.trim()).length <= MAX_QR_CODE_BYTES
  );
  const qrCode = $derived.by(() => {
    if (!showQrCode || !canShowQrCode) return null;
    const { data, size } = encodeQrCode(text.trim(), { ecc: 'M', border: 3 });
    let path = '';
    data.forEach((row, y) =>
      row.forEach((dark, x) => {
        if (dark) path += `M${x} ${y}h1v1h-1z`;
      })
    );
    return { size, path };
  });
  const imageQrText = $derived(
    decodedQrCode && decodedQrCode.id === item?.id ? decodedQrCode.text : null
  );
  const imageQrIsUrl = $derived(imageQrText !== null && isSingleUrl(imageQrText));
  const hasExtraActions = $derived(
    !multi &&
      !editingContent &&
      (canJoinLines || !!full?.cleanedText || !!full?.originalText || !!full?.hasPhotos)
  );

  const tip = $derived.by((): PreviewTip | null => {
    if (multi || clipboardStore.interactionPending) return null;
    if (editingContent) return 'edit';
    if (full?.cleanedText) return 'clean';
    if (canShowQrCode && !showQrCode) return 'qr';
    if (canJoinLines && !textIsPartial) return 'join';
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
      const decoded = await clipboardStore.decodeQrCode(id);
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

  const formattedDate = $derived(
    item
      ? new Date(item.timestamp * 1000).toLocaleString(i18n.locale, {
          dateStyle: 'medium',
          timeStyle: 'medium',
        })
      : ''
  );

  const shortDate = $derived(
    formatClipTime(itemTimestamp * 1000, getNow(), i18n.locale, {
      justNow: t.justNow,
      minutesAgo: (n) => i18n.format(t.minutesAgo, { n }),
      yesterday: t.yesterday,
    })
  );
  const lineCount = $derived(text ? text.split(/\r\n|[\r\n\u2028\u2029]/).length : 0);
  const charCount = $derived([...text].length);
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

  function cancelEditContent() {
    if (item) clipboardStore.clearContentDraft(item.id);
    clipboardStore.editingClipId = null;
    document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
  }

  async function useDraftOnce() {
    if (!item || savingContent || !contentDraft.trim()) return;
    const id = item.id;
    savingContent = true;
    try {
      if (await clipboardStore.useDraft(contentDraft)) {
        onLearn('edit');
        clipboardStore.clearContentDraft(id);
        if (clipboardStore.editingClipId === id) clipboardStore.editingClipId = null;
      }
    } finally {
      savingContent = false;
    }
  }

  async function saveContent() {
    if (!item || savingContent || !contentDraft.trim()) return;
    savingContent = true;
    const targetId = item.id;
    const nextContent = contentDraft;
    try {
      await clipboardStore.updateClipContent(targetId, nextContent);
      clipboardStore.clearContentDraft(targetId);
      if (clipboardStore.editingClipId === targetId) {
        clipboardStore.editingClipId = null;
      }
      if (item?.id === targetId) {
        detail = {
          id: targetId,
          contentType: 'text',
          text: nextContent,
          filePaths: [],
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
      document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      savingContent = false;
    }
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
    if (await clipboardStore.copyToClipboard(item)) markCopied(id, 'item');
  }

  async function copyTransformed(action: 'joinLines' | 'cleanLinks') {
    if (item && (await clipboardStore.copyToClipboard(item, action))) {
      onLearn(action === 'joinLines' ? 'join' : 'clean');
    }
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
    if (id && (await clipboardStore.copyPlainText(value))) markCopied(id, key);
  }

  function reportCleaningIssue(cleaned: ClipDetail) {
    const host = cleaned.reportSites.join(', ');
    const body = [
      t.reportCleaningHint,
      '',
      `**${t.reportSite}**: ${host || '-'}`,
      `**${t.reportRemoved}**: ${cleaned.reportParams.join(', ') || '-'}`,
    ].join('\n');
    const title = host ? i18n.format(t.reportCleaningTitle, { host }) : t.reportCleaningIssue;
    void clipboardStore.openUrl(
      `${ISSUES_URL}?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`
    );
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
          {#if canShowQrCode}
            <button
              type="button"
              class="preview-icon-btn {showQrCode ? 'is-active' : ''}"
              class:suggested={activeTip === 'qr'}
              title={showQrCode ? t.hideQrCode : t.showQrCode}
              aria-label={showQrCode ? t.hideQrCode : t.showQrCode}
              aria-pressed={showQrCode}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => {
                if (showQrCode) showQrCode = false;
                else void showQr();
              }}
            >
              <QrCode class="h-3.5 w-3.5" />
            </button>
          {/if}
          {#if item.isLink}
            <button
              type="button"
              class="preview-icon-btn"
              title={t.openLink}
              aria-label={t.openLink}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => void clipboardStore.openClipUrl(item.id)}
            >
              <ExternalLink class="h-3.5 w-3.5" />
            </button>
          {/if}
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
        <div data-row-editor class="flex h-full flex-col gap-2">
          <textarea
            aria-label={t.editContent}
            class="min-h-[180px] flex-1 resize-none rounded-md border border-input bg-background p-3 font-mono text-xs leading-relaxed text-foreground focus-visible:outline-none"
            value={contentDraft}
            disabled={savingContent}
            oninput={(event) => {
              if (item) clipboardStore.setContentDraft(item.id, event.currentTarget.value);
            }}
            {@attach (el) => el.focus()}
            onkeydown={(event) => {
              if (event.isComposing || event.keyCode === 229) return;
              if (event.key === 'Escape') {
                event.preventDefault();
                cancelEditContent();
              } else if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
                event.preventDefault();
                void saveContent();
              }
            }}></textarea>
          <div class="flex flex-wrap justify-end gap-1.5">
            <Button variant="ghost" size="sm" disabled={savingContent} onclick={cancelEditContent}>
              <X class="mr-1 h-3.5 w-3.5" />{t.cancel}
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={savingContent || !contentDraft.trim()}
              onclick={() => void saveContent()}
            >
              <Check class="mr-1 h-3.5 w-3.5" />{t.save}
            </Button>
            <Button
              size="sm"
              class={activeTip === 'edit'
                ? 'ring-2 ring-primary/25 ring-offset-2 ring-offset-card'
                : ''}
              disabled={savingContent || !contentDraft.trim()}
              onclick={() => void useDraftOnce()}
            >
              {clipboardStore.autoPaste ? t.pasteOnce : t.copyOnce}
            </Button>
          </div>
        </div>
      {:else if qrCode}
        <div class="flex h-full items-center justify-center">
          <svg
            viewBox="0 0 {qrCode.size} {qrCode.size}"
            class="h-44 w-44 flex-none rounded-lg border border-border"
            shape-rendering="crispEdges"
            role="img"
            aria-label={t.qrCode}
          >
            <rect width={qrCode.size} height={qrCode.size} fill="#fff" />
            <path d={qrCode.path} fill="#000" />
          </svg>
        </div>
      {:else if item.contentType === 'image'}
        <div
          class="img-checkerboard flex min-h-24 items-center justify-center overflow-hidden rounded-lg border border-border p-2"
          style:height={imageQrText || (!loading && !full) || full?.truncated
            ? 'calc(100% - 4.5rem)'
            : '100%'}
        >
          <img
            src={imageUrl}
            alt={item.label || t.image}
            class="max-h-full max-w-full rounded object-contain"
            onload={(event) => {
              const img = event.currentTarget as HTMLImageElement;
              if (img.naturalWidth && img.naturalHeight) {
                imageDimensions = { width: img.naturalWidth, height: img.naturalHeight };
              }
            }}
          />
        </div>
        {#if imageQrText}
          <div
            role="group"
            aria-label={t.qrCodeContent}
            class="mt-2 flex items-center gap-2 rounded-lg border border-border py-1 pr-1 pl-2.5"
          >
            <QrCode class="h-3.5 w-3.5 flex-none text-muted-foreground" aria-hidden="true" />
            <span
              class="min-w-0 flex-1 cursor-text truncate text-[12px] select-text {imageQrIsUrl
                ? 'qb-link-text'
                : 'text-foreground'}"
              title={imageQrText}
            >
              {imageQrText}
            </span>
            {#if !multi}
              <button
                type="button"
                class="preview-icon-btn flex-none"
                title={t.copyQrContent}
                aria-label={t.copyQrContent}
                onmousedown={(event) => event.preventDefault()}
                onclick={() => imageQrText && void copyText(imageQrText, 'qr')}
              >
                {#if copied === 'qr'}
                  <Check class="qb-success-text h-3.5 w-3.5" />
                {:else}
                  <Copy class="h-3.5 w-3.5" />
                {/if}
              </button>
              {#if imageQrIsUrl}
                <button
                  type="button"
                  class="preview-icon-btn flex-none"
                  title={t.openLink}
                  aria-label={t.openLink}
                  onmousedown={(event) => event.preventDefault()}
                  onclick={() => imageQrText && void clipboardStore.openUrl(imageQrText)}
                >
                  <ExternalLink class="h-3.5 w-3.5" />
                </button>
              {/if}
            {/if}
          </div>
        {/if}
      {:else if color}
        <div class="flex flex-col gap-4">
          <div class="img-checkerboard h-24 w-full overflow-hidden rounded-lg border border-border">
            <div class="h-full w-full" style:background-color={color.css}></div>
          </div>
          <div class="divide-y divide-border border-y border-border">
            {#each [['HEX', color.hex], ['RGB', color.rgb], ['HSL', color.hsl]] as [label, value] (label)}
              <button
                type="button"
                class="group flex w-full items-center justify-between py-2 text-left enabled:hover:text-foreground"
                disabled={multi}
                onmousedown={(event) => event.preventDefault()}
                onclick={() => void copyText(value, label)}
              >
                <span class="text-[11px] text-muted-foreground">{label}</span>
                <span class="flex items-center gap-2 font-mono text-xs text-foreground">
                  {value}
                  {#if copied === label}
                    <Check class="qb-success-text h-3 w-3" />
                  {:else if !multi}
                    <Copy
                      class="h-3 w-3 text-muted-foreground/40 transition-colors group-hover:text-foreground"
                    />
                  {/if}
                </span>
              </button>
            {/each}
          </div>
        </div>
      {:else if item.contentType === 'files'}
        <ul class="divide-y divide-border">
          {#each filePaths as path, index (`${path}-${index}`)}
            {@const isDir = looksLikeDirectory(path)}
            {@const unavailable = missingFiles.has(index)}
            <li class="group flex items-center gap-2.5 py-2 first:pt-0">
              {#if isDir}
                <Folder class="h-4 w-4 flex-none text-muted-foreground" />
              {:else}
                <FileIcon class="h-4 w-4 flex-none text-muted-foreground" />
              {/if}
              <div class="min-w-0 flex-1 cursor-text select-text">
                <div class="truncate text-[13px] font-medium text-foreground">
                  {fileBasename(path) || path}
                </div>
                {#if unavailable}
                  <span class="text-xs text-destructive" title={path}>{labels.missing}</span>
                {:else if fileDirname(path)}
                  <div class="truncate font-mono text-[11px] text-muted-foreground/80">
                    {fileDirname(path)}
                  </div>
                {/if}
              </div>
              {#if !multi}
                <button
                  type="button"
                  class="preview-icon-btn flex-none opacity-60 group-hover:opacity-100"
                  title={t.copyPath}
                  aria-label={t.copyPath}
                  onmousedown={(event) => event.preventDefault()}
                  onclick={() => void copyFilePath(index)}
                >
                  {#if copied === index}
                    <Check class="qb-success-text h-3.5 w-3.5" />
                  {:else}
                    <Copy class="h-3.5 w-3.5" />
                  {/if}
                </button>
                <button
                  type="button"
                  class="preview-icon-btn flex-none opacity-60 group-hover:opacity-100"
                  title={isMac ? t.revealInFinder : t.revealInFolder}
                  aria-label={isMac ? t.revealInFinder : t.revealInFolder}
                  disabled={unavailable}
                  onmousedown={(event) => event.preventDefault()}
                  onclick={() => void clipboardStore.revealInFolder(path)}
                >
                  <FolderOpen class="h-3.5 w-3.5" />
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <pre
          class="m-0 cursor-text whitespace-pre-wrap [overflow-wrap:anywhere] select-text selection:bg-foreground/15 {isCode
            ? 'font-mono text-[12px] leading-[1.6]'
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
        <dl class="space-y-1 text-muted-foreground">
          <div class="flex min-w-0 items-center justify-between gap-2">
            {#if item.sourceApp}
              <dt class="sr-only">{t.infoSource}</dt>
              <dd class="min-w-0">
                <button
                  type="button"
                  class="flex max-w-full items-center gap-1.5 text-foreground/90 enabled:hover:underline"
                  disabled={multi}
                  title={multi
                    ? item.sourceApp
                    : i18n.format(t.filterSource, { app: item.sourceApp })}
                  aria-label={multi
                    ? item.sourceApp
                    : i18n.format(t.filterSource, { app: item.sourceApp })}
                  onmousedown={(event) => event.preventDefault()}
                  onclick={() => {
                    if (item.sourceApp) onFilterSource(item.sourceApp);
                  }}
                >
                  {#if appIcon}<img
                      src={appIcon}
                      alt=""
                      class="h-3.5 w-3.5 flex-none rounded-[3px]"
                    />{/if}
                  <span class="truncate">{item.sourceApp}</span>
                </button>
              </dd>
            {/if}
            <dt class="sr-only">{t.infoTime}</dt>
            <dd class="flex-none tabular-nums" title={formattedDate}>{shortDate}</dd>
          </div>
          {#if item.contentType === 'text'}
            <div class="flex flex-wrap items-center justify-between gap-x-2 tabular-nums">
              {#if !textIsPartial}
                <dt class="sr-only">{t.infoChars}</dt>
                <dd>
                  {i18n.format(t.characterCount, { n: charCount.toLocaleString(i18n.locale) })} · {i18n.format(
                    t.infoLines,
                    { n: lineCount.toLocaleString(i18n.locale) }
                  )}
                </dd>
              {/if}
              <dt class="sr-only">{t.infoFormat}</dt>
              <dd>
                {item.hasHtml ? t.richTextFormat : t.plainTextFormat}
              </dd>
            </div>
            {#if full?.originalText}
              <div class="flex items-center justify-between gap-2">
                <dt class="flex-none">{t.infoTracking}</dt>
                <dd
                  class="min-w-0 truncate text-right text-foreground/90"
                  title={full.removedTracking.join(', ')}
                >
                  {full.removedTracking.length ? full.removedTracking.join(', ') : t.trackingParams}
                </dd>
              </div>
            {/if}
          {:else if item.contentType === 'image'}
            <div>
              <dt class="sr-only">{t.infoSize}</dt>
              <dd class="tabular-nums">
                {#if full?.imageUrl && imageDimensions}
                  {imageDimensions.width} × {imageDimensions.height} ·
                {/if}
                {formatBytes(item.contentBytes)}
              </dd>
            </div>
          {:else}
            <div>
              <dt class="sr-only">{t.files}</dt>
              <dd class="tabular-nums">
                {i18n.format(t.fileCount, { n: item.fileCount })}
              </dd>
            </div>
          {/if}
        </dl>
        {#if hasExtraActions}
          <div class="mt-2 flex flex-wrap items-center gap-1">
            {#if full?.cleanedText}
              <button
                type="button"
                class="preview-ghost-btn gap-1"
                class:suggested={activeTip === 'clean'}
                title={full.cleanedText}
                disabled={clipboardStore.isUsing}
                onmousedown={(event) => event.preventDefault()}
                onclick={() => void copyTransformed('cleanLinks')}
              >
                <Eraser class="h-3.5 w-3.5" />{isSingleUrl(full.cleanedText)
                  ? t.copyCleanedLinks
                  : t.copyCleanedText}
              </button>
            {/if}
            {#if full?.originalText}
              {@const cleaned = full}
              <button
                type="button"
                class="preview-ghost-btn gap-1"
                title={full.originalText}
                disabled={clipboardStore.isUsing}
                onmousedown={(event) => event.preventDefault()}
                onclick={() => void clipboardStore.copyToClipboard(item, 'original')}
              >
                <Undo2 class="h-3.5 w-3.5" />{isSingleUrl(full.originalText)
                  ? t.copyOriginalLink
                  : t.copyOriginalText}
              </button>
              <button
                type="button"
                class="preview-icon-btn"
                title={t.reportCleaningIssue}
                aria-label={t.reportCleaningIssue}
                onmousedown={(event) => event.preventDefault()}
                onclick={() => reportCleaningIssue(cleaned)}
              >
                <Flag class="h-3.5 w-3.5" />
              </button>
            {/if}
            {#if canJoinLines}
              <button
                type="button"
                class="preview-ghost-btn gap-1"
                class:suggested={activeTip === 'join'}
                disabled={clipboardStore.isUsing}
                onmousedown={(event) => event.preventDefault()}
                onclick={() => void copyTransformed('joinLines')}
              >
                <WrapText class="h-3.5 w-3.5" />{t.copyJoinedLines}
              </button>
            {/if}
            {#if full?.hasPhotos}
              <button
                type="button"
                class="preview-ghost-btn gap-1"
                disabled={clipboardStore.isUsing || fileMissing}
                onmousedown={(event) => event.preventDefault()}
                onclick={() => void clipboardStore.copyToClipboard(item, 'withoutLocation')}
              >
                <MapPinOff class="h-3.5 w-3.5" />{t.copyWithoutLocation}
              </button>
            {/if}
          </div>
        {/if}
      </div>

      <footer
        class="flex flex-none flex-wrap items-center justify-end gap-1.5 border-t border-border px-3 py-2"
      >
        {#if !multi}
          <div class="mr-auto flex items-center gap-1">
            <button
              type="button"
              class="preview-ghost-btn gap-1 {clipboardStore.autoPaste && copied === 'item'
                ? 'qb-success-text'
                : ''}"
              disabled={clipboardStore.isUsing || fileMissing}
              onmousedown={(event) => event.preventDefault()}
              onclick={() =>
                clipboardStore.autoPaste
                  ? void handleCopy()
                  : void clipboardStore.useClip(item, 'opposite')}
            >
              {#if clipboardStore.autoPaste && copied === 'item'}
                <Check class="h-3.5 w-3.5" />
                {t.copied}
              {:else}
                {clipboardStore.autoPaste ? t.copy : t.paste}
              {/if}
            </button>
            {#if item.hasHtml}
              <button
                type="button"
                class="preview-ghost-btn"
                disabled={clipboardStore.isUsing}
                onmousedown={(event) => event.preventDefault()}
                onclick={() =>
                  void clipboardStore.useClip(item, 'default', {
                    plain: !clipboardStore.takesPlainText,
                  })}
              >
                {clipboardStore.alternateFormatLabel}
              </button>
            {/if}
          </div>
        {/if}
        <button
          type="button"
          class="inline-flex h-7 items-center gap-1.5 rounded-md bg-primary px-2.5 text-xs font-medium text-primary-foreground hover:opacity-90 disabled:opacity-45"
          disabled={clipboardStore.isUsing || !canUseSelection}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => onUseSelection()}
        >
          {multi ? selectionAction : clipboardStore.autoPaste ? t.paste : t.copy}
          <span class="text-[10px] opacity-65">{shortcutLabel('Enter')}</span>
        </button>
      </footer>
    {/if}
  </fieldset>
{/if}

<style>
  fieldset:disabled button {
    pointer-events: none;
  }
  button.suggested {
    color: var(--primary);
    background: var(--qb-selection);
  }
  .preview-icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.625rem;
    height: 1.625rem;
    border-radius: 5px;
    color: var(--muted-foreground);
  }
  .preview-icon-btn:hover:not(:disabled) {
    background: var(--qb-hover);
    color: var(--foreground);
  }
  .preview-icon-btn:disabled {
    opacity: 0.35;
    pointer-events: none;
  }
  .preview-icon-btn.is-active {
    background: var(--qb-hover);
    color: var(--foreground);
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
