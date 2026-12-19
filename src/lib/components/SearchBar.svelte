<script lang="ts">
  import { slidingIndicator } from '$lib/components/quickbar/sliding-indicator';
  import { onMount } from 'svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { i18n } from '$lib/i18n';
  import { Loader2, Search, X } from 'lucide-svelte';
  import { listen } from '@tauri-apps/api/event';
  import { invoke } from '@tauri-apps/api/core';
  import { SEARCH_INPUT_ID } from '$lib/constants';
  import { isWindows } from '$lib/utils/platform';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { selectionStore, type QuickBarPanel } from '$lib/stores/selection.svelte';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import ClipTag, { clipTag } from './quickbar/ClipTag.svelte';

  let {
    activeId,
    expanded,
    resetPanel,
  }: { activeId?: string; expanded: boolean; resetPanel: (panel: QuickBarPanel) => void } =
    $props();
  const history = $derived(clipboardStore.copyHistory);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const SEARCH_DEBOUNCE_MS = 30;

  const t = $derived(i18n.t);

  let slow = $state(false);
  $effect(() => {
    if (!clipboardStore.interactionPending) return;
    const timer = setTimeout(() => (slow = true), 150);
    return () => {
      clearTimeout(timer);
      slow = false;
    };
  });
  let debounceTimer: ReturnType<typeof setTimeout>;
  let isComposing = false;
  let discardComposition = false;

  function applySearchInput(value: string) {
    if (!value.trim()) {
      clearTimeout(debounceTimer);
      void clipboardStore.clearSearch();
      return;
    }

    clipboardStore.setSearchQuery(value);
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      void clipboardStore.search(value);
    }, SEARCH_DEBOUNCE_MS);
  }

  function handleInput(event: Event) {
    if (discardComposition) {
      return;
    }
    const target = event.target as HTMLInputElement;
    if (isComposing) {
      clearTimeout(debounceTimer);
      clipboardStore.setSearchQuery(target.value, false);
      return;
    }

    applySearchInput(target.value);
  }

  function handleCompositionStart() {
    discardComposition = false;
    isComposing = true;
    clearTimeout(debounceTimer);
  }

  function handleCompositionEnd(event: Event) {
    isComposing = false;
    if (discardComposition) {
      return;
    }
    applySearchInput((event.target as HTMLInputElement).value);
  }

  function clearSearch() {
    applySearchInput('');
    document.getElementById(SEARCH_INPUT_ID)?.focus();
  }

  function reportSearchFocus() {
    if (!isWindows) return;
    queueMicrotask(() => {
      const focused = document.hasFocus() && document.activeElement?.id === SEARCH_INPUT_ID;
      void invoke('set_quickbar_search_focus', { focused }).catch((error) =>
        toastStore.add(userError(error), 'error')
      );
    });
  }

  onMount(() => {
    const unlisteners: (() => void)[] = [];
    let disposed = false;
    for (const subscription of [
      listen('quickbar-hidden', () => {
        discardComposition = isComposing;
        isComposing = false;
        clearTimeout(debounceTimer);
      }),
      listen('quickbar-opened', () => {
        discardComposition = false;
      }),
    ])
      void subscription.then((stop) => (disposed ? stop() : unlisteners.push(stop)));
    if (isWindows) {
      window.addEventListener('focus', reportSearchFocus);
      window.addEventListener('blur', reportSearchFocus);
      document.addEventListener('focusin', reportSearchFocus);
      document.addEventListener('focusout', reportSearchFocus);
    }
    return () => {
      disposed = true;
      clearTimeout(debounceTimer);
      unlisteners.forEach((stop) => stop());
      if (isWindows) {
        window.removeEventListener('focus', reportSearchFocus);
        window.removeEventListener('blur', reportSearchFocus);
        document.removeEventListener('focusin', reportSearchFocus);
        document.removeEventListener('focusout', reportSearchFocus);
      }
    };
  });
</script>

{#if history}
  <header class="qb-header flex flex-none items-center gap-2.5 px-4 py-1.5">
    <ClipTag
      tag={clipTag(history.anchor)}
      backLabel={clipboardStore.historyBackLabel}
      close={() => clipboardStore.leaveCopyHistory()}
    />
    <input
      id={SEARCH_INPUT_ID}
      readonly
      role="combobox"
      aria-haspopup="grid"
      aria-expanded={expanded}
      aria-controls={expanded ? 'clipboard-results' : undefined}
      aria-activedescendant={activeId ? `clip-item-${activeId}` : undefined}
      aria-label={labels.copyOrder}
      value={labels.copyOrder}
      class="qb-search h-10 min-w-0 flex-1 truncate text-[14px] text-muted-foreground caret-transparent"
      {@attach (el) => el.focus({ preventScroll: true })}
    />
  </header>
{:else}
  <header
    class="qb-header flex flex-none items-center gap-2 px-3 py-1.5"
    inert={!clipboardStore.onboardingCompleted}
  >
    <div class="min-w-0 flex-1" class:mr-12={clipboardStore.keepOpen}>
      <div class="relative flex w-full items-center">
        <div
          class="pointer-events-none flex flex-none items-center pl-1 pr-2.5 text-muted-foreground/70"
        >
          {#if slow}
            <Loader2 class="h-4 w-4 animate-spin" />
          {:else}
            <Search class="h-4 w-4" />
          {/if}
        </div>

        <input
          id={SEARCH_INPUT_ID}
          type="text"
          role="combobox"
          aria-haspopup="grid"
          aria-label={t.searchPlaceholder}
          aria-controls={expanded ? 'clipboard-results' : undefined}
          aria-expanded={expanded}
          aria-activedescendant={activeId ? `clip-item-${activeId}` : undefined}
          aria-autocomplete="list"
          placeholder={t.searchPlaceholder}
          value={clipboardStore.searchQuery}
          oninput={handleInput}
          oncompositionstart={handleCompositionStart}
          oncompositionend={handleCompositionEnd}
          class="qb-search h-10 w-full pr-7 text-[14px]"
        />

        {#if clipboardStore.searchQuery}
          <button
            type="button"
            class="absolute right-0.5 flex h-6 w-6 items-center justify-center rounded-md text-muted-foreground/60 hover:bg-accent hover:text-foreground"
            onclick={clearSearch}
            title={t.clear}
            aria-label={t.clear}
          >
            <X class="h-4 w-4" />
          </button>
        {/if}
      </div>
    </div>
    <div
      {@attach slidingIndicator}
      class="qb-tabs flex h-8 flex-none gap-0.5 rounded-lg p-0.5"
      aria-label={t.switchPanel}
    >
      <button
        type="button"
        class="rounded-md px-2.5 text-xs font-medium"
        aria-pressed={selectionStore.panel === 'recent'}
        onclick={() => resetPanel('recent')}
      >
        {t.history}
      </button>
      <button
        type="button"
        class="flex items-center gap-1.5 rounded-md px-2.5 text-xs font-medium"
        aria-pressed={selectionStore.panel === 'pinned'}
        onclick={() => resetPanel('pinned')}
      >
        <span>{t.pinned}</span>
        {#if clipboardStore.pinnedItems.length > 0}
          <span
            class="text-[11px] font-normal tabular-nums text-muted-foreground"
            data-pinned-count
          >
            {clipboardStore.pinnedItems.length}
          </span>
        {/if}
      </button>
    </div>
  </header>
{/if}
