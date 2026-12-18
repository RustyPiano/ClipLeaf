<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { i18n } from '$lib/i18n';
  import { guide } from '$lib/i18n/guide';
  import { userError } from '$lib/utils/user-error';
  import { featuresSince } from '$lib/utils/feature-history';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { ChevronRight } from 'lucide-svelte';
  import Button from './ui/Button.svelte';

  let { onClose }: { onClose?: () => void } = $props();

  const labels = $derived(guide[i18n.locale]);
  const updates = featuresSince(localStorage.getItem('upgrade-from'));
  const releases = updates.length ? updates : featuresSince(null);
  const shortcuts = {
    actions: shortcutLabel('CommandOrControl+K'),
    key: shortcutLabel('CommandOrControl+V'),
    pause: shortcutLabel('CommandOrControl+Shift+P'),
    preview: shortcutLabel('CommandOrControl+Shift+I'),
  };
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
  <div class="my-4 space-y-4">
    {#each releases as release (release.version)}
      <section>
        <h3 class="mb-1.5 text-sm font-semibold">ClipLeaf {release.version}</h3>
        <ul class="list-disc space-y-1.5 pl-4 text-[13px] leading-relaxed text-muted-foreground">
          {#each release.features as key (key)}
            <li>{i18n.format(labels[key], shortcuts)}</li>
          {/each}
        </ul>
      </section>
    {/each}
  </div>
  {#if errorMessage}
    <p class="mb-3 text-xs text-destructive" role="alert">{errorMessage}</p>
  {/if}
  <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
    {#if releases.some((entry) => entry.version === '2.9.0')}
      <button
        type="button"
        class="text-xs text-primary hover:underline"
        onclick={() => open('clipboard')}
      >
        {labels.configureRetention}
      </button>
    {/if}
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
      {labels.whatsNew}
    </h2>
    {@render content()}
  </dialog>
{:else}
  <details
    class="group rounded-xl border border-border bg-card text-card-foreground"
    style:box-shadow="var(--settings-card-shadow)"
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
      {@render content()}
    </div>
  </details>
{/if}
