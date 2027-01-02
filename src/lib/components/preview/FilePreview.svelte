<script lang="ts">
  import SwapLabel from '$lib/components/ui/SwapLabel.svelte';
  import type { ClipItem, ClipDetail } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails, isRemoteFileClip } from '$lib/stores/clip-details.svelte';
  import { formatBytes } from '$lib/utils/format-bytes';
  import { i18n } from '$lib/i18n';
  import { previewLabels } from '$lib/i18n/preview';
  import FileBadge from '../FileBadge.svelte';
  import { isMac } from '$lib/utils/platform';
  import { decodeFilePaths, fileBasename, fileDirname } from '$lib/utils/clip-items';
  import { Check, Copy, FolderOpen } from 'lucide-svelte';

  let {
    item,
    full,
    selected,
    copied,
    withoutLocation,
    onCopy,
  }: {
    item: ClipItem;
    full: ClipDetail | null;
    selected: ReadonlySet<number>;
    copied: string | number | null;
    withoutLocation: boolean;
    onCopy: (index: number, path: string) => void;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(previewLabels[i18n.locale]);
  const remote = $derived(isRemoteFileClip(item));
  const filePaths = $derived(
    full?.remoteFiles?.map((file) => file.name) ?? full?.filePaths ?? decodeFilePaths(item)
  );
  const files = $derived(clipDetails.fileInfo(item.id));
  const missingCount = $derived(files?.filter((file) => file.missing).length ?? 0);
</script>

<ul class:solo={item.fileCount === 1}>
  {#each filePaths as name, index (`${name}-${index}`)}
    {@const info = full?.remoteFiles?.[index]}
    {@const path = full?.filePaths[index] ?? name}
    {@const isDir = info?.directory ?? files?.[index]?.directory}
    {@const unavailable = files?.[index]?.missing}
    {@const size = files?.[index]?.bytes}
    {@const photo = files?.[index]?.thumbnail}
    <li class="group flex items-center">
      <button
        type="button"
        class="file flex min-w-0 flex-1 items-center gap-3.5 text-left"
        data-part={index}
        disabled={!full?.filePaths[index] || unavailable || !!clipDetails.needsDownload(item)}
        aria-pressed={selected.has(index)}
        data-tip={path}
        onmousedown={(event) => event.preventDefault()}
      >
        <span class="visual">
          {#if photo && !unavailable}
            <img src={photo} class="photo" alt="" draggable="false" />
          {:else}
            <FileBadge {path} directory={isDir} />
          {/if}
        </span>
        <span class="caption min-w-0 flex-1">
          <span class="name block text-sm text-foreground">
            {info?.name ?? (fileBasename(path) || path)}
          </span>
          <span class="block min-h-5 text-xs leading-5 tabular-nums text-muted-foreground">
            {#if unavailable}
              <span class="text-destructive">{labels.missing}</span>
            {:else if size != null}
              {formatBytes(size)}
            {:else if info}
              {isDir
                ? info.bytes > 0
                  ? `${labels.folder} · ${formatBytes(info.bytes)}`
                  : labels.folder
                : formatBytes(info.bytes)}
            {:else if files?.[index]}
              <span class="block truncate">{fileDirname(path)}</span>
            {/if}
            {#if withoutLocation}
              <span class="ml-2">
                {i18n.locale === 'zh-CN' ? '粘贴时不带位置' : 'Location removed on paste'}
              </span>
            {/if}
          </span>
        </span>
      </button>
      {#if !remote || (!clipDetails.needsDownload(item) && full?.filePaths[index])}
        <button
          type="button"
          class="preview-icon-btn flex-none opacity-60 group-hover:opacity-100 {remote
            ? 'qb-fade-enter'
            : ''}"
          data-tip={t.copyPath}
          aria-label={t.copyPath}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => onCopy(index, path)}
        >
          <SwapLabel value={copied === index} instant={copied === index}>
            {#if copied === index}
              <Check class="qb-success-text h-4 w-4" />
            {:else}
              <Copy class="h-4 w-4" />
            {/if}
          </SwapLabel>
        </button>
        {#if full?.truncated || item.fileCount - missingCount > 1}
          <button
            type="button"
            class="preview-icon-btn flex-none opacity-60 group-hover:opacity-100 {remote
              ? 'qb-fade-enter'
              : ''}"
            data-tip={isMac ? t.revealInFinder : t.revealInFolder}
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
    height: 100%;
    grid-template-columns: minmax(0, 1fr);
  }
  .photo {
    max-width: 100cqw;
    max-height: 100cqh;
    object-fit: contain;
    border-radius: 8px;
    box-shadow:
      0 0 0 1px var(--qb-divider),
      0 6px 20px rgb(0 0 0 / 10%);
  }
  .solo li {
    flex-direction: column;
    gap: 6px;
  }
  .solo .file {
    flex-direction: column;
    width: 100%;
    text-align: center;
  }
  .solo .visual {
    container-type: size;
    display: grid;
    place-items: center;
    flex: 1;
    width: 100%;
    min-height: 96px;
  }
  .solo .caption {
    flex: none;
    max-width: 100%;
  }
  .solo .file :global(.file-badge) {
    width: 82px;
    height: 96px;
  }
  .solo .name {
    font-size: 16px;
    font-weight: 600;
  }
  .solo .file + button {
    margin: 0;
  }
</style>
