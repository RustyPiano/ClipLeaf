<script lang="ts">
  import type { RemoteFilesProgress } from '$lib/types';
  import { i18n } from '$lib/i18n';
  import { previewLabels } from '$lib/i18n/preview';
  import { formatBytes } from '$lib/utils/format-bytes';

  let {
    progress,
    variant = 'preview',
  }: {
    progress: RemoteFilesProgress;
    variant?: 'preview' | 'row';
  } = $props();

  const labels = $derived(previewLabels[i18n.locale]);
  const determinate = $derived(progress.total > 0);
</script>

{#if variant === 'row'}
  <span class="flex min-w-0 flex-1 items-center gap-2">
    <progress
      class="qb-progress h-1 min-w-12 flex-1"
      aria-label={labels.transfer}
      max={progress.total || 1}
      value={determinate ? progress.received : undefined}
    ></progress>
    {#if determinate}
      <span
        class="shrink-0 whitespace-nowrap text-right text-[11px] leading-4 tabular-nums text-muted-foreground"
      >
        <span class="inline-block min-w-[7.5ch] text-right">
          {formatBytes(progress.received)}
        </span><span class="opacity-45">{' / '}</span><span>{formatBytes(progress.total)}</span>
      </span>
    {:else}
      <span class="shrink-0 whitespace-nowrap text-[11px] leading-4 text-muted-foreground">
        {labels.transfer}
      </span>
    {/if}
  </span>
{:else}
  <div class="flex min-w-0 flex-1 flex-col gap-1.5">
    <div class="flex items-baseline justify-between gap-2 text-[11px] leading-4">
      <span class="truncate font-medium text-foreground/85">{labels.transfer}</span>
      {#if determinate}
        <span class="shrink-0 whitespace-nowrap text-right tabular-nums text-muted-foreground">
          <span>{formatBytes(progress.received)}</span><span class="opacity-45">{' / '}</span><span>
            {formatBytes(progress.total)}
          </span>
        </span>
      {/if}
    </div>
    <progress
      class="qb-progress h-1 w-full"
      aria-label={labels.transfer}
      max={progress.total || 1}
      value={determinate ? progress.received : undefined}
    ></progress>
  </div>
{/if}
