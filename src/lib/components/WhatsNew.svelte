<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { i18n } from '$lib/i18n';
  import { guide } from '$lib/i18n/guide';
  import { userError } from '$lib/utils/user-error';
  import { version } from '../../../package.json';
  import Button from './ui/Button.svelte';

  let { onClose }: { onClose?: () => void } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(guide[i18n.locale]);
  const features = $derived([
    { title: t.sequence, description: labels.sequence },
    { title: t.editContent, description: labels.edit },
    { title: labels.undoTitle, description: labels.undo },
    { title: labels.retentionTitle, description: labels.retention },
  ]);
  let errorMessage = $state('');
  let dialog: HTMLDialogElement;

  function showDialog(element: HTMLDialogElement) {
    dialog = element;
    element.showModal();
    element.querySelector<HTMLButtonElement>('[data-dismiss]')?.focus();
  }

  async function open(destination: 'clipboard' | 'releases') {
    errorMessage = '';
    try {
      if (destination === 'clipboard') {
        await invoke('open_settings_window', { tab: 'clipboard' });
      } else {
        await invoke('open_url', { url: 'https://github.com/RustyPiano/ClipLeaf/releases' });
      }
      dialog?.close();
    } catch (error) {
      errorMessage = userError(error);
    }
  }
</script>

{#snippet content()}
  <dl class="my-4 space-y-3">
    {#each features as feature (feature.title)}
      <div>
        <dt class="text-sm font-medium">{feature.title}</dt>
        <dd class="mt-0.5 text-xs leading-relaxed text-muted-foreground">{feature.description}</dd>
      </div>
    {/each}
  </dl>
  {#if errorMessage}
    <p class="mb-3 text-xs text-destructive" role="alert">{errorMessage}</p>
  {/if}
  <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
    <button
      type="button"
      class="text-xs text-primary hover:underline"
      onclick={() => open('clipboard')}
    >
      {labels.configureRetention}
    </button>
    <button
      type="button"
      class="text-xs text-muted-foreground hover:underline"
      onclick={() => open('releases')}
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
    class="m-auto max-h-[calc(100%-2rem)] w-[calc(100%-2rem)] max-w-md overflow-y-auto rounded-xl border border-border bg-card p-5 text-card-foreground shadow-lg backdrop:bg-black/25"
    onclose={onClose}
    {@attach showDialog}
  >
    <h2 id="whats-new-title" class="text-base font-semibold">
      {labels.whatsNew} · ClipLeaf {version}
    </h2>
    {@render content()}
  </dialog>
{:else}
  <details class="rounded-lg border border-border bg-card px-6 py-4 text-card-foreground">
    <summary class="cursor-pointer text-sm font-medium">
      {labels.whatsNew} · ClipLeaf {version}
    </summary>
    {@render content()}
  </details>
{/if}
