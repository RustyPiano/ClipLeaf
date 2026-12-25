<script lang="ts">
  import { ArrowUp, Download, RotateCw } from 'lucide-svelte';
  import FileBadge from '$lib/components/FileBadge.svelte';
  import { fade } from '$lib/motion';
  import { formatBytes } from '$lib/utils/format-bytes';
  import type { Entry } from '../lib/types';
  import { t } from '../lib/i18n';
  import { download } from '../lib/save';
  import { inProgress, progress, statusText } from '../lib/status';
  import ProgressRing from './ProgressRing.svelte';

  let {
    entry,
    linked,
    onretry,
  }: { entry: Entry; linked: boolean; onretry?: (id: string) => void } = $props();

  const ours = $derived(entry.from === 'phone');
  const failed = $derived(entry.status === 'failed' || entry.status === 'unavailable');
</script>

<article
  class={[
    'flex w-[17.5rem] max-w-full items-center gap-3 rounded-[1.125rem] border py-2 pr-1.5 pl-3',
    ours ? 'border-transparent bg-bubble text-bubble-foreground' : 'border-border bg-card',
  ]}
>
  <FileBadge path={entry.name} directory={false} />
  <div class="min-w-0 flex-1 py-0.5">
    <p class="line-clamp-2 text-[15px] leading-5 font-medium [overflow-wrap:anywhere]">
      {entry.name}
    </p>
    <p
      class={[
        'mt-0.5 text-[13px] leading-[18px] tabular-nums',
        failed
          ? ours
            ? 'text-bubble-danger'
            : 'text-danger'
          : ours
            ? 'text-bubble-muted'
            : 'text-muted-foreground',
      ]}
    >
      {statusText(entry, linked) || formatBytes(entry.size)}
    </p>
  </div>
  <div class="grid size-11 shrink-0 place-items-center *:[grid-area:1/1]" data-slot>
    {#if inProgress(entry)}
      <span transition:fade class={ours ? 'text-bubble-foreground' : 'text-foreground'}>
        <ProgressRing value={progress(entry)}>
          {#if ours}
            <ArrowUp class="size-4" strokeWidth={2} />
          {:else}
            <Download class="size-4" strokeWidth={2} />
          {/if}
        </ProgressRing>
      </span>
    {:else if entry.status === 'done' && !ours}
      <button
        transition:fade
        type="button"
        class="press group grid size-11 place-items-center rounded-full"
        aria-label={t.download}
        onclick={() => download(entry)}
      >
        <span
          class="grid size-9 place-items-center rounded-full bg-secondary group-active:bg-secondary-pressed"
        >
          <Download class="size-4" strokeWidth={2} aria-hidden="true" />
        </span>
      </button>
    {:else if entry.status === 'failed' && onretry}
      <button
        transition:fade
        type="button"
        class="press grid size-11 place-items-center rounded-full"
        aria-label={t.retry}
        onclick={() => onretry(entry.id)}
      >
        <span
          class={[
            'grid size-9 place-items-center rounded-full',
            ours ? 'bg-bubble-foreground/15' : 'bg-secondary',
          ]}
        >
          <RotateCw class="size-4" strokeWidth={2} aria-hidden="true" />
        </span>
      </button>
    {/if}
  </div>
</article>
