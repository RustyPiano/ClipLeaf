<script lang="ts">
  import { fade, leaveInPlace } from '$lib/motion';
  import type { Row } from '../lib/rows';
  import { t } from '../lib/i18n';
  import { statusText } from '../lib/status';

  let { row, linked, onretry }: { row: Row; linked: boolean; onretry?: (id: string) => void } =
    $props();

  const entry = $derived(row.entries[0]);
  const failed = $derived(entry.status === 'failed' || entry.status === 'unavailable');
  const label = $derived.by(() => {
    if (row.entries.every(({ status }) => status === 'done')) return t.stored;
    return row.kind === 'text' ? statusText(entry, linked) : '';
  });
</script>

<div
  out:leaveInPlace={{ align: 'end' }}
  class="mt-1 flex h-[18px] items-center gap-2 pr-1 text-[13px] leading-[18px] whitespace-nowrap text-muted-foreground"
  data-caption
>
  <span class="grid justify-items-end *:[grid-area:1/1]">
    {#key label}
      <span transition:fade={{ speed: 'fast' }} class={failed ? 'text-danger' : undefined}>
        {label}
      </span>
    {/key}
  </span>
  {#if row.kind === 'text' && entry.status === 'failed' && onretry}
    <button
      type="button"
      class="hit font-medium text-foreground after:-inset-3! active:opacity-60"
      onclick={() => onretry(entry.id)}
    >
      {t.retry}
    </button>
  {/if}
</div>
