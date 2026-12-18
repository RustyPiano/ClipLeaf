<script lang="ts">
  import type { ClipItem, ClipDetail } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails, isRemoteFileClip } from '$lib/stores/clip-details.svelte';
  import { formatBytes } from '$lib/utils/format-bytes';
  import { i18n } from '$lib/i18n';
  import { previewLabels } from '$lib/i18n/preview';
  import { isMac } from '$lib/utils/platform';
  import {
    decodeFilePaths,
    fileBasename,
    fileDirname,
    looksLikeDirectory,
  } from '$lib/utils/clip-items';
  import { Check, Copy, File as FileIcon, Folder, FolderOpen } from 'lucide-svelte';

  let {
    item,
    full,
    multi,
    copied,
    onCopy,
  }: {
    item: ClipItem;
    full: ClipDetail | null;
    multi: boolean;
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

<ul class="divide-y divide-border">
  {#each filePaths as name, index (`${name}-${index}`)}
    {@const info = full?.remoteFiles?.[index]}
    {@const path = full?.filePaths[index] ?? name}
    {@const isDir = info?.directory ?? looksLikeDirectory(name)}
    {@const unavailable = missingFiles.has(index)}
    <li class="group flex items-center gap-2.5 py-2 first:pt-0">
      {#if isDir}
        <Folder class="h-4 w-4 flex-none text-muted-foreground" />
      {:else}
        <FileIcon class="h-4 w-4 flex-none text-muted-foreground" />
      {/if}
      <div class="min-w-0 flex-1 cursor-text select-text">
        <div class="truncate text-[13px] font-medium text-foreground">
          {info?.name ?? (fileBasename(path) || path)}
        </div>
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
          <div class="truncate font-mono text-[11px] text-muted-foreground/80">
            {fileDirname(path)}
          </div>
        {/if}
      </div>
      {#if !multi && (!remote || (!clipDetails.needsDownload(item) && full?.filePaths[index]))}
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
            <Check class="qb-success-text h-3.5 w-3.5" />
          {:else}
            <Copy class="h-3.5 w-3.5" />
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
            <FolderOpen class="h-3.5 w-3.5" />
          </button>
        {/if}
      {/if}
    </li>
  {/each}
</ul>
