<script lang="ts">
  import type { ClipItem, ClipDetail } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails, isRemoteFileClip } from '$lib/stores/clip-details.svelte';
  import { formatBytes } from '$lib/utils/format-bytes';
  import { i18n } from '$lib/i18n';
  import { previewLabels } from '$lib/i18n/preview';
  import FileBadge from '../FileBadge.svelte';
  import { isMac } from '$lib/utils/platform';
  import {
    decodeFilePaths,
    fileBasename,
    fileDirname,
    looksLikeDirectory,
  } from '$lib/utils/clip-items';
  import { Check, Copy, Folder, FolderOpen } from 'lucide-svelte';

  let {
    item,
    full,
    selected,
    copied,
    onCopy,
  }: {
    item: ClipItem;
    full: ClipDetail | null;
    selected: ReadonlySet<number>;
    copied: string | number | null;
    onCopy: (index: number) => void;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(previewLabels[i18n.locale]);
  const remote = $derived(isRemoteFileClip(item));
  const filePaths = $derived(
    full?.remoteFiles?.map((file) => file.name) ?? full?.filePaths ?? decodeFilePaths(item)
  );
  const missingFiles = $derived(clipDetails.missingIndices(item.id));
</script>

<ul class:solo={item.fileCount === 1}>
  {#each filePaths as name, index (`${name}-${index}`)}
    {@const info = full?.remoteFiles?.[index]}
    {@const path = full?.filePaths[index] ?? name}
    {@const isDir = info?.directory ?? looksLikeDirectory(name)}
    {@const unavailable = missingFiles.has(index)}
    <li class="group flex items-center">
      <button
        type="button"
        class="file flex min-w-0 flex-1 items-center gap-3.5 text-left"
        data-part={index}
        disabled={!full?.filePaths[index] || unavailable || !!clipDetails.needsDownload(item)}
        aria-pressed={selected.has(index)}
        title={path}
        onmousedown={(event) => event.preventDefault()}
      >
        {#if isDir}
          <Folder class="h-8 w-8 flex-none text-muted-foreground" strokeWidth={1.5} />
        {:else}
          <FileBadge {path} />
        {/if}
        <span class="min-w-0 flex-1">
          <span class="name block text-sm text-foreground">
            {info?.name ?? (fileBasename(path) || path)}
          </span>
          {#if unavailable}
            <span class="text-xs text-destructive" title={path}>{labels.missing}</span>
          {:else if info}
            <span class="text-xs tabular-nums text-muted-foreground">
              {isDir
                ? info.bytes > 0
                  ? `${labels.folder} · ${formatBytes(info.bytes)}`
                  : labels.folder
                : formatBytes(info.bytes)}
            </span>
          {:else if fileDirname(path)}
            <span class="block truncate text-[12.5px] text-muted-foreground">
              {fileDirname(path)}
            </span>
          {/if}
        </span>
      </button>
      {#if !remote || (!clipDetails.needsDownload(item) && full?.filePaths[index])}
        <button
          type="button"
          class="preview-icon-btn flex-none opacity-60 group-hover:opacity-100 {remote
            ? 'qb-fade-enter'
            : ''}"
          title={t.copyPath}
          aria-label={t.copyPath}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => onCopy(index)}
        >
          {#if copied === index}
            <Check class="qb-success-text h-4 w-4" />
          {:else}
            <Copy class="h-4 w-4" />
          {/if}
        </button>
        {#if !full || full.truncated || filePaths.length - missingFiles.size > 1}
          <button
            type="button"
            class="preview-icon-btn flex-none opacity-60 group-hover:opacity-100 {remote
              ? 'qb-fade-enter'
              : ''}"
            title={isMac ? t.revealInFinder : t.revealInFolder}
            aria-label={isMac ? t.revealInFinder : t.revealInFolder}
            disabled={unavailable}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => void clipActions.revealInFolder([path])}
          >
            <FolderOpen class="h-4 w-4" />
          </button>
        {/if}
      {/if}
    </li>
  {/each}
</ul>

<style>
  .file {
    margin: 0 -8px;
    padding: 12px 8px;
    border-radius: 10px;
    overflow-wrap: anywhere;
  }
  .file:enabled:hover {
    background: var(--qb-hover);
  }
  .file[aria-pressed='true'] {
    background: var(--qb-pick);
  }
  .file + button {
    margin-left: 10px;
  }
  .solo {
    display: grid;
    place-content: center;
    height: 100%;
    grid-template-columns: minmax(0, 1fr);
  }
  .solo li {
    flex-direction: column;
    gap: 6px;
  }
  .solo .file {
    flex-direction: column;
    max-width: 100%;
    text-align: center;
  }
  .solo .file > span {
    max-width: 100%;
  }
  .solo .file :global(.extension) {
    scale: 2;
    margin: 26px;
  }
  .solo .file :global(svg) {
    width: 60px;
    height: 60px;
  }
  .solo .name {
    font-size: 16px;
    font-weight: 600;
  }
  .solo .file + button {
    margin: 0;
  }
</style>
