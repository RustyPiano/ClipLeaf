<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { i18n } from '$lib/i18n';
  import { guide, type FeatureId } from '$lib/i18n/guide';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { isLinux } from '$lib/utils/platform';
  import { userError } from '$lib/utils/user-error';
  import { Check, ChevronRight } from 'lucide-svelte';
  import type { HighlightSetting, SettingsUpdateResult } from '$lib/types';
  import Button from './ui/Button.svelte';

  let {
    onOpen,
    onClose,
    highlight,
  }: {
    onOpen: (feature: FeatureId) => void;
    onClose?: () => void;
    highlight?: HighlightSetting;
  } = $props();

  const pictures = import.meta.glob<string>('../../assets/whats-new/*.webp', {
    eager: true,
    import: 'default',
  });
  const suggestedLimit = 5000;

  const labels = $derived(guide[i18n.locale]);
  const limit = $derived(clipboardStore.maxHistoryItems);
  let raising = $state(false);
  let raised = $state(false);
  let limitError = $state('');
  let errorMessage = $state('');
  let dialog: HTMLDialogElement;

  function picture(feature: FeatureId, theme: 'light' | 'dark') {
    const name = feature === 'image' && isLinux ? 'annotate' : feature;
    const language = i18n.locale === 'zh-CN' ? 'zh' : 'en';
    return pictures[`../../assets/whats-new/${name}-${language}-${theme}.webp`];
  }

  function showDialog(element: HTMLDialogElement) {
    dialog = element;
    element.showModal();
    element.querySelector<HTMLButtonElement>('[data-dismiss]')?.focus();
  }

  async function raiseLimit() {
    raising = true;
    limitError = '';
    try {
      const { settings, warning } = await invoke<SettingsUpdateResult>('update_settings', {
        settings: { maxHistoryItems: suggestedLimit },
      });
      clipboardStore.maxHistoryItems = settings.maxHistoryItems;
      raised = true;
      if (warning) toastStore.add(i18n.t.historyCleanupFailed, 'info');
    } catch (error) {
      limitError = userError(error, 'saveSettingsFailed');
    } finally {
      raising = false;
    }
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
  <ul class="space-y-3">
    {#each labels.features as { id, title, description, action } (id)}
      <li class="grid grid-cols-[clamp(8rem,40%,12rem)_minmax(0,1fr)] items-center gap-4">
        <div class="overflow-hidden rounded-lg border border-border">
          {#each ['light', 'dark'] as const as theme (theme)}
            <img
              src={picture(id, theme)}
              alt=""
              width="560"
              height="350"
              loading="lazy"
              class={['h-auto w-full', theme]}
            />
          {/each}
        </div>
        <div class="min-w-0">
          <h3 class="text-sm font-semibold">{title}</h3>
          <p class="mt-1 text-[13px] leading-relaxed text-muted-foreground">{description}</p>
          {#if action}
            <Button size="sm" variant="outline" class="mt-2" onclick={() => onOpen(id)}>
              {action}
            </Button>
          {/if}
        </div>
      </li>
    {/each}
  </ul>
  {#if raised || (limit !== undefined && limit < suggestedLimit)}
    <div class="mt-4 rounded-lg bg-muted/60 px-3 py-2">
      <div class="flex min-h-8 flex-wrap items-center justify-between gap-x-4 gap-y-1">
        <p class="text-[13px]">{i18n.format(labels.historyLimit, { n: limit ?? '' })}</p>
        {#if raised}
          <p
            role="status"
            tabindex="-1"
            class="flex items-center gap-1 text-xs font-medium outline-none"
            {@attach (node) => node.focus({ preventScroll: true })}
          >
            <Check class="size-3.5 text-[var(--success-accent)]" aria-hidden="true" />
            {i18n.format(labels.limitRaised, { n: suggestedLimit })}
          </p>
        {:else}
          <Button size="sm" variant="outline" disabled={raising} onclick={raiseLimit}>
            {i18n.format(labels.raiseLimit, { n: suggestedLimit })}
          </Button>
        {/if}
      </div>
      {#if limitError}
        <p class="mt-1 text-xs text-destructive" role="alert">{limitError}</p>
      {/if}
    </div>
  {/if}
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
    class="m-auto max-h-[calc(100%-2rem)] w-[calc(100%-2rem)] max-w-2xl flex-col rounded-xl border border-border bg-card p-5 text-card-foreground shadow-lg open:flex"
    onclose={onClose}
    {@attach showDialog}
  >
    <h2 id="whats-new-title" class="text-base font-semibold">
      {labels.whatsNewTitle}
    </h2>
    <div class="-mr-5 my-4 min-h-0 flex-1 overflow-y-auto overscroll-contain pr-5">
      {@render features()}
    </div>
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

<style>
  .dark,
  :global(.dark) .light {
    display: none;
  }

  :global(.dark) .dark {
    display: block;
  }
</style>
