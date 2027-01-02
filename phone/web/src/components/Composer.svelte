<script lang="ts">
  import { tick } from 'svelte';
  import { ArrowUp, Plus } from 'lucide-svelte';
  import { expand, fade, motionDuration, motionEasing } from '$lib/motion';
  import { t } from '../lib/i18n';
  import type { ClosedReason } from '../lib/types';
  import { maxFile, maxText } from '../lib/link/transfer';
  import ProductLink from './ProductLink.svelte';

  let {
    value = $bindable(),
    reason,
    keyboard,
    onsendtext,
    onsendfiles,
  }: {
    value: string;
    reason?: ClosedReason;
    keyboard: boolean;
    onsendtext: (text: string) => void;
    onsendfiles: (files: File[]) => void;
  } = $props();

  let error = $state('');
  let field = $state<HTMLTextAreaElement>()!;
  let picker = $state<HTMLInputElement>()!;

  const closed = $derived(reason && t.closed[reason]);
  const ready = $derived(!closed && value.trim().length > 0);

  export function pick() {
    picker.click();
  }

  function fit() {
    field.style.height = 'auto';
    field.style.height = `${field.scrollHeight}px`;
  }

  async function send() {
    if (!ready) return;
    if (new Blob([value]).size > maxText) {
      error = t.textLimit;
      return;
    }
    error = '';
    const from = field.offsetHeight;
    onsendtext(value);
    value = '';
    await tick();
    fit();
    const to = field.offsetHeight;
    if (from === to) return;
    field.animate([{ height: `${from}px` }, { height: `${to}px` }], {
      duration: motionDuration('slow'),
      easing: motionEasing(),
    });
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229) return;
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      send();
    }
  }

  function sendFiles(files: File[]) {
    if (closed) return;
    const accepted = files.filter((file) => file.size <= maxFile);
    error = accepted.length < files.length ? t.fileLimit : '';
    if (accepted.length) onsendfiles(accepted);
  }

  function onpaste(event: ClipboardEvent) {
    const files = [...(event.clipboardData?.files ?? [])];
    if (files.length === 0) return;
    event.preventDefault();
    sendFiles(files);
  }

  function onchange() {
    sendFiles([...picker.files!]);
    picker.value = '';
  }
</script>

<footer
  class={[
    'shrink-0 border-t border-border bg-chrome pt-2 pr-[max(env(safe-area-inset-right),0.75rem)] pl-[max(env(safe-area-inset-left),0.75rem)]',
    keyboard ? 'pb-2' : 'pb-[max(env(safe-area-inset-bottom),0.5rem)]',
  ]}
>
  {#if closed}
    <div role="status" in:expand class="mx-auto max-w-2xl pt-1 text-center">
      <h2 class="text-[15px] leading-5 font-semibold">{closed.title}</h2>
      <p class="mt-1 text-sm text-balance text-muted-foreground max-[340px]:text-[13px]">
        {closed.detail}
      </p>
      <ProductLink />
    </div>
  {:else if error}
    <p role="alert" transition:expand class="mx-auto max-w-2xl pb-2 text-sm text-danger">
      {error}
    </p>
  {/if}
  {#if !closed || value}
    <div class="mx-auto flex max-w-2xl items-end gap-2" out:expand>
      <button
        type="button"
        class="press grid size-11 shrink-0 place-items-center rounded-full bg-secondary text-foreground active:bg-secondary-pressed disabled:opacity-40"
        aria-label={t.add}
        disabled={!!closed}
        onclick={pick}
      >
        <Plus class="size-[22px]" strokeWidth={1.75} aria-hidden="true" />
      </button>
      <input bind:this={picker} type="file" multiple hidden disabled={!!closed} {onchange} />
      <div
        class="relative min-h-11 min-w-0 flex-1 rounded-[1.375rem] border border-input bg-card transition-colors focus-within:border-foreground/30"
      >
        <textarea
          bind:this={field}
          bind:value
          readonly={!!closed}
          rows="1"
          autocomplete="off"
          enterkeyhint="enter"
          placeholder={t.placeholder}
          aria-label={t.placeholder}
          class="block max-h-[min(8.75rem,25cqh)] w-full resize-none appearance-none bg-transparent py-[9px] pr-12 pl-4 text-base leading-6 outline-none placeholder:text-muted-foreground/80"
          oninput={() => {
            error = '';
            fit();
          }}
          {onkeydown}
          {onpaste}></textarea>
        {#if ready}
          <button
            transition:fade={{ speed: 'fast' }}
            type="button"
            class="press group absolute -right-px -bottom-px grid size-11 place-items-center"
            aria-label={t.send}
            disabled={!ready}
            onmousedown={(event) => event.preventDefault()}
            onclick={send}
          >
            <span
              class="grid size-8 place-items-center rounded-full bg-primary text-primary-foreground"
            >
              <ArrowUp class="size-[18px]" strokeWidth={2.25} aria-hidden="true" />
            </span>
          </button>
        {/if}
      </div>
    </div>
  {/if}
</footer>
