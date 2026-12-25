<script lang="ts">
  import { quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { slidingIndicator } from '$lib/components/quickbar/sliding-indicator';
  import { sequenceAction } from '$lib/actions';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { selectionStore, type QuickBarPanel } from '$lib/stores/selection.svelte';
  import { i18n } from '$lib/i18n';
  import { expand } from '$lib/motion';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { clipSummary } from '$lib/utils/clip-summary';
  import { MoreHorizontal, Star, Trash2 } from 'lucide-svelte';
  import type { ClipFilter, ClipItem } from '$lib/types';

  let {
    displayItems,
    mergeLabel,
    sequential,
    showPreview,
    resetPanel,
    onFilter,
    onMoreActions,
    onMerge,
  }: {
    displayItems: ClipItem[];
    mergeLabel: string;
    sequential: boolean;
    showPreview: boolean;
    resetPanel: (panel: QuickBarPanel) => void;
    onFilter: (filter: ClipFilter) => void;
    onMoreActions: () => void;
    onMerge: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const pinned = $derived(selectionStore.panel === 'pinned');
  const multiCount = $derived(selectionStore.selectedIds.size);
  const selectedItems = $derived(selectionStore.selectedItems(displayItems));
  const selectedAllPinned = $derived(
    multiCount > 0 && selectedItems.every((item) => item.isPinned)
  );
  const sequenceHint = $derived(
    i18n.format(t.sequenceHint, { key: shortcutLabel('CommandOrControl+V') })
  );
  const pinLabel = $derived(selectedAllPinned ? t.batchUnpin : t.batchPin);
  const busy = $derived(clipboardStore.interactionPending || clipActions.isUsing);
  const filterOptions = $derived<{ id: ClipFilter; label: string }[]>([
    { id: 'all', label: t.filterAll },
    { id: 'text', label: t.filterText },
    { id: 'image', label: t.filterImage },
    { id: 'link', label: t.filterLink },
    { id: 'files', label: t.filterFiles },
  ]);
</script>

<div class="qb-filter-bar flex h-[34px] flex-none items-center justify-between px-2.5">
  <div
    {@attach slidingIndicator}
    class="qb-filters flex h-full min-w-0 items-center"
    role="group"
    aria-label={t.filterByType}
  >
    {#each filterOptions as opt (opt.id)}
      <button
        type="button"
        class="qb-filter-pill"
        aria-pressed={clipboardStore.filter === opt.id}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => onFilter(opt.id)}
      >
        {opt.label}
      </button>
    {/each}
  </div>

  <button
    type="button"
    class="favorites"
    aria-pressed={pinned}
    data-tip={t.pinned}
    data-tip-keys={quickbarLabel('switchPanel')}
    onmousedown={(event) => event.preventDefault()}
    onclick={() => resetPanel(pinned ? 'recent' : 'pinned')}
  >
    <Star size={14} class={pinned ? 'qb-pin-text fill-current' : ''} />
    <span>{t.pinned}</span>
    {#if clipboardStore.pinnedItems.length}
      <span data-pinned-count class="sr-only">{clipboardStore.pinnedItems.length}</span>
    {/if}
  </button>
</div>
{#if !showPreview}
  {#if multiCount}
    <div transition:expand class="qb-filter-bar flex h-[34px] flex-none items-center px-2.5">
      <div class="selection flex min-w-0 flex-1 items-center gap-1 text-xs whitespace-nowrap">
        <span class="mr-1 shrink-0 font-medium tabular-nums">
          {i18n.format(t.selectedCount, { n: multiCount })}
        </span>
        {#if multiCount === 1 && selectedItems[0]}
          {@const summary = clipSummary(selectedItems[0])}
          <span
            class="min-w-0 truncate text-muted-foreground"
            data-selected-summary
            data-tip={summary}
            data-tip-clipped
          >
            {summary}
          </span>
        {/if}
        {#if multiCount >= 2}
          <button
            type="button"
            class="pressable primary min-w-0"
            disabled={busy}
            onmousedown={(event) => event.preventDefault()}
            onclick={onMerge}
          >
            <span class="truncate">{mergeLabel}</span>
          </button>
          {#if !sequential}
            {@const sequence = sequenceAction()}
            <button
              type="button"
              class="pressable sequence"
              disabled={busy}
              data-tip={sequenceHint}
              {...{ 'aria-description': sequenceHint }}
              onmousedown={(event) => event.preventDefault()}
              onclick={sequence.run}
            >
              {sequence.label}
            </button>
          {/if}
        {/if}
        <button
          type="button"
          disabled={busy}
          class="pressable ml-auto"
          aria-label={t.moreActions}
          aria-haspopup="menu"
          data-tip={t.moreActions}
          data-tip-keys={quickbarLabel('moreActions')}
          onmousedown={(event) => event.preventDefault()}
          onclick={onMoreActions}
        >
          <span class="more-label">{t.moreActions}</span>
          <MoreHorizontal class="more-icon" size={16} />
        </button>
        <button
          type="button"
          class="pressable icon"
          disabled={busy}
          data-tip={pinLabel}
          aria-label={pinLabel}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => void clipboardStore.batchTogglePin([...selectionStore.selectedIds])}
        >
          <Star size={16} class={selectedAllPinned ? 'qb-pin-text fill-current' : ''} />
        </button>
        <button
          type="button"
          class="pressable icon danger"
          disabled={busy}
          data-tip={t.deleteSelected}
          aria-label={t.deleteSelected}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => void clipboardStore.batchDeleteItems([...selectionStore.selectedIds])}
        >
          <Trash2 size={16} />
        </button>
        <button
          type="button"
          class="pressable"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => selectionStore.clearSelection()}
        >
          {t.cancel}
        </button>
      </div>
    </div>
  {/if}
{/if}

<style>
  .qb-filter-pill,
  .favorites {
    height: 26px;
    padding: 0 8.5px;
    border-radius: 7px;
    font-size: 13px;
    color: var(--muted-foreground);
    white-space: nowrap;
    transition: color var(--motion-fast);
  }

  :global([data-os='win']) :is(.qb-filter-pill, .favorites) {
    border-radius: 4px;
  }

  :global([data-os='win']) .qb-filters::before {
    border-radius: 4px;
  }

  .qb-filter-pill[aria-pressed='true'] {
    font-weight: 600;
    color: var(--foreground);
  }

  .favorites {
    display: flex;
    align-items: center;
    gap: 4px;
    padding-inline: 8px;
  }

  .favorites:hover,
  .qb-filter-pill:hover {
    color: var(--foreground);
  }

  .favorites[aria-pressed='true'] {
    color: var(--foreground);
    background: var(--qb-selection);
  }

  @container (width < 315px) {
    .qb-filter-pill,
    .favorites {
      padding-inline: 6px;
    }
  }

  @container (width < 285px) {
    .favorites span {
      position: absolute;
      clip-path: inset(50%);
    }
  }

  .qb-filter-bar {
    container-type: inline-size;
  }
  .selection button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 1.625rem;
    padding-inline: 0.5rem;
    border-radius: 0.375rem;
    color: var(--muted-foreground);
    font-weight: 500;
  }
  .selection .icon {
    width: 1.625rem;
    flex: none;
    padding: 0;
  }
  .selection button:hover:enabled {
    background: var(--qb-hover);
    color: var(--foreground);
  }
  .selection .danger:hover:enabled {
    color: var(--destructive);
    background: color-mix(in srgb, var(--destructive) 10%, transparent);
  }
  .selection .primary,
  .selection .primary:hover:enabled {
    color: var(--primary-foreground);
    background: var(--primary);
  }
  .selection .primary:hover:enabled {
    opacity: 0.9;
  }
  .selection button:disabled {
    opacity: 0.45;
  }
  .selection :global(.more-icon) {
    display: none;
  }
  @container (width < 29rem) {
    .selection .sequence {
      display: none;
    }
  }
  @container (width < 26rem) {
    .selection .more-label {
      display: none;
    }
    .selection :global(.more-icon) {
      display: block;
    }
    .selection button {
      padding-inline: 0.3125rem;
    }
  }
</style>
