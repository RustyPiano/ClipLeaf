<script lang="ts">
  import Card from '$lib/components/ui/Card.svelte';
  import Button from '$lib/components/ui/Button.svelte';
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
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { open, save } from '@tauri-apps/plugin-dialog';
  import { i18n } from '$lib/i18n';
  import { settingsText } from '$lib/i18n/settings';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { formatBytes } from '$lib/utils/format-bytes';
  import { RequestSequencer } from '$lib/utils/request-sequencer';
  import type {
    BackupFile,
    ExportResult,
    ImageCleanup,
    ImportResult,
    StorageUsage,
  } from '$lib/types';

  let {
    currentDataPath,
    loadingDataPath,
    dataPathError,
    loadDataPath,
    changingDataPath,
    changeDataLocation,
  }: {
    currentDataPath: string;
    loadingDataPath: boolean;
    dataPathError: string;
    loadDataPath: () => void;
    changingDataPath: boolean;
    changeDataLocation: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);
  const FAVORITES_FILTERS = [{ name: 'JSON', extensions: ['json'] }];

  const optionRequests = new RequestSequencer();
  let usage = $state<StorageUsage | null>(null);
  let backups = $state.raw<BackupFile[]>([]);
  let busy = $state(false);

  let cleanupOpen = $state(false);
  let loadingOptions = $state(false);
  let cleanupOptions = $state.raw<ImageCleanup[] | null>(null);
  let selectedDays = $state<number | null>(null);
  let cleaningImages = $state(false);
  let cleanupError = $state('');
  let cleanupResult = $state.raw<ImageCleanup | null>(null);

  const otherBytes = $derived(usage ? Math.max(0, usage.databaseBytes - usage.imageBytes) : 0);
  const barTotal = $derived(usage ? Math.max(usage.databaseBytes, usage.imageBytes) : 0);
  const imageBarPct = $derived(
    usage && barTotal > 0 && usage.imageBytes > 0
      ? Math.min(100, Math.max(2, (usage.imageBytes / barTotal) * 100))
      : 0
  );
  const otherBarPct = $derived(
    usage && barTotal > 0 && otherBytes > 0 ? Math.max(0, 100 - imageBarPct) : 0
  );
  const selectedOption = $derived(
    cleanupOptions?.find((opt) => opt.olderThanDays === selectedDays && opt.images > 0) ?? null
  );
  const hasCleanableImages = $derived(!!cleanupOptions?.some((opt) => opt.images > 0));

  onMount(() => {
    void refresh();
  });

  async function refresh() {
    try {
      [usage, backups] = await Promise.all([
        invoke<StorageUsage>('get_storage_usage'),
        invoke<BackupFile[]>('list_old_backups'),
      ]);
    } catch (err) {
      toastStore.add(userError(err), 'error');
    }
  }

  async function run(task: () => Promise<void>, failure: keyof typeof t) {
    if (busy || cleaningImages) return;
    busy = true;
    try {
      await task();
    } catch (err) {
      toastStore.add(userError(err, failure), 'error');
    } finally {
      busy = false;
      await refresh();
    }
  }

  async function openImageCleanup() {
    if (busy || cleaningImages) return;
    cleanupOpen = true;
    cleanupResult = null;
    cleanupError = '';
    selectedDays = null;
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

  async function confirmCleanImages() {
    if (!selectedOption || busy || cleaningImages) return;
    cleaningImages = true;
    cleanupError = '';
    try {
      const result = await invoke<ImageCleanup>('clean_images', {
        olderThanDays: selectedOption.olderThanDays,
      });
      cleanupResult = result;
      cleanupOpen = false;
      cleanupOptions = null;
      selectedDays = null;
      await refresh();
    } catch (err) {
      cleanupError = userError(err, 'clearFailed');
      await refresh();
    } finally {
      cleaningImages = false;
    }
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
      const path = await save({
        defaultPath: 'clipleaf-favorites.json',
        filters: FAVORITES_FILTERS,
      });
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
      const path = await open({ multiple: false, directory: false, filters: FAVORITES_FILTERS });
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

<div class="space-y-6">
  <h2 class="text-lg font-semibold tracking-[-0.015em]">{t.settingsStorage}</h2>

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{t.storageUsage}</h3>
    <Card class="divide-y divide-border">
      <div class="space-y-3 px-4 py-4 sm:px-5">
        {#if usage}
          <div class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
            <div class="flex items-baseline gap-2">
              <span class="text-xl font-semibold tracking-tight tabular-nums text-foreground">
                {formatBytes(usage.databaseBytes)}
              </span>
              <span class="text-xs text-muted-foreground">{labels.databaseLabel}</span>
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
            {#if imageBarPct > 0}
              <div
                class="h-full bg-primary transition-[width] duration-150"
                style:width="{imageBarPct}%"
              ></div>
            {/if}
            {#if otherBarPct > 0}
              <div
                class="h-full bg-[var(--settings-bar-other)] transition-[width] duration-150"
                style:width="{otherBarPct}%"
              ></div>
            {/if}
          </div>
          <div class="flex flex-wrap items-center gap-x-5 gap-y-1 text-xs">
            <span class="inline-flex items-center gap-1.5 text-muted-foreground">
              <span class="h-2 w-2 shrink-0 rounded-full bg-primary" aria-hidden="true"></span>
              <span>{labels.imagesUsage}</span>
              <span class="font-medium tabular-nums text-foreground">
                {formatBytes(usage.imageBytes)}
              </span>
            </span>
            <span class="inline-flex items-center gap-1.5 text-muted-foreground">
              <span
                class="h-2 w-2 shrink-0 rounded-full bg-[var(--settings-bar-other)]"
                aria-hidden="true"
              ></span>
              <span>{labels.otherUsage}</span>
              <span class="font-medium tabular-nums text-foreground">
                {formatBytes(otherBytes)}
              </span>
            </span>
          </div>
        {:else}
          <div class="flex items-center gap-2 py-1 text-xs text-muted-foreground" role="status">
            <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
            <span>{t.loading}</span>
          </div>
        {/if}
      </div>

      <div class="px-4 py-3.5 sm:px-5">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="min-w-0 flex-1 space-y-0.5">
            <span class="block text-sm font-medium leading-snug text-foreground">
              {labels.cleanImages}
            </span>
            <p class="text-xs leading-relaxed text-muted-foreground">{labels.cleanImagesDesc}</p>
          </div>
          {#if !cleanupOpen}
            <Button
              variant="outline"
              size="sm"
              class="shrink-0 gap-1.5 rounded-lg"
              disabled={busy || cleaningImages}
              onclick={openImageCleanup}
            >
              <ImageOff class="h-3.5 w-3.5" aria-hidden="true" />
              {labels.cleanImagesAction}
            </Button>
          {/if}
        </div>

        {#if cleanupResult && !cleanupOpen}
          <div
            role="status"
            class="qb-status-enter mt-3 flex items-center gap-2 rounded-lg border border-[var(--success-accent)]/25 bg-[var(--success-accent)]/8 px-3 py-2 text-xs text-foreground"
          >
            <Check class="h-3.5 w-3.5 shrink-0 text-[var(--success-accent)]" aria-hidden="true" />
            <span class="tabular-nums">
              {labels.cleanedImagesResult(cleanupResult.images, formatBytes(cleanupResult.bytes))}
            </span>
          </div>
        {/if}

        {#if cleanupOpen}
          <div
            class="qb-status-enter mt-3.5 space-y-3 rounded-xl border border-border bg-muted/30 p-3.5"
          >
            {#if loadingOptions}
              <div
                role="status"
                class="flex items-center justify-center gap-2 py-4 text-xs text-muted-foreground"
              >
                <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
                <span>{t.loading}</span>
              </div>
            {:else if cleanupOptions}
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
                        <input
                          type="radio"
                          name="image-cleanup-range"
                          class="settings-input-bare h-4 w-4 shrink-0 appearance-none rounded-full border border-muted-foreground/45 bg-[var(--settings-control-bg)] transition-all checked:border-[5px] checked:border-primary focus-visible:outline-none disabled:cursor-not-allowed"
                          value={option.olderThanDays}
                          disabled={empty || cleaningImages}
                          checked={selected}
                          onchange={() => {
                            selectedDays = option.olderThanDays;
                            cleanupError = '';
                          }}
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

              <p class="text-xs leading-relaxed text-muted-foreground">
                {labels.cleanImagesConfirmNote}
              </p>

              {#if cleanupError}
                <p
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
                  disabled={cleaningImages || !selectedOption}
                  onclick={confirmCleanImages}
                >
                  {#if cleaningImages}
                    <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
                    {labels.cleaningImages}
                  {:else if selectedOption}
                    {labels.confirmCleanImages(
                      selectedOption.images,
                      formatBytes(selectedOption.bytes)
                    )}
                  {:else}
                    {labels.cleanImagesAction}
                  {/if}
                </Button>
              </div>
            {:else if cleanupError}
              <div class="space-y-3">
                <p role="alert" class="flex items-start gap-2 text-xs text-destructive">
                  <AlertCircle class="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  <span>{cleanupError}</span>
                </p>
                <div class="flex justify-end gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    class="rounded-lg"
                    onclick={closeImageCleanup}
                  >
                    {t.cancel}
                  </Button>
                  <Button variant="outline" size="sm" class="rounded-lg" onclick={openImageCleanup}>
                    {t.recheck}
                  </Button>
                </div>
              </div>
            {/if}
          </div>
        {/if}
      </div>

      <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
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
          class="shrink-0 gap-1.5 rounded-lg border-destructive/30 text-destructive hover:border-destructive/50 hover:bg-destructive/10 hover:text-destructive"
          disabled={busy || cleaningImages}
          onclick={clearHistory}
        >
          <Trash2 class="h-3.5 w-3.5" aria-hidden="true" />{t.clearHistoryAction}
        </Button>
      </div>
    </Card>
  </section>

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{t.currentLocation}</h3>
    <Card class="space-y-3 px-4 py-3.5 sm:px-5">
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
            disabled={changingDataPath}
          >
            {#if changingDataPath}
              <Loader2 class="mr-1.5 h-3.5 w-3.5 animate-spin" aria-hidden="true" /> {t.loading}
            {:else}
              {t.changeLocation}
            {/if}
          </Button>
        {/if}
      </div>
    </Card>
  </section>

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{t.favoritesBackup}</h3>
    <Card class="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
      <p class="min-w-0 flex-1 text-xs leading-relaxed text-muted-foreground">
        {t.favoritesBackupDesc}
      </p>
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
    </Card>
  </section>

  {#if backups.length}
    <section class="space-y-2">
      <h3 class="px-1 text-xs font-medium text-muted-foreground">{t.oldBackups}</h3>
      <Card class="divide-y divide-border">
        <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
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
      </Card>
    </section>
  {/if}
</div>
