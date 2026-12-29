<script lang="ts">
  import { motionDuration, motionEasing } from '$lib/motion';
  import Swap from '$lib/components/ui/Swap.svelte';
  import { quickbarShortcuts } from '$lib/utils/quickbar-shortcuts';
  import { prefersReducedMotion } from 'svelte/motion';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { tick, untrack } from 'svelte';
  import { ClipboardList, Loader2, Plus, Search, Star } from 'lucide-svelte';
  import { ROW_HEIGHT_REM } from '$lib/constants';
  import type { Action } from '$lib/actions';
  import type { ClipItem } from '$lib/types';
  import { invoke } from '@tauri-apps/api/core';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { i18n } from '$lib/i18n';
  import { createHighlight } from './highlight';
  import { getNow } from '$lib/utils/now.svelte';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import ClipboardItem from '$lib/components/ClipboardItem.svelte';
  import NewFavoriteForm from '$lib/components/NewFavoriteForm.svelte';
  import Button from '$lib/components/ui/Button.svelte';

  let {
    displayItems,
    onUse,
    selectedIndex,
    previewTransferId,
    canReorder,
    showPreview,
    featured,
    onAction,
    onReordered,
    shortcutFailed,
    focusSearch,
    openNewPinned,
    cancelNewPinned,
    onShowRecent,
    menuId,
    onMenu,
    suggestMenu,
  }: {
    displayItems: ClipItem[];
    onUse: (item: ClipItem, position: number) => void;
    selectedIndex: number;
    previewTransferId?: string;
    canReorder: boolean;
    showPreview: boolean;
    featured: Action[];
    onAction: (action: Action) => void;
    onReordered: () => void;
    shortcutFailed: boolean;
    focusSearch: () => void;
    openNewPinned: () => void;
    cancelNewPinned: () => void;
    onShowRecent: () => void;
    menuId?: string;
    suggestMenu: boolean;
    onMenu: (position: number) => void;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const displayError = $derived(
    clipboardStore.activeSearchQuery.trim()
      ? clipboardStore.searchError
      : clipboardStore.historyError
  );
  const history = $derived(clipboardStore.copyHistory);
  const multiCount = $derived(selectionStore.selectedIds.size);

  const highlight = createHighlight();
  let indicatorMove: Animation | undefined;

  let resultsScroller: HTMLDivElement | undefined = $state();
  let scrollTop = $state(0);
  export { scrollTop };
  let viewportWidth = $state(0);
  let viewportHeight = $state(440);
  let rowHeight = $state(ROW_HEIGHT_REM * 16);
  const OVERSCAN = 4;
  const DAY_HEIGHT = 30;
  const gallery = $derived(!history && showPreview && clipboardStore.activeFilter.type === 'image');
  const itemHeight = $derived(gallery ? 120 : rowHeight);
  const listInset = $derived(gallery ? 6 : 4);
  const today = $derived(new Date(getNow()).setHours(0, 0, 0, 0));
  const dayByRow = $derived.by(() => {
    if (
      gallery ||
      history ||
      clipboardStore.displayQuery ||
      clipboardStore.displayPanel === 'pinned'
    )
      return [];
    const dates: { start: number; midnight: number; number: number }[] = [];
    let midnight = today;
    let section;
    let number = 0;
    for (let index = 0; index < displayItems.length; index++) {
      const ms = displayItems[index].timestamp * 1000;
      if (ms < midnight) {
        midnight = new Date(ms).setHours(0, 0, 0, 0);
        section = { start: index, midnight, number: ++number };
      }
      if (section) dates[index] = section;
    }
    return dates;
  });

  function dayLabel(midnight: number) {
    const current = new Date(today);
    const year = current.getFullYear();
    if (midnight === current.setDate(current.getDate() - 1)) return t.yesterday;
    const date = new Date(midnight);
    return date.toLocaleDateString(i18n.locale, {
      month: 'short',
      day: 'numeric',
      year: date.getFullYear() === year ? undefined : 'numeric',
    });
  }

  function rowTop(index: number) {
    if (gallery) return Math.floor(index / 2) * itemHeight;
    return index * rowHeight + (dayByRow[index]?.number ?? 0) * DAY_HEIGHT;
  }

  function dayTop(day: { start: number }) {
    return rowTop(day.start) - DAY_HEIGHT;
  }

  function firstRow(offset: number) {
    if (gallery) return 2 * Math.floor(offset / itemHeight);
    if (!dayByRow.length) return Math.floor(offset / rowHeight);
    let low = 0;
    let high = displayItems.length;
    while (low < high) {
      const mid = (low + high) >>> 1;
      if (rowTop(mid) + rowHeight <= offset) low = mid + 1;
      else high = mid;
    }
    return low;
  }

  const startIndex = $derived(
    Math.max(0, Math.min(displayItems.length, firstRow(scrollTop)) - OVERSCAN)
  );
  const endIndex = $derived(
    Math.min(
      displayItems.length,
      firstRow(scrollTop + viewportHeight) + OVERSCAN + (gallery ? 2 : 1)
    )
  );
  const firstDay = $derived(dayByRow[startIndex]);
  const leadingSpace = $derived(rowTop(startIndex) - (firstDay ? DAY_HEIGHT : 0));
  const topDay = $derived(dayByRow[firstRow(scrollTop)]);
  const dayPinned = $derived(!!topDay && scrollTop > dayTop(topDay));
  const trailingSpace = $derived(rowTop(displayItems.length - 1) - rowTop(endIndex - 1));
  const visibleItems = $derived(displayItems.slice(startIndex, endIndex));
  let modifier = $state(false);
  let drag = $state.raw<{
    item: ClipItem;
    pointer: number;
    from: number;
    offset: number;
    top: number;
    bottom: number;
    initialScroll: number;
  }>();
  let pointerY = $state(0);
  const dragTop = $derived(
    drag
      ? scrollTop +
          Math.max(0, Math.min(viewportHeight - rowHeight, pointerY - drag.top - drag.offset))
      : 0
  );
  const target = $derived(Math.min(displayItems.length - 1, Math.round(dragTop / rowHeight)));
  const rows = $derived.by(() => {
    const rendered = visibleItems.map((item, index) => ({ item, position: startIndex + index }));
    if (
      drag &&
      displayItems[drag.from]?.id === drag.item.id &&
      (drag.from < startIndex || drag.from >= endIndex)
    )
      rendered.push({ item: drag.item, position: drag.from });
    return rendered;
  });

  function shiftFor(position: number) {
    if (!drag) return 0;
    if (position > drag.from && position <= target) return -rowHeight;
    if (position < drag.from && position >= target) return rowHeight;
    return 0;
  }

  export function isReordering() {
    return !!drag;
  }

  export function cancelReorder() {
    if (drag && resultsScroller) {
      resultsScroller.scrollTop = drag.initialScroll;
      scrollTop = resultsScroller.scrollTop;
    }
    endReorder();
  }

  function endReorder() {
    if (!drag) return;
    if (resultsScroller?.hasPointerCapture(drag.pointer))
      resultsScroller.releasePointerCapture(drag.pointer);
    drag = undefined;
  }

  function beginReorder(item: ClipItem, from: number, press: PointerEvent, event: PointerEvent) {
    if (!resultsScroller) return;
    const bounds = resultsScroller.getBoundingClientRect();
    const top = bounds.top + listInset;
    resultsScroller.setPointerCapture(event.pointerId);
    selectionStore.setSelectedIndex(from, displayItems);
    drag = {
      item,
      from,
      pointer: event.pointerId,
      top,
      bottom: bounds.bottom - listInset,
      initialScroll: resultsScroller.scrollTop,
      offset: press.clientY - top + resultsScroller.scrollTop - from * rowHeight,
    };
    moveReorder(event);
  }

  function moveReorder(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointer) return;
    if (!(event.buttons & 1)) return cancelReorder();
    if (
      event.clientX < 0 ||
      event.clientX >= window.innerWidth ||
      event.clientY < 0 ||
      event.clientY >= window.innerHeight
    ) {
      const { item } = drag;
      cancelReorder();
      void clipActions.drag(item);
      return;
    }
    pointerY = event.clientY;
  }

  async function dropReorder(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointer) return;
    pointerY = event.clientY;
    const { item, from } = drag;
    const to = target;
    endReorder();
    if (from === to || !canReorder) return;
    const after = to === 0 ? null : displayItems[to > from ? to : to - 1].id;
    try {
      await clipboardStore.movePinned(item.id, after);
      onReordered();
    } catch (error) {
      toastStore.add(userError(error), 'error');
      revealSelection();
    }
  }

  $effect(() => {
    const current = drag;
    const scroller = resultsScroller;
    if (!current) return;
    if (!scroller || !canReorder || displayItems[current.from]?.id !== current.item.id)
      return cancelReorder();
    let last = performance.now();
    const scroll = (now: number) => {
      if (current !== drag) return;
      const edge = Math.min(40, rowHeight / 2);
      const delta =
        Math.min(0, pointerY - current.top - edge) + Math.max(0, pointerY - current.bottom + edge);
      if (delta) {
        scroller.scrollTop +=
          Math.max(-1, Math.min(1, delta / edge)) * Math.min(now - last, 32) * 0.8;
        scrollTop = scroller.scrollTop;
      }
      last = now;
      frame = requestAnimationFrame(scroll);
    };
    let frame = requestAnimationFrame(scroll);

    return () => cancelAnimationFrame(frame);
  });

  const selectionOrder = $derived.by(() => {
    const positions = new Map<string, number>();
    for (const id of selectionStore.selectedIds) {
      positions.set(id, positions.size + 1);
    }
    return positions;
  });

  export function rowInView(index: number) {
    const top = rowTop(index);
    return top < scrollTop + viewportHeight && top + itemHeight > scrollTop;
  }

  export function isVisible(id: string | null | undefined) {
    return !!id && visibleItems.some((item) => item.id === id);
  }

  let savedScroll: number | null = null;
  $effect(() => {
    const current = history;
    const loading = current?.loading;
    untrack(() => {
      if (current) {
        savedScroll ??= scrollTop;
        if (!loading && resultsScroller) {
          const center = (selectedIndex + 0.5) * rowHeight;
          resultsScroller.scrollTop = center + listInset - resultsScroller.clientHeight / 2;
          scrollTop = resultsScroller.scrollTop;
        }
      } else if (savedScroll !== null) {
        if (resultsScroller) resultsScroller.scrollTop = savedScroll;
        scrollTop = resultsScroller?.scrollTop ?? 0;
        savedScroll = null;
        focusSearch();
      }
    });
  });

  export function scrollToTop() {
    savedScroll = null;
    scrollTop = 0;
    if (resultsScroller) resultsScroller.scrollTop = 0;
  }

  export function revealSelection() {
    if (!resultsScroller) return;
    const index = selectionStore.index(displayItems);
    const top = rowTop(index);
    const inset = dayByRow[index] ? DAY_HEIGHT : 0;
    const next = Math.max(top + itemHeight - viewportHeight, Math.min(scrollTop, top - inset));
    resultsScroller.scrollTop = next;
    scrollTop = resultsScroller.scrollTop;
  }

  async function loadNewer() {
    const current = history;
    if (!current) return;
    const count = await current.loadMore('newer');
    if (!count) return;
    await tick();
    if (current !== history || !resultsScroller) return;
    scrollTop += count * rowHeight;
    resultsScroller.scrollTop = scrollTop;
  }

  export function moveHorizontal(delta: number) {
    if (!gallery || !displayItems.length) return false;
    const next = selectedIndex + delta;
    if (
      next < 0 ||
      next >= displayItems.length ||
      Math.floor(next / 2) !== Math.floor(selectedIndex / 2)
    )
      return false;
    selectionStore.setSelectedIndex(next, displayItems);
    revealSelection();
    return true;
  }

  export function jump(key: string) {
    const next =
      key === 'Home'
        ? 0
        : key === 'End'
          ? displayItems.length - 1
          : selectedIndex + (key === 'PageUp' ? -8 : 8);
    selectionStore.setSelectedIndex(next, displayItems);
    revealSelection();
  }

  export function move(delta: number, extend: boolean) {
    if (history) {
      const next = selectedIndex + delta;
      if (next < 10) void loadNewer();
      if (next >= displayItems.length - 10) void history.loadMore('older');
      if ((next < 0 && history.hasNewer) || (next >= displayItems.length && history.hasOlder))
        return;
      selectionStore.setSelectedIndex(next, displayItems);
    } else {
      if (extend) selectionStore.extendSelection(delta, displayItems);
      else if (gallery) {
        const next = selectedIndex + 2 * delta;
        if (next >= 0 && next < displayItems.length)
          selectionStore.setSelectedIndex(next, displayItems);
      } else selectionStore.setSelectedIndex(selectedIndex + delta, displayItems);
      if (
        selectionStore.panel === 'recent' &&
        selectionStore.index(displayItems) >= displayItems.length - 10
      )
        void clipboardStore.loadMoreRecent();
    }
    revealSelection();
  }

  function observeScroller(element: HTMLDivElement) {
    const observer = new ResizeObserver(() => {
      if (!element.clientHeight) return;
      viewportHeight = element.clientHeight - 2 * listInset;
      viewportWidth = element.clientWidth;
      rowHeight = parseFloat(getComputedStyle(document.documentElement).fontSize) * ROW_HEIGHT_REM;
    });
    observer.observe(element);
    observer.observe(document.documentElement);
    return () => observer.disconnect();
  }

  function handleScroll() {
    if (!resultsScroller?.clientHeight) return;
    scrollTop = resultsScroller.scrollTop;
    const nearEnd = resultsScroller.scrollHeight - scrollTop < viewportHeight * 3;
    if (history) {
      if (scrollTop < viewportHeight * 2) void loadNewer();
      if (nearEnd) void history.loadMore('older');
    } else if (selectionStore.panel === 'recent' && nearEnd) {
      void clipboardStore.loadMoreRecent();
    }
  }

  function collapse(row: HTMLElement) {
    const duration = motionDuration('base');
    if (!duration) return;
    const copy = row.cloneNode(true) as HTMLElement;
    copy.removeAttribute('id');
    copy.removeAttribute('role');
    copy.inert = true;
    copy.setAttribute('aria-hidden', 'true');
    copy.classList.remove('clip-row');
    Object.assign(copy.style, {
      position: 'absolute',
      left: row.offsetLeft + 'px',
      top: row.offsetTop + 'px',
      width: row.offsetWidth + 'px',
      overflow: 'hidden',
    });
    row.parentElement!.append(copy);
    const animation = copy.animate(
      [
        { height: rowHeight + 'px', opacity: 1 },
        { height: '0px', opacity: 0 },
      ],
      { duration, easing: motionEasing() }
    );
    animation.oncancel = animation.onfinish = () => copy.remove();
  }

  let previousOrder = '';
  let previousDelete = clipboardStore.lastDeleted;
  $effect.pre(() => {
    const removed = clipboardStore.lastDeleted;
    const deleting = !!removed && removed !== previousDelete && !gallery;
    const order = canReorder ? displayItems.map((item) => item.id).join('/') : '';
    const reordered = previousOrder && order && order !== previousOrder && !drag;
    previousOrder = order;
    previousDelete = removed;
    if (!clipboardStore.quickbarOpen || prefersReducedMotion.current || !resultsScroller) {
      modifier = false;
      return;
    }
    if ((!deleting && !reordered) || clipboardStore.interactionPending) return;
    const rows = resultsScroller.querySelectorAll<HTMLElement>('.clip-row');
    if (deleting) {
      const row = document.getElementById('clip-item-' + removed.id);
      if (row && resultsScroller.contains(row)) collapse(row);
    }
    const positions = new Map(Array.from(rows, (row) => [row.id, row.getBoundingClientRect()]));
    void tick().then(() => {
      if (!clipboardStore.quickbarOpen || !resultsScroller) return;
      const rows = resultsScroller.querySelectorAll('.clip-row');
      for (const row of rows) row.getAnimations().forEach((animation) => animation.cancel());
      const rects = Array.from(rows, (row) => row.getBoundingClientRect());
      for (const [index, row] of rows.entries()) {
        const before = positions.get(row.id);
        const after = rects[index];
        if (before && Math.abs(before.top - after.top) > viewportHeight + rowHeight) continue;
        const moved = before && after.height === before.height;
        if (moved && before.top === after.top && before.left === after.left) continue;
        const duration = motionDuration(!deleting && moved ? 'slow' : 'base');
        if (!duration) continue;
        const from = moved
          ? {
              transform: `translate(${before.left - after.left}px, ${before.top - after.top}px)`,
            }
          : { opacity: before ? 0.35 : 0 };
        const timing = { duration, easing: motionEasing() };
        row.animate([from, {}], timing);
        if (!deleting && moved && row.matches('[data-active=true]')) {
          const indicator = resultsScroller.querySelector('.row-indicator');
          indicatorMove = indicator?.animate(
            [{ translate: `0 ${before.top - after.top}px` }, {}],
            timing
          );
        }
      }
    });
  });

  const favoriteStep = $derived.by(() => {
    if (clipboardStore.newFavoriteVisible) return 'form';
    if (
      history ||
      selectionStore.panel !== 'pinned' ||
      clipboardStore.hasFilter ||
      clipboardStore.searchQuery
    )
      return 'none';
    return displayItems.length ? 'button' : 'empty';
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

{#snippet dayHeader(day: { start: number; midnight: number })}
  <div class="day" class:covering={dayTop(day) < scrollTop + DAY_HEIGHT} aria-hidden="true">
    {dayLabel(day.midnight)}
  </div>
{/snippet}

<svelte:window
  onkeydown={(event) => {
    if (event.key === 'Meta' || event.key === 'Control') modifier = true;
  }}
  onkeyup={(event) => {
    if (event.key === 'Meta' || event.key === 'Control') modifier = false;
  }}
  onblur={() => (modifier = false)}
/>

<Swap
  value={favoriteStep}
  animate={(from, to) => from !== 'none' && to !== 'none' && (from === 'form' || to === 'form')}
  class="flex-none"
>
  {#if clipboardStore.newFavoriteVisible}
    <NewFavoriteForm
      onCreated={(id) => {
        selectionStore.selectedId = id;
        focusSearch();
      }}
      onCancel={cancelNewPinned}
    />
  {:else if favoriteStep === 'button'}
    <button
      type="button"
      class="new-favorite"
      onmousedown={(event) => event.preventDefault()}
      onclick={openNewPinned}
    >
      <Plus size={16} />{t.newPinned}
    </button>
  {/if}
</Swap>

{#if (clipboardStore.isLoading || clipboardStore.interactionPending) && !displayItems.length}
  <div class="flex flex-1 items-center justify-center gap-2 text-sm text-muted-foreground">
    <span class="qb-wait inline-flex items-center gap-2">
      <Loader2 class="h-4 w-4 animate-spin" />{t.loading}
    </span>
  </div>
{:else if !displayItems.length && !clipboardStore.newFavoriteVisible}
  <div
    class="flex flex-1 flex-col items-center justify-center gap-2.5 p-5 text-center text-sm text-muted-foreground"
  >
    {#if !displayError && !clipboardStore.hasFilter && !clipboardStore.activeSearchQuery}
      {#if selectionStore.panel === 'recent'}
        <ClipboardList class="h-7 w-7 opacity-60" />
      {:else}
        <Star class="h-7 w-7 opacity-60" />
      {/if}
    {:else}
      <Search class="h-7 w-7 opacity-60" />
    {/if}
    {#if history}
      <p>{t.noClipboardHistory}</p>
    {:else if displayError}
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
      {#if clipboardStore.firstLaunch && !clipActions.useCount && !clipboardStore.capturePaused}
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
    tabindex="-1"
    aria-rowcount={displayItems.length}
    aria-colcount={multiCount || showPreview ? 2 : 3}
    aria-label={history
      ? labels.copyOrder
      : clipboardStore.displayPanel === 'pinned'
        ? t.pinned
        : t.history}
    aria-multiselectable={!history}
    style:overflow-anchor={history || drag ? 'none' : undefined}
    aria-busy={clipboardStore.interactionPending}
    bind:this={resultsScroller}
    {@attach observeScroller}
    class="relative min-h-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-contain px-2"
    class:ordering={!!drag}
    class:modifier
    class:gallery
    style:--list-inset={listInset + 'px'}
    style:--row-height={rowHeight + 'px'}
    onfocusin={(event) => {
      if (!(event.target as Element).closest('button, input')) focusSearch();
    }}
    onpointermove={moveReorder}
    onpointerup={dropReorder}
    onpointercancel={cancelReorder}
    onlostpointercapture={(event) => {
      if (event.target === resultsScroller) cancelReorder();
    }}
    onscroll={handleScroll}
  >
    {#if !gallery && !drag && selectedIndex >= 0 && selectedIndex < displayItems.length}
      <div
        class="row-indicator"
        aria-hidden="true"
        {@attach (node) => {
          indicatorMove?.cancel();
          highlight(node, displayItems[selectedIndex].id, rowTop(selectedIndex));
        }}
      ></div>
    {/if}
    {#if dayPinned}
      <div class="day-backdrop" aria-hidden="true"></div>
    {/if}
    <div style:height={leadingSpace + 'px'} aria-hidden="true"></div>
    {#if firstDay}
      {@render dayHeader(firstDay)}
    {/if}
    {#each rows as { item, position } (item.id)}
      {@const dragged = drag?.item.id === item.id}
      {@const day = dayByRow[position]}
      {#if position > startIndex && day?.start === position}
        {@render dayHeader(day)}
      {/if}
      {#if dragged && position >= startIndex && position < endIndex}
        <div aria-hidden="true" style:height={rowHeight + 'px'}></div>
      {/if}
      <ClipboardItem
        {item}
        {gallery}
        selected={position === selectedIndex}
        transferInPreview={item.id === previewTransferId}
        multiSelected={selectionStore.selectedIds.has(item.id)}
        multiSelecting={multiCount > 0}
        selectionPosition={selectionOrder.get(item.id)}
        {showPreview}
        {featured}
        {onAction}
        dragTop={dragged ? dragTop + listInset : undefined}
        shift={shiftFor(position)}
        labeled={viewportWidth >= 700}
        searchQuery={clipboardStore.displayQuery}
        slotLabel={!multiCount && position < quickbarShortcuts.slot.length
          ? shortcutLabel(quickbarShortcuts.slot[position])
          : null}
        {position}
        suggestMenu={suggestMenu && position === selectedIndex}
        menuOpen={menuId === item.id}
        onMenu={() => onMenu(position)}
        onSelect={() => selectionStore.setSelectedIndex(position, displayItems)}
        onToggleSelect={() => selectionStore.toggleSelected(item.id)}
        onExtendSelect={() => selectionStore.extendTo(item.id, displayItems)}
        onUse={() => onUse(item, position)}
        onReorder={canReorder
          ? (press, event) => beginReorder(item, position, press, event)
          : undefined}
      />
    {/each}
    <div style:height={trailingSpace + 'px'} aria-hidden="true"></div>
  </div>
{/if}
{#if clipboardStore.displayQuery && displayItems.length}
  <p
    class="qb-count px-4 pt-1 text-xs tabular-nums text-muted-foreground {showPreview
      ? 'pb-2.5'
      : 'pb-1'}"
    class:opacity-0={toastStore.toasts.length}
    role="status"
  >
    {#if clipboardStore.searchHasMore}
      {t.searchLimit}
    {:else}
      {displayItems.length}
      {i18n.locale === 'zh-CN' ? '条结果' : displayItems.length === 1 ? 'result' : 'results'}
    {/if}
  </p>
{/if}

<style>
  #clipboard-results {
    margin-bottom: 4px;
    padding-block: var(--list-inset) 44px;
    scrollbar-width: none;
  }
  #clipboard-results.gallery {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-content: start;
    column-gap: 10px;
    margin-top: 2px;
    padding-inline: 11px;
  }
  .gallery > div {
    grid-column: 1 / -1;
  }
  .day,
  .day-backdrop {
    position: sticky;
    top: calc(-1 * var(--list-inset));
    z-index: 3;
    height: 30px;
  }
  .day-backdrop {
    margin: 0 -4px -30px;
    background: linear-gradient(var(--qb-surface) 22px, transparent);
  }
  .day {
    padding: 2px 12px;
    color: var(--muted-foreground);
    font-size: 12px;
    font-weight: 600;
    line-height: 26px;
  }
  .day.covering {
    background: linear-gradient(var(--qb-surface) 22px, transparent 22px);
  }
  .qb-count {
    transition: opacity var(--motion-fast);
  }
  .new-favorite {
    display: flex;
    flex: none;
    align-items: center;
    gap: 21px;
    height: 44px;
    margin-inline: 8px;
    padding: 0 19px;
    border-radius: 11px;
    color: var(--muted-foreground);
    font-size: 13.5px;
  }
  .new-favorite:hover {
    background: var(--qb-hover);
    color: var(--foreground);
  }
  .row-indicator {
    position: absolute;
    overflow-anchor: none;
    inset: var(--list-inset) 8px auto;
    height: var(--row-height);
    border-radius: 11px;
    background: var(--qb-preview-surface);
    box-shadow:
      0 1px 3px rgb(0 0 0 / 0.1),
      0 0 0 1px color-mix(in srgb, var(--foreground) 14%, transparent);
    pointer-events: none;
  }
  :global(.dark) .row-indicator {
    background: #303034;
  }
  :global([data-os='win']) :is(.row-indicator, .new-favorite) {
    border-radius: 6px;
  }
  @media (forced-colors: active) {
    .row-indicator {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
  }
  .ordering {
    cursor: grabbing;
  }
  @media (prefers-reduced-motion: no-preference) {
    .ordering :global(.clip-row:not(.reordering)) {
      transition: translate var(--motion-base) var(--qb-ease);
    }
  }
</style>
