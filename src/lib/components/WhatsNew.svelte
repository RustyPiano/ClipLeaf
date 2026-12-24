<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { i18n } from '$lib/i18n';
  import { guide } from '$lib/i18n/guide';
  import { userError } from '$lib/utils/user-error';
  import { ChevronRight } from 'lucide-svelte';
  import type { HighlightSetting } from '$lib/types';
  import Button from './ui/Button.svelte';

  let { onClose, highlight }: { onClose?: () => void; highlight?: HighlightSetting } = $props();

  const labels = $derived(guide[i18n.locale]);
  let errorMessage = $state('');
  let dialog: HTMLDialogElement;

  function showDialog(element: HTMLDialogElement) {
    dialog = element;
    element.showModal();
    element.querySelector<HTMLButtonElement>('[data-dismiss]')?.focus();
  }

  async function openReleases() {
    errorMessage = '';
    try {
      await invoke('open_url', { url: 'https://github.com/RustyPiano/ClipLeaf/releases' });
      dialog?.close();
    } catch (error) {
      errorMessage = userError(error);
    }
  }
</script>

{#snippet features()}
  <section>
    <h3 class="mb-1.5 text-sm font-semibold">ClipLeaf 3.0</h3>
    <ul class="list-disc space-y-1.5 pl-4 text-[13px] leading-relaxed text-muted-foreground">
      {#each labels.features as [title, description] (title)}
        <li><strong class="font-medium text-foreground">{title}</strong> {description}</li>
      {/each}
    </ul>
  </section>
{/snippet}

{#snippet footer()}
  {#if errorMessage}
    <p class="mb-3 text-xs text-destructive" role="alert">{errorMessage}</p>
  {/if}
  <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
    <button
      type="button"
      class="text-xs text-muted-foreground hover:underline"
      onclick={openReleases}
    >
      {labels.allReleases}
    </button>
    {#if onClose}
      <Button size="sm" class="ml-auto" data-dismiss onclick={() => dialog.close()}>
        {labels.gotIt}
      </Button>
    {/if}
  </div>
{/snippet}

{#if onClose}
  <dialog
    aria-labelledby="whats-new-title"
    class="m-auto max-h-[calc(100%-2rem)] w-[calc(100%-2rem)] max-w-md flex-col rounded-xl border border-border bg-card p-5 text-card-foreground shadow-lg backdrop:bg-black/25 open:flex"
    onclose={onClose}
    {@attach showDialog}
  >
    <h2 id="whats-new-title" class="text-base font-semibold">
      {labels.whatsNew}
    </h2>
    <div class="my-4 min-h-0 flex-1 overflow-y-auto">{@render features()}</div>
    {@render footer()}
  </dialog>
{:else}
  <details
    class="group rounded-xl border border-border bg-card text-card-foreground"
    {@attach highlight?.(labels.whatsNew)}
  >
    <summary
      class="settings-no-press flex cursor-pointer list-none items-center justify-between gap-2 px-4 py-3.5 text-sm font-medium sm:px-5"
    >
      <span>{labels.whatsNew}</span>
      <ChevronRight
        class="h-4 w-4 shrink-0 text-muted-foreground transition-transform duration-150 group-open:rotate-90"
        aria-hidden="true"
      />
    </summary>
    <div class="border-t border-border px-4 pb-4 sm:px-5">
      <div class="my-4">{@render features()}</div>
      {@render footer()}
    </div>
  </details>
{/if}
