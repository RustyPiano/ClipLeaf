<script lang="ts">
  import { quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { slidingIndicator } from '$lib/components/quickbar/sliding-indicator';
  import { sequenceAction } from '$lib/actions';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { i18n } from '$lib/i18n';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { MoreHorizontal, Plus, Star, Trash2, X } from 'lucide-svelte';
  import type { ClipFilter, ClipItem } from '$lib/types';

  let {
    displayItems,
    mergeLabel,
    openNewPinned,
    onFilter,
    onMoreActions,
    onMerge,
  }: {
    displayItems: ClipItem[];
    mergeLabel: string;
    openNewPinned: () => void;
    onFilter: (filter: ClipFilter) => void;
    onMoreActions: (button: HTMLButtonElement) => void;
    onMerge: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const onboardingOpen = $derived(!clipboardStore.onboardingCompleted);
  const multiCount = $derived(selectionStore.selectedIds.size);
  const selectedAllPinned = $derived(
    multiCount > 0 &&
      displayItems.every((item) => item.isPinned || !selectionStore.selectedIds.has(item.id))
  );
  const pinLabel = $derived(selectedAllPinned ? t.batchUnpin : t.batchPin);
  const busy = $derived(clipboardStore.interactionPending || clipActions.isUsing);
  const filterOptions = $derived<{ id: ClipFilter; label: string }[]>([
    { id: 'all', label: t.filterAll },
    { id: 'text', label: t.filterText },
    { id: 'image', label: t.filterImage },
    { id: 'files', label: t.filterFiles },
    { id: 'link', label: t.filterLink },
  ]);
</script>

<div
  class="qb-filter-bar flex flex-none items-center justify-between gap-2 px-3 py-1.5"
  inert={onboardingOpen}
>
  {#if multiCount}
    <div class="selection flex min-w-0 flex-1 items-center gap-1 text-xs whitespace-nowrap">
      <span class="mr-1 font-medium tabular-nums">
        {i18n.format(t.selectedCount, { n: multiCount })}
      </span>
      {#if multiCount >= 2}
        {@const sequence = sequenceAction()}
        <button
          type="button"
          class="primary min-w-0"
          disabled={busy}
          onmousedown={(event) => event.preventDefault()}
          onclick={onMerge}
        >
          <span class="truncate">{mergeLabel}</span>
        </button>
        <button
          type="button"
          class="sequence"
          disabled={busy}
          title={i18n.format(t.sequenceHint, { key: shortcutLabel('CommandOrControl+V') })}
          onmousedown={(event) => event.preventDefault()}
          onclick={sequence.run}
        >
          {sequence.label}
        </button>
      {/if}
      <button
        type="button"
        disabled={busy}
        aria-label={t.moreActions}
        aria-haspopup="menu"
        title={t.moreActions + ' · ' + quickbarLabel('moreActions')}
        onmousedown={(event) => event.preventDefault()}
        onclick={(event) => onMoreActions(event.currentTarget)}
      >
        <span class="more-label">{t.moreActions}</span>
        <MoreHorizontal class="more-icon" size={16} />
      </button>
      <button
        type="button"
        class="icon"
        disabled={busy}
        title={pinLabel}
        aria-label={pinLabel}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => void clipboardStore.batchTogglePin([...selectionStore.selectedIds])}
      >
        <Star size={16} class={selectedAllPinned ? 'qb-pin-text fill-current' : ''} />
      </button>
      <button
        type="button"
        class="icon danger"
        disabled={busy}
        title={t.deleteSelected}
        aria-label={t.deleteSelected}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => void clipboardStore.batchDeleteItems([...selectionStore.selectedIds])}
      >
        <Trash2 size={16} />
      </button>
      <button
        type="button"
        class="ml-auto"
        onmousedown={(event) => event.preventDefault()}
        onclick={() => selectionStore.clearSelection()}
      >
        {t.cancel}
      </button>
    </div>
  {:else}
    <div
      {@attach slidingIndicator}
      class="qb-filters flex min-w-0 items-center gap-2"
      role="group"
      aria-label={t.filterByType}
    >
      {#each filterOptions as opt (opt.id)}
        <button
          type="button"
          class="qb-filter-pill px-1.5 py-0.5 text-[11px] font-medium"
          aria-pressed={clipboardStore.filter === opt.id}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => onFilter(opt.id)}
        >
          {opt.label}
        </button>
      {/each}
      {#if clipboardStore.sourceApp}
        <button
          type="button"
          class="qb-filter-pill inline-flex min-w-0 items-center gap-1 px-1.5 py-0.5 text-[11px] font-medium"
          aria-label={i18n.format(t.clearSourceFilter, { app: clipboardStore.sourceApp })}
          title={i18n.format(t.clearSourceFilter, { app: clipboardStore.sourceApp })}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => clipboardStore.setFilter(clipboardStore.filter, null)}
        >
          <span class="truncate">{clipboardStore.sourceApp}</span><X
            class="h-3.5 w-3.5 flex-none"
          />
        </button>
      {/if}
    </div>
    {#if selectionStore.panel === 'pinned' && !clipboardStore.newFavoriteOpen && (displayItems.length || clipboardStore.hasFilter)}
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium text-muted-foreground hover:bg-accent hover:text-foreground"
        onmousedown={(event) => event.preventDefault()}
        onclick={openNewPinned}
      >
        <Plus class="h-3.5 w-3.5" />
        {t.newPinned}
      </button>
    {/if}
  {/if}
</div>

<style>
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
  @container (width < 33rem) {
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
