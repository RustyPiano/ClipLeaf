<script lang="ts">
  import { Check, Image } from 'lucide-svelte';
  import type { Entry } from '../lib/types';
  import { t } from '../lib/i18n';
  import { formatBytes } from '../../../../src/lib/utils/format-bytes';
  import FileGlyph from './FileGlyph.svelte';

  let { entry, onretry }: { entry: Entry; onretry?: (id: string) => void } = $props();

  let copyResult = $state<'copied' | 'failed' | null>(null);
  let shareable = $state<File | null>(null);
  let resetTimer = 0;

  const percent = $derived(entry.size > 0 ? Math.floor((entry.transferred / entry.size) * 100) : 0);
  const done = $derived(entry.status === 'done');

  $effect(() => {
    if (entry.kind !== 'image' || !done || !entry.url) return;
    let current = true;
    const { url, name, mime } = entry;
    fetch(url)
      .then((response) => response.blob())
      .then((blob) => {
        const image = new File([blob], name, { type: mime });
        if (current && navigator.canShare?.({ files: [image] })) shareable = image;
      });
    return () => {
      current = false;
    };
  });

  async function copyText() {
    clearTimeout(resetTimer);
    try {
      await navigator.clipboard.writeText(entry.text ?? '');
      copyResult = 'copied';
    } catch {
      copyResult = 'failed';
    }
    resetTimer = window.setTimeout(() => (copyResult = null), 1600);
  }

  function download() {
    if (!entry.url) throw new Error(`Entry ${entry.id} has no url`);
    const link = document.createElement('a');
    link.href = entry.url;
    link.download = entry.name;
    link.click();
  }

  async function save() {
    if (!shareable) return download();
    try {
      await navigator.share({ files: [shareable] });
    } catch (error) {
      if (!(error instanceof DOMException && error.name === 'AbortError')) throw error;
    }
  }
</script>

<article
  class={[
    'rounded-[1.125rem] border border-border bg-card p-2',
    entry.kind === 'text' ? 'w-fit min-w-[12.5rem]' : 'w-[17.5rem]',
    'max-w-full',
  ]}
>
  {#if entry.kind === 'text'}
    <p
      class="px-2 pt-1.5 pb-1 text-base leading-6 [overflow-wrap:anywhere] whitespace-pre-wrap select-text"
    >
      {entry.text}
    </p>
  {:else if entry.kind === 'image'}
    {#if done && entry.url}
      <img
        src={entry.url}
        alt={entry.name}
        class="block max-h-80 w-full rounded-xl bg-secondary object-cover"
      />
    {:else}
      <div
        class="grid aspect-[4/3] w-full place-items-center rounded-xl bg-secondary text-muted-foreground"
      >
        <Image class="size-7" strokeWidth={1.4} aria-hidden="true" />
      </div>
    {/if}
  {:else}
    <div class="flex items-center gap-3 px-2 pt-1.5 pb-1">
      <FileGlyph
        mime={entry.mime}
        name={entry.name}
        class="size-9 shrink-0 text-muted-foreground"
      />
      <div class="min-w-0">
        <p class="line-clamp-2 text-base leading-[1.375rem] font-medium break-all">{entry.name}</p>
        <p class="mt-0.5 text-[13px] leading-[18px] text-muted-foreground tabular-nums">
          {formatBytes(entry.size)}
        </p>
      </div>
    </div>
  {/if}

  <div class="mt-2">
    {#if done}
      {#if entry.kind === 'text'}
        <button type="button" class="action" onclick={copyText}>
          {#if copyResult === 'copied'}
            <Check class="size-4" strokeWidth={2.25} aria-hidden="true" />
            {t.copied}
          {:else if copyResult === 'failed'}
            {t.copyFailed}
          {:else}
            {t.copy}
          {/if}
        </button>
      {:else if entry.kind === 'image'}
        <button type="button" class="action" onclick={save}>{t.save}</button>
      {:else}
        <button type="button" class="action" onclick={download}>{t.download}</button>
      {/if}
    {:else if entry.status === 'unavailable'}
      <p class="px-2 pb-1 text-sm text-danger">{t.resendFromComputer}</p>
    {:else if entry.status === 'failed'}
      <div class="flex h-11 items-center justify-between gap-3 pr-1 pl-2">
        <span class="text-sm text-danger">{t.receiveFailed}</span>
        {#if onretry}
          <button
            type="button"
            class="h-8 rounded-full bg-secondary px-3.5 text-sm font-medium active:bg-secondary-pressed"
            onclick={() => onretry(entry.id)}
          >
            {t.retry}
          </button>
        {/if}
      </div>
    {:else}
      <div class="flex h-11 flex-col justify-center gap-2 px-2">
        <div
          class="flex items-baseline justify-between text-[13px] leading-4 text-muted-foreground"
        >
          <span>{entry.status === 'paused' ? t.paused : t.receiving}</span>
          <span class="tabular-nums">{percent}%</span>
        </div>
        <div class="h-1 overflow-hidden rounded-full bg-track" aria-hidden="true">
          <div
            class={[
              'h-full rounded-full transition-[width] duration-200',
              entry.status === 'paused' ? 'bg-muted-foreground/40' : 'bg-foreground/75',
            ]}
            style:width="{percent}%"
          ></div>
        </div>
      </div>
    {/if}
  </div>
</article>

<style>
  .action {
    display: flex;
    height: 2.75rem;
    width: 100%;
    align-items: center;
    justify-content: center;
    gap: 0.375rem;
    border-radius: 0.75rem;
    background: var(--secondary);
    color: var(--foreground);
    font-size: 15px;
    font-weight: 500;
    user-select: none;
    -webkit-user-select: none;
  }

  .action:active {
    background: var(--secondary-pressed);
  }

  @media (hover: hover) {
    .action:hover {
      background: var(--secondary-pressed);
    }
  }
</style>
