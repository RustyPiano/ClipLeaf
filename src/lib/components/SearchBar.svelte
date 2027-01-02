<script lang="ts">
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { onMount, type Snippet } from 'svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { i18n } from '$lib/i18n';
  import { fade } from '$lib/motion';
  import { Loader2, Search, X } from 'lucide-svelte';
  import { listen } from '@tauri-apps/api/event';
  import { invoke } from '@tauri-apps/api/core';
  import { SEARCH_INPUT_ID } from '$lib/constants';
  import { isWindows } from '$lib/utils/platform';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import ClipTag, { clipTag } from './quickbar/ClipTag.svelte';

  let {
    activeId,
    expanded,
    controls,
  }: { activeId?: string; expanded: boolean; controls: Snippet } = $props();
  const history = $derived(clipboardStore.copyHistory);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const SEARCH_DEBOUNCE_MS = 30;

  const t = $derived(i18n.t);
  const source = $derived(clipboardStore.sourceApp);
  const icon = $derived(source && appIconStore.get(source));

  const placeholder = $derived.by(() => {
    const count = source ? 0 : clipboardStore.displayCount;
    if (i18n.locale === 'zh-CN') return count ? `搜索 ${count} 条` : '搜索';
    return count ? `Search ${count} ${count === 1 ? 'item' : 'items'}` : 'Search';
  });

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
  <header class="qb-header">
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
      class="qb-search h-8 min-w-0 flex-1 truncate text-[14px] text-muted-foreground caret-transparent"
      {@attach (el) => el.focus({ preventScroll: true })}
    />
    {@render controls()}
  </header>
{:else}
  <header class="qb-header">
    {#if !source}
      {#if slow}
        <Loader2 class="size-4 shrink-0 animate-spin" />
      {:else}
        <Search class="size-4 shrink-0" />
      {/if}
    {/if}
    <div class="query flex h-8 items-center">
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
        {placeholder}
        spellcheck={false}
        autocomplete="off"
        value={clipboardStore.searchQuery}
        oninput={handleInput}
        oncompositionstart={handleCompositionStart}
        oncompositionend={handleCompositionEnd}
        class="qb-search h-full min-w-0 flex-1 text-[16px] placeholder-shown:text-ellipsis"
      />

      {#if clipboardStore.searchQuery}
        <button
          transition:fade
          type="button"
          class="pressable flex size-6 shrink-0 items-center justify-center rounded-md text-muted-foreground/60 hover:bg-accent hover:text-foreground"
          onclick={clearSearch}
          data-tip={t.clear}
          aria-label={t.clear}
        >
          <X class="h-4 w-4" />
        </button>
      {/if}
    </div>
    {#if source}
      <button
        in:fade
        type="button"
        class="source"
        class:has-icon={!!icon || slow}
        aria-label={i18n.format(t.clearSourceFilter, { app: source })}
        data-tip={i18n.format(t.clearSourceFilter, { app: source })}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => clipboardStore.setFilter(clipboardStore.filter, null)}
      >
        {#if slow}
          <Loader2 class="size-4 shrink-0 animate-spin" />
        {:else if icon}
          <img src={icon} alt="" draggable="false" class="size-4 shrink-0" />
        {/if}
        <span class="truncate">{source}</span>
        <X size={13} class="shrink-0 text-muted-foreground" />
      </button>
    {/if}
    {@render controls()}
  </header>
{/if}

<style>
  .qb-header {
    container-type: inline-size;
    display: flex;
    flex: none;
    align-items: center;
    height: 54px;
    gap: 10px;
    padding: 4px 8px 0 18px;
    color: var(--muted-foreground);
  }

  .query {
    flex: 1 1 100px;
    min-width: 72px;
  }

  .source {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 6px 0 7px;
    max-width: min(32%, 134px);
    min-width: 54px;
    height: 28px;
    border-radius: 8px;
    background: var(--qb-selection);
    color: var(--foreground);
    font-size: 13px;
  }

  :global([data-os='win']) .source {
    border-radius: 4px;
  }

  .source:hover {
    background: var(--qb-hover);
  }
  @media (width < 740px) {
    .qb-header {
      gap: 6px;
      padding-inline: 12px 6px;
    }
  }
  @container (width < 315px) {
    .qb-header :global(.qb-control) {
      width: 26px;
    }
    .source {
      gap: 3px;
      padding-inline: 5px;
    }
    .source.has-icon {
      min-width: 0;
      flex: none;
    }
    .source.has-icon span {
      display: none;
    }
  }
</style>
