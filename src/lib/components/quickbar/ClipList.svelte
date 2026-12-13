<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { tick } from 'svelte';
  import { ClipboardList, Loader2, Plus, Search } from 'lucide-svelte';
  import { ROW_HEIGHT_REM } from '$lib/constants';
  import type { ClipItem } from '$lib/types';
  import { invoke } from '@tauri-apps/api/core';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { i18n } from '$lib/i18n';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import ClipboardItem from '$lib/components/ClipboardItem.svelte';
  import NewFavoriteForm from '$lib/components/NewFavoriteForm.svelte';
  import Button from '$lib/components/ui/Button.svelte';

  let {
    displayItems,
    selectedIndex,
    canReorder,
    shortcutFailed,
    focusSearch,
    openNewPinned,
    onShowRecent,
    onScroll,
  }: {
    displayItems: ClipItem[];
    selectedIndex: number;
    canReorder: boolean;
    shortcutFailed: boolean;
    focusSearch: () => void;
    openNewPinned: () => void;
    onShowRecent: () => void;
    onScroll: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const displayError = $derived(
    clipboardStore.activeSearchQuery.trim()
      ? clipboardStore.searchError
      : clipboardStore.historyError
  );
  const multiCount = $derived(selectionStore.selectedIds.size);

  let resultsScroller: HTMLDivElement | undefined = $state();
  let scrollTop = $state(0);
  let viewportHeight = $state(440);
  let rowHeight = $state(ROW_HEIGHT_REM * 16);
  const OVERSCAN = 5;
  const startIndex = $derived(
    Math.max(0, Math.min(displayItems.length - 1, Math.floor(scrollTop / rowHeight) - OVERSCAN))
  );
  const endIndex = $derived(
    Math.min(displayItems.length, Math.ceil((scrollTop + viewportHeight) / rowHeight) + OVERSCAN)
  );
  const visibleItems = $derived(displayItems.slice(startIndex, endIndex));
  const selectionOrder = $derived.by(() => {
    const positions = new Map<string, number>();
    if (multiCount > 1) {
      for (const id of selectionStore.selectedIds) {
        positions.set(id, positions.size + 1);
      }
    }
    return positions;
  });

  export function isVisible(id: string | null | undefined) {
    return !!id && visibleItems.some((item) => item.id === id);
  }

  export function scrollToTop() {
    scrollTop = 0;
    if (resultsScroller) resultsScroller.scrollTop = 0;
  }

  export function revealSelection() {
    if (!resultsScroller) return;
    const top = selectionStore.index(displayItems) * rowHeight;
    const next = Math.max(top + rowHeight - viewportHeight, Math.min(scrollTop, top));
    resultsScroller.scrollTop = next;
    scrollTop = next;
  }

  function observeScroller(element: HTMLDivElement) {
    const observer = new ResizeObserver(() => {
      viewportHeight = element.clientHeight;
      rowHeight = parseFloat(getComputedStyle(document.documentElement).fontSize) * ROW_HEIGHT_REM;
    });
    observer.observe(element);
    observer.observe(document.documentElement);
    return () => observer.disconnect();
  }

  function handleScroll() {
    onScroll();
    if (!resultsScroller) return;
    scrollTop = resultsScroller.scrollTop;
    if (
      selectionStore.panel === 'recent' &&
      resultsScroller.scrollHeight - scrollTop < viewportHeight * 3
    ) {
      void clipboardStore.loadMoreRecent();
    }
  }

  $effect.pre(() => {
    const removed = clipboardStore.lastDeleted;
    if (!removed || prefersReducedMotion.current || !resultsScroller) return;
    const row = document.getElementById('clip-item-' + removed.id);
    if (!row) return;
    const following: Element[] = [];
    for (
      let node = row.nextElementSibling;
      node?.matches('.clip-row');
      node = node.nextElementSibling
    )
      following.push(node);
    const height = row.offsetHeight;
    void tick().then(() => {
      for (const node of following) {
        if (!node.isConnected) continue;
        node.getAnimations().forEach((animation) => animation.cancel());
        node.animate([{ transform: `translateY(${height}px)` }, { transform: 'translateY(0)' }], {
          duration: 130,
          easing: 'ease-out',
        });
      }
    });
  });

  async function copyExample() {
    try {
      await invoke('copy_example');
      focusSearch();
    } catch (error) {
      toastStore.add(userError(error, 'copyFailed'), 'error');
    }
  }
</script>

{#if clipboardStore.newFavoriteOpen}
  <NewFavoriteForm
    onCreated={(id) => {
      selectionStore.selectedId = id;
      focusSearch();
    }}
    onCancel={focusSearch}
  />
{/if}

{#if (clipboardStore.isLoading || clipboardStore.interactionPending) && !displayItems.length}
  <div class="flex flex-1 items-center justify-center gap-2 text-sm text-muted-foreground">
    <span class="qb-wait inline-flex items-center gap-2">
      <Loader2 class="h-4 w-4 animate-spin" />{t.loading}
    </span>
  </div>
{:else if !displayItems.length && !clipboardStore.newFavoriteOpen}
  <div
    class="flex flex-1 flex-col items-center justify-center gap-2.5 p-5 text-center text-sm text-muted-foreground"
  >
    {#if !displayError && !clipboardStore.hasFilter && !clipboardStore.activeSearchQuery && selectionStore.panel === 'recent'}
      <ClipboardList class="h-7 w-7 opacity-60" />
    {:else}
      <Search class="h-7 w-7 opacity-60" />
    {/if}
    {#if displayError}
      <p role="alert" class="cursor-text select-text">{displayError}</p>
      <Button
        variant="outline"
        size="sm"
        onclick={() =>
          clipboardStore.activeSearchQuery
            ? clipboardStore.search(clipboardStore.activeSearchQuery)
            : clipboardStore.loadHistory()}
      >
        {t.recheck}
      </Button>
    {:else if clipboardStore.hasFilter}
      <p>{t.noFilterResults}</p>
      <Button variant="ghost" size="sm" onclick={() => clipboardStore.setFilter('all', null)}>
        {t.showAll}
      </Button>
    {:else if !clipboardStore.activeSearchQuery && selectionStore.panel === 'recent'}
      <p class="font-medium text-foreground">{t.noClipboardHistory}</p>
      {#if clipboardStore.firstLaunch && !clipActions.used && !clipboardStore.capturePaused}
        <p>{labels.first}</p>
        {#if !shortcutFailed}<p class="-mt-1 text-xs">
            {i18n.format(labels.back, {
              shortcut: shortcutLabel(clipboardStore.globalShortcut),
            })}
          </p>{/if}
        <Button variant="outline" size="sm" onclick={copyExample}>{labels.sample}</Button>
      {:else if !clipboardStore.capturePaused}
        <p class="-mt-1 text-xs">{t.emptyHistoryHint}</p>
      {/if}
    {:else}
      <p>
        {clipboardStore.activeSearchQuery ? t.noSearchResults : t.noPinnedItems}
      </p>
      {#if selectionStore.panel === 'pinned'}
        <div class="flex items-center gap-2">
          <Button variant="outline" size="sm" onclick={openNewPinned}>
            <Plus class="mr-1 h-3.5 w-3.5" />{t.newPinned}
          </Button>
          {#if clipboardStore.recentDisplayItems.length}
            <Button variant="ghost" size="sm" onclick={onShowRecent}>
              {t.history}
            </Button>
          {/if}
        </div>
      {/if}
    {/if}
  </div>
{:else if displayItems.length}
  <div
    id="clipboard-results"
    role="grid"
    aria-rowcount={displayItems.length}
    aria-colcount={multiCount ? 2 : 3}
    aria-label={selectionStore.panel === 'pinned' ? t.pinned : t.history}
    aria-multiselectable="true"
    aria-busy={clipboardStore.interactionPending}
    bind:this={resultsScroller}
    {@attach observeScroller}
    class="min-h-0 flex-1 overflow-y-auto px-2"
    onscroll={handleScroll}
  >
    <div style:height={`${startIndex * rowHeight}px`} aria-hidden="true"></div>
    {#each visibleItems as item, index (item.id)}
      {@const position = startIndex + index}
      <ClipboardItem
        {item}
        selected={position === selectedIndex}
        multiSelected={selectionStore.selectedIds.has(item.id)}
        multiSelecting={multiCount > 0}
        selectionPosition={selectionOrder.get(item.id)}
        showReorder={canReorder}
        canMoveUp={position > 0}
        canMoveDown={position < displayItems.length - 1}
        searchQuery={clipboardStore.activeSearchQuery}
        slotLabel={!multiCount && position < 9
          ? shortcutLabel(`CommandOrControl+${position + 1}`)
          : null}
        {position}
        onSelect={() => selectionStore.setSelectedIndex(position, displayItems)}
        onToggleSelect={() => selectionStore.toggleSelected(item.id)}
        onExtendSelect={() => selectionStore.extendTo(item.id, displayItems)}
        onUse={() => clipActions.useClip(item)}
        onReorder={(direction) =>
          void clipboardStore
            .reorderPinned(item.id, direction)
            .catch((error) => toastStore.add(userError(error), 'error'))}
      />
    {/each}
    <div
      style:height={`${(displayItems.length - endIndex) * rowHeight}px`}
      aria-hidden="true"
    ></div>
  </div>
{/if}
{#if clipboardStore.searchHasMore}
  <p class="px-3 py-1 text-xs text-muted-foreground" role="status">{t.searchLimit}</p>
{/if}
