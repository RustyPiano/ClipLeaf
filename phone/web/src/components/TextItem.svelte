<script lang="ts">
  import { Check, Copy } from 'lucide-svelte';
  import type { Entry } from '../lib/types';
  import { t } from '../lib/i18n';
  import { statusText } from '../lib/status';

  let {
    entry,
    expanded,
    onexpand,
    onretry,
  }: {
    entry: Entry;
    expanded: boolean;
    onexpand: () => void;
    onretry?: (id: string) => void;
  } = $props();

  const maxLength = 1000;
  const maxLines = 30;

  let copyResult = $state<'copied' | 'failed' | null>(null);
  let resetTimer = 0;

  const ours = $derived(entry.from === 'phone');
  const text = $derived(entry.text ?? '');
  const opening = $derived.by(() => {
    const start = text.slice(0, maxLength).split('\n').slice(0, maxLines).join('\n');
    return start.replace(/[\ud800-\udbff]$/, '');
  });
  const long = $derived(opening.length < text.length);

  async function copy() {
    clearTimeout(resetTimer);
    try {
      await navigator.clipboard.writeText(text);
      copyResult = 'copied';
    } catch {
      copyResult = 'failed';
    }
    resetTimer = window.setTimeout(() => (copyResult = null), 1600);
  }
</script>

<article
  class={[
    'flex max-w-full flex-wrap items-end justify-end gap-x-2.5 rounded-[1.125rem] border',
    ours
      ? 'border-transparent bg-bubble px-3.5 py-2 text-bubble-foreground'
      : 'border-border bg-card py-1.5 pr-1.5 pl-3.5',
  ]}
>
  {#if ours || entry.status === 'done'}
    <p
      class={[
        'min-w-0 grow text-base leading-6 [overflow-wrap:anywhere] whitespace-pre-wrap select-text',
        !ours && 'py-1',
      ]}
    >
      {long && !expanded ? opening + '…' : text}
    </p>
    {#if long && !expanded}
      <button
        type="button"
        class={[
          'hit mr-auto h-8 text-[15px] font-medium underline-offset-4 active:underline',
          ours ? 'text-bubble-foreground' : 'text-foreground',
        ]}
        onclick={onexpand}
      >
        {t.showAll}
      </button>
    {/if}
    {#if !ours}
      <button
        type="button"
        class="press hit grid h-8 shrink-0 place-items-center rounded-full bg-secondary px-3 text-[13px] font-medium whitespace-nowrap select-none *:[grid-area:1/1] active:bg-secondary-pressed"
        onclick={copy}
      >
        <span class={['label', copyResult && 'gone']}>
          <Copy class="size-3.5" strokeWidth={2} aria-hidden="true" />
          {t.copy}
        </span>
        <span class={['label', copyResult !== 'copied' && 'gone']}>
          <Check class="size-3.5" strokeWidth={2.5} aria-hidden="true" />
          {t.copied}
        </span>
        <span
          class={[
            'label absolute -right-3 h-8 rounded-full bg-secondary px-3 text-danger',
            copyResult !== 'failed' && 'gone',
          ]}
        >
          {t.copyFailed}
        </span>
      </button>
    {/if}
  {:else}
    <p class="py-1 pr-2 text-[15px] leading-6 text-danger">{statusText(entry, true)}</p>
    {#if entry.status === 'failed' && onretry}
      <button
        type="button"
        class="press hit h-8 rounded-full bg-secondary px-3.5 text-[13px] font-medium active:bg-secondary-pressed"
        onclick={() => onretry(entry.id)}
      >
        {t.retry}
      </button>
    {/if}
  {/if}
</article>

<style>
  .label {
    display: flex;
    align-items: center;
    gap: 0.3125rem;
    transition:
      opacity var(--motion-fast),
      visibility var(--motion-fast);
  }

  .gone {
    visibility: hidden;
    opacity: 0;
  }
</style>
