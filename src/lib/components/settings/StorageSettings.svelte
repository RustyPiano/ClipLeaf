<script lang="ts" module>
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import type { EcoPasteSource, EcoPasteProgress, EcoPasteResult } from '$lib/types';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { userError } from '$lib/utils/user-error';
  import type { CleanupSelection, ImageCleanup } from '$lib/types';

  let cleaningImages = $state(false);
  let ecoSource = $state.raw<EcoPasteSource | null>(null);
  let ecoProgress = $state.raw<EcoPasteProgress | null>(null);
  let ecoResult = $state.raw<EcoPasteResult | null>(null);
  let ecoError = $state<'ecoReadFailed' | 'ecoFailed' | 'ecoUnsupported' | 'ecoMissing' | null>(
    null
  );
  let stopping = $state(false);
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { expand } from '$lib/motion';
  import Button from '$lib/components/ui/Button.svelte';
  import Radio from '$lib/components/ui/Radio.svelte';
  import Swap from '$lib/components/ui/Swap.svelte';
  import SwapLabel from '$lib/components/ui/SwapLabel.svelte';
  import WebLink from './WebLink.svelte';
  import {
    AlertCircle,
    Check,
    Download,
    FolderOpen,
    ImageOff,
    Loader2,
    Trash2,
    Upload,
  } from 'lucide-svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { clipImageUrl } from '$lib/utils/clip-image';
  import { i18n } from '$lib/i18n';
  import { settingsText } from '$lib/i18n/settings';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { formatBytes } from '$lib/utils/format-bytes';
  import { websiteUrl } from '$lib/utils/website';
  import { RequestSequencer } from '$lib/utils/request-sequencer';
  import type {
    HighlightSetting,
    BackupFile,
    ExportResult,
    ImportResult,
    StorageUsage,
  } from '$lib/types';

  let {
    highlight,
    currentDataPath,
    loadingDataPath,
    dataPathError,
    loadDataPath,
    changingDataPath,
    changeDataLocation,
  }: {
    highlight: HighlightSetting;
    currentDataPath: string;
    loadingDataPath: boolean;
    dataPathError: string;
    loadDataPath: () => void;
    changingDataPath: boolean;
    changeDataLocation: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);

  const optionRequests = new RequestSequencer();
  const usageRequests = new RequestSequencer();
  const ecoRequests = new RequestSequencer();
  let usageError = $state('');
  let usage = $state<StorageUsage | null>(null);
  let backups = $state.raw<BackupFile[]>([]);
  let runningTask = $state(false);
  let checkingEco = false;
  const importing = $derived(ecoProgress !== null);
  const ecoAction = $derived(importing ? labels.ecoStop : ecoSource ? labels.ecoImport : t.recheck);
  const busy = $derived(runningTask || importing);
  const number = $derived(new Intl.NumberFormat(i18n.locale));
  const ecoMeasure = $derived.by(() => {
    const count = number.format(ecoSource?.total ?? 99999);
    return (
      labels.ecoStopped +
      labels.ecoDone(count) +
      labels.ecoExisting(count) +
      labels.ecoUnreadable(count)
    );
  });
  const ecoDescription = $derived.by(() => {
    if (!ecoSource) return '';
    const { total, recent, limited, incomplete } = ecoSource;
    const found = !limited
      ? labels.ecoFound(number.format(total))
      : recent
        ? labels.ecoLimited(number.format(recent))
        : labels.ecoFull;
    return incomplete ? found.replace(/[.。]$/, '') + labels.ecoIncomplete : found;
  });
  const ecoStatus = $derived.by(() => {
    if (ecoError) return labels[ecoError];
    if (ecoProgress)
      return labels.ecoProgress(
        number.format(ecoProgress.completed),
        number.format(ecoProgress.total)
      );
    if (!ecoResult) return ecoDescription;
    const { stopped, imported, existing, unreadable } = ecoResult;
    return (
      (stopped ? labels.ecoStopped : '') +
      labels.ecoDone(number.format(imported)) +
      (existing ? labels.ecoExisting(number.format(existing)) : '') +
      (unreadable ? labels.ecoUnreadable(number.format(unreadable)) : '')
    );
  });
  const ecoReasons = $derived.by(() => {
    if (!ecoResult || ecoError || ecoProgress) return [];
    const { secrets, ignored, expired, full } = ecoResult;
    return [
      secrets ? labels.ecoSecrets(number.format(secrets)) : '',
      ignored ? labels.ecoIgnored(number.format(ignored)) : '',
      expired ? labels.ecoExpired(number.format(expired)) : '',
      full ? labels.ecoOverLimit(number.format(full)) : '',
    ].filter(Boolean);
  });

  onMount(() => {
    if (!importing && !ecoResult) void findEcoPaste();
    return () => {
      ecoRequests.next();
    };
  });

  async function findEcoPaste() {
    if (checkingEco) return;
    const request = ecoRequests.next();
    checkingEco = true;
    let source: EcoPasteSource | null = null;
    let error: typeof ecoError = null;
    try {
      source = await invoke<EcoPasteSource | null>('find_ecopaste');
    } catch (err) {
      error = String(err).includes('Unsupported EcoPaste') ? 'ecoUnsupported' : 'ecoReadFailed';
    }
    if (!ecoRequests.isCurrent(request)) return;
    ecoError = error ?? (!source && ecoError ? 'ecoMissing' : null);
    ecoSource = source;
    ecoResult = null;
    checkingEco = false;
  }

  async function importEcoPaste() {
    if (!ecoSource) return findEcoPaste();
    if (busy || cleaningImages) return;
    ecoProgress = { completed: 0, total: ecoSource.total };
    ecoResult = null;
    ecoError = null;
    let unlisten;
    try {
      unlisten = await listen<EcoPasteProgress>('ecopaste-import-progress', ({ payload }) => {
        if (ecoProgress) ecoProgress = payload;
      });
      if (stopping) {
        ecoResult = {
          imported: 0,
          existing: 0,
          unreadable: 0,
          secrets: 0,
          ignored: 0,
          expired: 0,
          full: 0,
          stopped: true,
        };
        return;
      }
      ecoResult = await invoke<EcoPasteResult>('import_ecopaste');
    } catch (err) {
      ecoError = String(err).includes('Unsupported EcoPaste') ? 'ecoUnsupported' : 'ecoFailed';
    } finally {
      unlisten?.();
      ecoProgress = null;
      stopping = false;
    }
  }

  async function stopEcoPaste() {
    stopping = true;
    try {
      await invoke('stop_ecopaste_import');
    } catch (err) {
      stopping = false;
      toastStore.add(userError(err), 'error');
    }
  }

  let cleanupError = $state('');
  let cleanupResult = $state.raw<ImageCleanup | null>(null);

  let cleanupOpen = $state(false);
  let loadingOptions = $state(false);
  let cleanupOptions = $state.raw<ImageCleanup[] | null>(null);
  let selectedDays = $state<number | null>(null);
  let previews = $state.raw<CleanupSelection[]>([]);
  let loadedDays = $state<number | null>(null);
  const rangeReady = $derived(selectedDays !== null && selectedDays === loadedDays);
  const keep = new SvelteSet<string>();
  const selectedImages = $derived(previews.filter((image) => !keep.has(image.id)));
  const selectedBytes = $derived(selectedImages.reduce((total, image) => total + image.bytes, 0));

  const categories = $derived(
    usage
      ? [
          { label: labels.imagesUsage, bytes: usage.imageBytes, color: 'bg-[var(--usage-images)]' },
          {
            label: labels.receivedUsage,
            bytes: usage.receivedBytes,
            color: 'bg-[var(--usage-received)]',
          },
          {
            label: labels.exportUsage,
            bytes: usage.exportBytes,
            color: 'bg-[var(--usage-export)]',
          },
          {
            label: labels.otherUsage,
            bytes: usage.databaseBytes - usage.imageBytes,
            color: 'bg-[var(--usage-other)]',
          },
        ]
      : []
  );
  const previewStep = $derived(
    previews.length ? 'images' : rangeReady ? 'none' : selectedDays !== null ? 'loading' : 'empty'
  );
  const totalBytes = $derived(categories.reduce((sum, item) => sum + item.bytes, 0));
  const hasCleanableImages = $derived(!!cleanupOptions?.some((opt) => opt.images > 0));

  $effect(() => {
    if (!cleaningImages && !importing) void refresh();
  });

  export async function refresh() {
    const request = usageRequests.next();
    usageError = '';
    try {
      const result = await Promise.all([
        invoke<StorageUsage>('get_storage_usage'),
        invoke<BackupFile[]>('list_old_backups'),
      ]);
      if (usageRequests.isCurrent(request)) [usage, backups] = result;
    } catch (err) {
      if (!usageRequests.isCurrent(request)) return;
      usageError = userError(err);
    }
  }

  async function run(task: () => Promise<void>, failure: keyof typeof t) {
    if (busy || cleaningImages) return;
    runningTask = true;
    try {
      await task();
    } catch (err) {
      toastStore.add(userError(err, failure), 'error');
    } finally {
      runningTask = false;
      await refresh();
    }
  }

  async function openImageCleanup() {
    if (busy || cleaningImages) return;
    cleanupOpen = true;
    cleanupResult = null;
    cleanupError = '';
    selectedDays = null;
    loadedDays = null;
    previews = [];
    keep.clear();
    cleanupOptions = null;
    loadingOptions = true;
    const request = optionRequests.next();
    try {
      const options = await invoke<ImageCleanup[]>('image_cleanup_options');
      if (!optionRequests.isCurrent(request)) return;
      cleanupOptions = options;
    } catch (err) {
      if (!optionRequests.isCurrent(request)) return;
      cleanupError = userError(err, 'operationFailed');
    } finally {
      if (optionRequests.isCurrent(request)) loadingOptions = false;
    }
  }

  function closeImageCleanup() {
    if (cleaningImages) return;
    optionRequests.next();
    cleanupOpen = false;
    loadingOptions = false;
    cleanupError = '';
    selectedDays = null;
  }

  export function cancelCleanup() {
    if (!cleanupOpen || cleaningImages) return false;
    closeImageCleanup();
    return true;
  }

  async function selectRange(olderThanDays: number) {
    const request = optionRequests.next();
    selectedDays = olderThanDays;
    loadedDays = null;
    cleanupError = '';
    try {
      const rows = await invoke<CleanupSelection[]>('image_cleanup_previews', { olderThanDays });
      if (!optionRequests.isCurrent(request)) return;
      previews = rows;
      loadedDays = olderThanDays;
    } catch (error) {
      if (!optionRequests.isCurrent(request)) return;
      selectedDays = null;
      cleanupError = userError(error, 'operationFailed');
    }
  }

  function confirmCleanImages() {
    if (!rangeReady || !selectedImages.length || busy || cleaningImages) return;
    cleanupError = '';
    const olderThanDays = selectedDays;
    const selected = selectedImages;
    cleaningImages = true;
    toastStore.add(
      labels.undoCleanup(selected.length),
      'info',
      () => {
        cleaningImages = false;
      },
      async () => {
        try {
          cleanupResult = await invoke<ImageCleanup>('clean_images', { olderThanDays, selected });
          cleanupOpen = false;
        } catch (error) {
          cleanupError = userError(error, 'clearFailed');
          toastStore.add(cleanupError, 'error');
        } finally {
          cleaningImages = false;
        }
      }
    );
  }

  function optionLabel(olderThanDays: number) {
    return olderThanDays === 0 ? labels.cleanImagesAll : labels.cleanImagesOlderThan(olderThanDays);
  }

  async function openDataFolder() {
    try {
      await invoke('open_folder', { path: currentDataPath });
    } catch (err) {
      toastStore.add(userError(err, 'openFolderFailed'), 'error');
    }
  }

  function exportFavorites() {
    return run(async () => {
      const path = await invoke<string | null>('choose_settings_path', { purpose: 'export' });
      if (!path) return;
      const { exported, skipped } = await invoke<ExportResult>('export_favorites', { path });
      toastStore.add(
        i18n.format(skipped ? t.partialExport : t.exportedFavorites, { n: exported, skipped }),
        'success'
      );
    }, 'exportFavoritesFailed');
  }

  function importFavorites() {
    return run(async () => {
      const path = await invoke<string | null>('choose_settings_path', { purpose: 'import' });
      if (typeof path !== 'string') return;
      const result = await invoke<ImportResult>('import_favorites', {
        path,
      });
      toastStore.add(
        i18n.format(t.importedFavorites, { n: result.imported, skipped: result.skipped }),
        'success'
      );
    }, 'importFavoritesFailed');
  }

  function deleteBackups() {
    return run(async () => {
      const confirmed = await confirmStore.ask({
        title: t.deleteOldBackups,
        message: t.confirmDeleteOldBackups,
        confirmLabel: t.delete,
        destructive: true,
      });
      if (!confirmed) return;
      await invoke('delete_old_backups');
      toastStore.add(t.oldBackupsDeleted, 'success');
    }, 'deleteOldBackupsFailed');
  }

  function clearHistory() {
    return run(async () => {
      await clipboardStore.clearNonPinned();
      closeImageCleanup();
      cleanupResult = null;
    }, 'clearFailed');
  }
