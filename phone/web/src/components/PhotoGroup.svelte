<script lang="ts">
  import { innerWidth } from 'svelte/reactivity/window';
  import { ArrowUp, CircleAlert, Download, Image, RotateCw } from 'lucide-svelte';
  import { fade } from '$lib/motion';
  import type { Entry } from '../lib/types';
  import { t } from '../lib/i18n';
  import { frame, maxWidth, previews } from '../lib/previews';
  import { save } from '../lib/save';
  import { inProgress, progress, statusText } from '../lib/status';
  import ProgressRing from './ProgressRing.svelte';

  let {
    entries,
    linked,
    viewing,
    onopen,
    onretry,
  }: {
    entries: Entry[];
    linked: boolean;
    viewing?: string;
    onopen: (id: string) => void;
    onretry?: (id: string) => void;
  } = $props();

  const gap = 4;
  const ours = $derived(entries[0].from === 'phone');
  const room = $derived(Math.min(maxWidth, Math.floor((innerWidth.current! - 24) * 0.88)));
  const layout = $derived.by(() => {
    if (entries.length === 1) {
      const box = frame(previews.get(entries[0].id)?.ratio ?? (ours ? 3 / 4 : 4 / 3));
      const scale = Math.min(1, room / box.width);
      const width = Math.round(box.width * scale);
      const height = Math.round(box.height * scale);
      return { width, height, radius: 18, tiles: [{ x: 0, y: 0, width, height }] };
    }
    const columns = entries.length === 2 || entries.length === 4 ? 2 : 3;
    const size = Math.floor((room - gap * (columns - 1)) / columns);
    const width = size * columns + gap * (columns - 1);
    const height = Math.ceil(entries.length / columns) * (size + gap) - gap;
    const tiles = entries.map((_, index) => {
      const left = (index % columns) * (size + gap);
      return {
        x: ours ? left + size - width : left,
        y: Math.floor(index / columns) * (size + gap),
        width: size,
        height: size,
      };
    });
    return { width, height, radius: 12, tiles };
  });

  const ready = $derived(entries.filter(({ status }) => status === 'done'));
  const saveLabel = $derived(entries.length > 1 ? t.saveAll : t.save);
</script>

<div
  class="relative"
  style:width="{layout.width}px"
  style:height="{layout.height}px"
  style:--radius="{layout.radius}px"
>
  {#each entries as entry, index (entry.id)}
    {@const tile = layout.tiles[index]}
    {@const preview = previews.get(entry.id)}
    <div
      in:fade
      class={[
        'tile absolute top-0 overflow-hidden bg-secondary',
        ours ? 'right-0' : 'left-0',
        viewing === entry.id && 'invisible',
      ]}
      style:width="{tile.width}px"
      style:height="{tile.height}px"
      style:transform="translate({tile.x}px, {tile.y}px)"
      data-photo={entry.id}
    >
      {#if preview?.url}
        <img
          in:fade
          src={preview.url}
          alt=""
          draggable="false"
          class={['size-full object-cover', preview.ratio! < 0.5 && 'object-top']}
        />
      {:else if preview?.failed}
        <span class="grid size-full place-items-center text-muted-foreground">
          <Image class="size-7" strokeWidth={1.5} aria-hidden="true" />
        </span>
      {/if}
      {#if entry.url}
        <button
          type="button"
          class="absolute inset-0 rounded-[inherit] -outline-offset-2"
          aria-label={entry.name}
          aria-haspopup="dialog"
          onclick={() => onopen(entry.id)}
        ></button>
      {/if}
      {#if entry.status !== 'done'}
        <div
          out:fade
          class={[
            'pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-1 text-center text-[13px] leading-4 tabular-nums',
            preview?.url ? 'bg-black/45 text-white' : 'text-muted-foreground',
          ]}
        >
          {#if inProgress(entry)}
            <ProgressRing value={progress(entry)}>
              {#if ours}
                <ArrowUp class="size-4" strokeWidth={2} />
              {:else}
                <Download class="size-4" strokeWidth={2} />
              {/if}
            </ProgressRing>
          {:else if entry.status === 'failed' && onretry}
            <button
              type="button"
              class="press pointer-events-auto grid size-11 place-items-center rounded-full"
              aria-label={t.retry}
              onclick={() => onretry(entry.id)}
            >
              <span
                class={[
                  'grid size-9 place-items-center rounded-full',
                  preview?.url ? 'bg-white/25' : 'bg-secondary-pressed',
                ]}
              >
                <RotateCw class="size-4" strokeWidth={2} aria-hidden="true" />
              </span>
            </button>
          {:else}
            <CircleAlert class="size-7" strokeWidth={1.75} aria-hidden="true" />
          {/if}
          <span class="px-1">
            {entry.status === 'unavailable' && !ours ? t.receiveFailed : statusText(entry, linked)}
          </span>
        </div>
      {/if}
    </div>
  {/each}
</div>
{#if !ours}
  <div class="mt-2 h-8">
    {#if ready.length && !entries.some(inProgress)}
      {#key saveLabel}
        <button
          in:fade
          type="button"
          class="press hit flex h-8 items-center gap-1.5 rounded-full border border-border bg-card px-3 text-[13px] font-medium select-none active:bg-secondary"
          onclick={() => save(ready)}
        >
          <Download class="size-3.5" strokeWidth={2} aria-hidden="true" />
          {saveLabel}
        </button>
      {/key}
    {/if}
  </div>
  {#if entries.some(({ status }) => status === 'unavailable')}
    <p class="mt-1 text-[13px] leading-[18px] text-danger">{t.resendFromComputer}</p>
  {/if}
{/if}

<style>
  .tile {
    border-radius: var(--radius);
    transition:
      width var(--motion-slow) var(--qb-ease),
      height var(--motion-slow) var(--qb-ease),
      transform var(--motion-slow) var(--qb-ease),
      border-radius var(--motion-slow) var(--qb-ease);
  }

  .tile::after {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 0.5px var(--border);
    pointer-events: none;
    content: '';
  }
</style>
