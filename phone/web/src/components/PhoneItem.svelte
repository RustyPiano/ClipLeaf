<script lang="ts">
  import { Image } from 'lucide-svelte';
  import type { Entry } from '../lib/types';
  import { t } from '../lib/i18n';
  import FileGlyph from './FileGlyph.svelte';

  let {
    entry,
    linked,
    onretry,
  }: {
    entry: Entry;
    linked: boolean;
    onretry?: (id: string) => void;
  } = $props();

  const percent = $derived(entry.size > 0 ? Math.floor((entry.transferred / entry.size) * 100) : 0);
  const status = $derived.by(() => {
    switch (entry.status) {
      case 'done':
        return t.stored;
      case 'pending':
        return linked ? t.sending : t.waiting;
      case 'transferring':
        return `${t.sending} ${percent}%`;
      case 'paused':
        return t.paused;
      case 'failed':
      case 'unavailable':
        return t.sendFailed;
    }
  });
  const moving = $derived(
    entry.kind !== 'text' && (entry.status === 'transferring' || entry.status === 'paused')
  );
</script>

{#snippet state()}
  <div class="flex min-h-5 items-center gap-2 text-[13px] leading-[18px]">
    <span
      class={[
        entry.status === 'failed' || entry.status === 'unavailable'
          ? 'text-bubble-danger'
          : 'text-bubble-muted',
        'tabular-nums',
      ]}
    >
      {status}
    </span>
    {#if entry.status === 'failed' && onretry}
      <button
        type="button"
        class="-my-1 ml-auto h-7 rounded-full bg-bubble-foreground/15 px-3 text-[13px] font-medium text-bubble-foreground active:bg-bubble-foreground/25"
        onclick={() => onretry(entry.id)}
      >
        {t.retry}
      </button>
    {/if}
  </div>
  {#if moving}
    <div class="mt-2 h-[3px] overflow-hidden rounded-full bg-bubble-track" aria-hidden="true">
      <div
        class={[
          'h-full rounded-full transition-[width] duration-200',
          entry.status === 'paused' ? 'bg-bubble-muted' : 'bg-bubble-foreground',
        ]}
        style:width="{percent}%"
      ></div>
    </div>
  {/if}
{/snippet}

<article
  class={[
    'max-w-full rounded-[1.125rem] bg-bubble text-bubble-foreground',
    entry.kind === 'text' ? 'w-fit px-3.5 pt-2 pb-2.5' : 'w-[16.5rem]',
    entry.kind === 'file' && 'px-3.5 py-3',
    entry.kind === 'image' && 'p-1',
  ]}
>
  {#if entry.kind === 'text'}
    <p class="text-base leading-6 [overflow-wrap:anywhere] whitespace-pre-wrap select-text">
      {entry.text}
    </p>
    <div class="mt-1">{@render state()}</div>
  {:else if entry.kind === 'image'}
    {#if entry.url}
      <img
        src={entry.url}
        alt={entry.name}
        class="block max-h-72 w-full rounded-[0.875rem] object-cover"
      />
    {:else}
      <div
        class="grid aspect-[4/3] w-full place-items-center rounded-[0.875rem] bg-bubble-track text-bubble-muted"
      >
        <Image class="size-7" strokeWidth={1.4} aria-hidden="true" />
      </div>
    {/if}
    <div class="px-2.5 pt-1.5 pb-1.5">{@render state()}</div>
  {:else}
    <div class="flex items-center gap-3">
      <FileGlyph mime={entry.mime} name={entry.name} class="size-9 shrink-0" />
      <div class="min-w-0 flex-1">
        <p class="line-clamp-2 text-base leading-[1.375rem] font-medium break-all">{entry.name}</p>
        <div class="mt-0.5">{@render state()}</div>
      </div>
    </div>
  {/if}
</article>