</script>

<div class="settings-sections">
  <section class="space-y-2">
    <h3 {@attach highlight(t.storageUsage)} class="text-muted-foreground">{t.storageUsage}</h3>
    <div class="settings-rows divide-y divide-border">
      <div class="space-y-3">
        {#if usageError}
          <div class="flex min-h-24 items-center justify-between gap-2" role="alert">
            <span class="break-words text-xs text-destructive">{usageError}</span>
            <Button variant="outline" size="sm" onclick={refresh}>{t.recheck}</Button>
          </div>
        {:else if usage}
          <div class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
            <div class="flex items-baseline gap-2">
              <span class="text-xl font-semibold tracking-tight tabular-nums text-foreground">
                {formatBytes(totalBytes)}
              </span>
              <span class="text-xs text-muted-foreground">{labels.totalUsage}</span>
            </div>
            <p class="text-xs tabular-nums text-muted-foreground">
              {i18n.format(t.usageSummary, {
                count: usage.total,
                pinned: usage.pinned,
                images: usage.images,
              })}
            </p>
          </div>
          <div class="flex h-2 w-full overflow-hidden rounded-full bg-muted" aria-hidden="true">
            {#each categories as item (item.label)}
              {#if item.bytes > 0}
                <div
                  class={['h-full', item.color]}
                  style:width="{(item.bytes / totalBytes) * 100}%"
                ></div>
              {/if}
            {/each}
          </div>
          <div class="flex flex-wrap items-center gap-x-5 gap-y-1 text-xs">
            {#each categories as item (item.label)}
              <span class="inline-flex items-center gap-1.5 text-muted-foreground">
                <span class={['h-2 w-2 shrink-0 rounded-full', item.color]} aria-hidden="true"
                ></span>
                <span>{item.label}</span>
                <span class="font-medium tabular-nums text-foreground">
                  {formatBytes(item.bytes)}
                </span>
              </span>
            {/each}
          </div>
        {:else}
          <div
            class="qb-wait flex min-h-24 items-center gap-2 py-1 text-xs text-muted-foreground"
            role="status"
          >
            <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
            <span>{t.loading}</span>
          </div>
        {/if}
      </div>

      <div {@attach highlight(labels.cleanImages)}>
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="min-w-0 flex-1 space-y-0.5">
            <span class="block text-sm font-medium leading-snug text-foreground">
              {labels.cleanImages}
            </span>
            <p class="text-xs leading-relaxed text-muted-foreground">{labels.cleanImagesDesc}</p>
          </div>
          <div
            class={[
              'shrink-0 transition-[opacity,visibility]',
              cleanupOpen && !loadingOptions && 'invisible opacity-0',
            ]}
          >
            <Button
              variant="outline"
              size="sm"
              class="gap-1.5 rounded-lg"
              disabled={busy || cleaningImages || cleanupOpen}
              onclick={openImageCleanup}
            >
              <SwapLabel value={loadingOptions}>
                {#if loadingOptions}
                  <Loader2 class="h-3.5 w-3.5 animate-spin" aria-label={t.loading} />
                {:else}
                  <ImageOff class="h-3.5 w-3.5" aria-hidden="true" />
                {/if}
              </SwapLabel>
              {labels.cleanImagesAction}
            </Button>
          </div>
        </div>

        {#if cleanupError && !cleanupOpen}
          <p transition:expand class="text-xs text-destructive" role="alert">{cleanupError}</p>
        {/if}
        {#if cleanupResult && !cleanupOpen}
          <div
            transition:expand
            role="status"
            class="mt-3 flex items-center gap-2 rounded-lg border border-[var(--success-accent)]/25 bg-[var(--success-accent)]/8 px-3 py-2 text-xs text-foreground"
          >
            <Check class="h-3.5 w-3.5 shrink-0 text-[var(--success-accent)]" aria-hidden="true" />
            <span class="tabular-nums">
              {labels.cleanedImagesResult(cleanupResult.images, formatBytes(cleanupResult.bytes))}
            </span>
          </div>
        {/if}

        {#if cleanupOpen && cleanupOptions}
          <div transition:expand class="pt-3.5">
            <div class="space-y-3 rounded-xl border border-border bg-muted/30 p-3.5">
              <div class="space-y-2">
                <p id="image-cleanup-range-label" class="text-xs font-medium text-muted-foreground">
                  {labels.cleanImagesRange}
                </p>
                <div
                  role="radiogroup"
                  aria-labelledby="image-cleanup-range-label"
                  class="divide-y divide-border overflow-hidden rounded-lg border border-border bg-card"
                >
                  {#each cleanupOptions as option (option.olderThanDays)}
                    {@const empty = option.images === 0}
                    {@const selected = selectedDays === option.olderThanDays && !empty}
                    <label
                      class={[
                        'flex items-center justify-between gap-3 px-3 py-2.5 text-sm transition-colors has-[:focus-visible]:outline-[1.5px] has-[:focus-visible]:outline-[var(--ring)] has-[:focus-visible]:-outline-offset-2',
                        empty || cleaningImages
                          ? 'cursor-not-allowed opacity-45'
                          : 'cursor-pointer hover:bg-accent/50',
                        selected ? 'bg-primary/[0.04]' : '',
                      ]}
                    >
                      <span class="flex min-w-0 items-center gap-2.5">
                        <Radio
                          name="image-cleanup-range"
                          group={selectedDays}
                          value={option.olderThanDays}
                          onchange={() => void selectRange(option.olderThanDays)}
                          disabled={empty || cleaningImages}
                        />
                        <span class="truncate text-sm font-medium text-foreground">
                          {optionLabel(option.olderThanDays)}
                        </span>
                      </span>
                      <span class="flex shrink-0 items-center gap-1.5 text-xs tabular-nums">
                        <span class="text-muted-foreground">
                          {labels.imageCount(option.images)}
                        </span>
                        <span class="text-muted-foreground/50" aria-hidden="true">·</span>
                        <span
                          class={empty ? 'text-muted-foreground' : 'font-medium text-foreground'}
                        >
                          {formatBytes(option.bytes)}
                        </span>
                      </span>
                    </label>
                  {/each}
                </div>
                {#if !hasCleanableImages}
                  <p class="text-xs text-muted-foreground">{labels.noCleanableImages}</p>
                {/if}
              </div>

              <Swap value={previewStep} class="-mt-3">
                {#if previewStep === 'loading'}
                  <div class="grid place-items-center pt-3">
                    <Loader2 class="size-5 animate-spin" aria-label={t.loading} />
                  </div>
                {:else if previewStep === 'images'}
                  <div class="pt-3">
                    <div class="thumbs">
                      {#each previews as image, index (image.id)}
                        <button
                          type="button"
                          disabled={cleaningImages || !rangeReady}
                          aria-pressed={!keep.has(image.id)}
                          aria-label={t.image +
                            ' ' +
                            (index + 1) +
                            ' · ' +
                            formatBytes(image.bytes)}
                          onclick={() =>
                            keep.has(image.id) ? keep.delete(image.id) : keep.add(image.id)}
                        >
                          <img
                            loading="lazy"
                            src={clipImageUrl('thumb', image.id, image.imageVersion)}
                            alt=""
                          />
                          <span><Check size={12} strokeWidth={3} /></span>
                        </button>
                      {/each}
                    </div>
                  </div>
                {:else if previewStep === 'none'}
                  <p class="pt-3 text-xs text-muted-foreground">{labels.noCleanableImages}</p>
                {/if}
              </Swap>

              <p class="text-xs leading-relaxed text-muted-foreground">
                {labels.cleanImagesConfirmNote}
              </p>

              {#if cleanupError}
                <p
                  transition:expand
                  role="alert"
                  class="flex items-start gap-2 rounded-lg border border-destructive/25 bg-destructive/8 px-3 py-2 text-xs text-destructive"
                >
                  <AlertCircle class="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  <span>{cleanupError}</span>
                </p>
              {/if}

              <div class="flex flex-wrap items-center justify-end gap-2 pt-0.5">
                <Button
                  variant="outline"
                  size="sm"
                  class="rounded-lg"
                  disabled={cleaningImages}
                  onclick={closeImageCleanup}
                >
                  {t.cancel}
                </Button>
                <Button
                  variant="destructive"
                  size="sm"
                  class="gap-1.5 rounded-lg"
                  disabled={cleaningImages || !rangeReady || !selectedImages.length}
                  onclick={confirmCleanImages}
                >
                  <SwapLabel value={cleaningImages} class="gap-1.5">
                    {#if cleaningImages}
                      <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
                      {labels.cleaningImages}
                    {:else if selectedImages.length}
                      {labels.confirmCleanImages(selectedImages.length, formatBytes(selectedBytes))}
                    {:else}
                      {labels.cleanImagesAction}
                    {/if}
                  </SwapLabel>
                </Button>
              </div>
            </div>
          </div>
        {:else if cleanupOpen && cleanupError}
          <div
            transition:expand
            class="mt-3.5 space-y-3 rounded-xl border border-border bg-muted/30 p-3.5"
          >
            <p role="alert" class="flex items-start gap-2 text-xs text-destructive">
              <AlertCircle class="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span>{cleanupError}</span>
            </p>
            <div class="flex justify-end gap-2">
              <Button variant="outline" size="sm" class="rounded-lg" onclick={closeImageCleanup}>
                {t.cancel}
              </Button>
              <Button variant="outline" size="sm" class="rounded-lg" onclick={openImageCleanup}>
                {t.recheck}
              </Button>
            </div>
          </div>
        {/if}
      </div>

      <div
        {@attach highlight(t.clearHistoryTitle)}
        class="flex flex-wrap items-center justify-between gap-3"
      >
        <div class="min-w-0 flex-1 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.clearHistoryTitle}
          </span>
          <p class="text-xs leading-relaxed text-muted-foreground">
            {t.clearHistoryDesc}
          </p>
        </div>
        <Button
          variant="outline"
          size="sm"
          class="shrink-0 gap-1.5 rounded-lg text-destructive hover:text-destructive"
          disabled={busy || cleaningImages}
          onclick={clearHistory}
        >
          <Trash2 class="h-3.5 w-3.5" aria-hidden="true" />{t.clearHistoryAction}
        </Button>
      </div>
    </div>
  </section>

  <section class="space-y-2">
    <h3 {@attach highlight(t.dataLocation)} class="text-muted-foreground">
      {t.dataLocation}
    </h3>
    <div class="space-y-3">
      {#if dataPathError}
        <p role="alert" class="cursor-text text-xs leading-relaxed text-destructive select-text">
          {dataPathError}
        </p>
      {:else}
        <div
          id="data-path"
          class="cursor-text break-all rounded-lg border border-border bg-muted/45 px-3 py-2 font-mono text-xs leading-relaxed text-foreground select-text"
        >
          {loadingDataPath ? t.loading : currentDataPath}
        </div>
      {/if}
      <div class="flex flex-wrap items-center gap-2">
        <Button
          variant="outline"
          size="sm"
          onclick={openDataFolder}
          disabled={loadingDataPath || !!dataPathError || !currentDataPath}
          class="gap-1.5 rounded-lg"
        >
          <FolderOpen class="h-3.5 w-3.5" aria-hidden="true" />
          {t.openFolder}
        </Button>
        {#if dataPathError}
          <Button variant="outline" size="sm" class="rounded-lg" onclick={loadDataPath}>
            {t.recheck}
          </Button>
        {:else}
          <Button
            variant="outline"
            size="sm"
            class="rounded-lg"
            onclick={changeDataLocation}
            disabled={importing || changingDataPath || loadingDataPath || !currentDataPath}
          >
            <SwapLabel value={changingDataPath} class="gap-1.5">
              {#if changingDataPath}
                <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" /> {t.loading}
              {:else}
                {t.changeLocation}
              {/if}
            </SwapLabel>
          </Button>
        {/if}
      </div>
    </div>
  </section>

  <section class="space-y-2">
    <h3
      {@attach highlight(t.favoritesBackup, ...(backups.length ? [] : [t.oldBackups]))}
      class="text-muted-foreground"
    >
      {t.favoritesBackup}
    </h3>
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="min-w-0 flex-1">
        <p class="text-xs leading-relaxed text-muted-foreground">{t.favoritesBackupDesc}</p>
        <WebLink label={labels.backupGuide} url={websiteUrl('backup/')} {highlight} icon />
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Button
          variant="outline"
          size="sm"
          class="gap-1.5 rounded-lg"
          disabled={busy || cleaningImages}
          onclick={exportFavorites}
        >
          <Upload class="h-3.5 w-3.5" aria-hidden="true" />{t.exportFavorites}
        </Button>
        <Button
          variant="outline"
          size="sm"
          class="gap-1.5 rounded-lg"
          disabled={busy || cleaningImages}
          onclick={importFavorites}
        >
          <Download class="h-3.5 w-3.5" aria-hidden="true" />{t.importFavorites}
        </Button>
      </div>
    </div>
  </section>

  {#if backups.length}
    <section class="space-y-2">
      <h3 {@attach highlight(t.oldBackups)} class="text-muted-foreground">{t.oldBackups}</h3>
      <div class="settings-rows divide-y divide-border">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <p class="min-w-0 flex-1 text-xs leading-relaxed text-muted-foreground">
            {t.oldBackupsDesc}
          </p>
          <Button
            variant="outline"
            size="sm"
            class="shrink-0 rounded-lg"
            disabled={busy || cleaningImages}
            onclick={deleteBackups}
          >
            {t.deleteOldBackups}
          </Button>
        </div>
        <ul class="divide-y divide-border text-xs text-muted-foreground">
          {#each backups as backup (backup.name)}
            <li class="flex items-center justify-between gap-3 px-4 py-2.5 sm:px-5">
              <span class="truncate font-mono text-foreground">{backup.name}</span>
              <span class="flex-none tabular-nums">{formatBytes(backup.bytes)}</span>
            </li>
          {/each}
        </ul>
      </div>
    </section>
  {/if}

  {#if ecoSource || ecoError}
    <section in:expand class="flex items-center justify-between gap-3" aria-label={labels.ecoTitle}>
      <div class="min-w-0 flex-1 space-y-0.5">
        <h3
          {@attach highlight('EcoPaste')}
          class="text-sm font-medium leading-snug text-foreground"
        >
          {labels.ecoTitle}
        </h3>
        <div
          class="eco-status grid text-xs leading-relaxed tabular-nums text-muted-foreground"
          data-description={ecoDescription}
          data-measure={ecoMeasure}
        >
          <span
            class="col-start-1 row-start-1"
            class:text-destructive={ecoError && ecoError !== 'ecoMissing'}
            role="status"
          >
            {ecoStatus}
          </span>
        </div>
        {#if ecoReasons.length}
          <p
            in:expand
            class="text-xs leading-relaxed tabular-nums text-muted-foreground"
            role="status"
          >
            {labels.ecoSkipped(ecoReasons)}
          </p>
        {/if}
      </div>
      <Button
        variant="outline"
        size="sm"
        class="min-w-24 shrink-0 gap-1.5 rounded-lg"
        disabled={importing ? stopping : busy || cleaningImages || changingDataPath}
        onclick={importing ? stopEcoPaste : importEcoPaste}
      >
        <SwapLabel value={ecoAction} class="gap-1.5">
          {#if importing}
            <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
          {:else if ecoSource}
            <Download class="h-3.5 w-3.5" aria-hidden="true" />
          {/if}
          {ecoAction}
        </SwapLabel>
      </Button>
    </section>
  {/if}
</div>

<style>
  .eco-status::before,
  .eco-status::after {
    content: attr(data-description);
    grid-area: 1 / 1;
    visibility: hidden;
  }

  .eco-status::after {
    content: attr(data-measure);
  }

  .thumbs {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    max-height: 224px;
    gap: 8px;
    align-content: start;
    overflow: auto;
    padding: 2px;
    scrollbar-width: thin;
  }
  .thumbs button {
    position: relative;
    border-radius: 8px;
    content-visibility: auto;
    contain-intrinsic-size: auto 72px;
  }
  .thumbs img {
    display: block;
    width: 100%;
    height: 72px;
    object-fit: cover;
    object-position: left top;
    border-radius: 8px;
    box-shadow: 0 0 0 1px var(--border);
  }
  .thumbs button[aria-pressed='false'] img {
    opacity: 0.4;
  }
  .thumbs span {
    position: absolute;
    right: 5px;
    bottom: 5px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--qb-preview-surface);
    box-shadow: 0 0 0 1.5px var(--muted-foreground);
    color: transparent;
  }
  .thumbs button[aria-pressed='true'] span {
    background: var(--foreground);
    color: var(--qb-preview-surface);
    box-shadow: 0 0 0 1.5px var(--qb-preview-surface);
  }
</style>
