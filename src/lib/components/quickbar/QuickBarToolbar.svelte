<script lang="ts">
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { i18n } from '$lib/i18n';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { Plus, Star, Trash2, X } from 'lucide-svelte';
  import type { ClipFilter, ClipItem } from '$lib/types';

  let {
    displayItems,
    mergeLabel,
    openNewPinned,
    onFilter,
    onLearn,
    onMoreActions,
  }: {
    displayItems: ClipItem[];
    mergeLabel: string;
    openNewPinned: () => void;
    onFilter: (filter: ClipFilter) => void;
    onLearn: (key: 'sequence') => void;
    onMoreActions: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const onboardingOpen = $derived(!clipboardStore.onboardingCompleted);
  const multiCount = $derived(selectionStore.selectedIds.size);
  const selectedAllPinned = $derived(
    multiCount > 0 &&
      displayItems.every((item) => item.isPinned || !selectionStore.selectedIds.has(item.id))
  );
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
    <div class="flex min-w-0 flex-1 flex-wrap items-center gap-1 text-xs">
      <span class="font-medium text-foreground">
        {i18n.format(t.selectedCount, { n: multiCount })}
      </span>
      {#if multiCount >= 2}
        <button
          type="button"
          class="rounded-md bg-primary px-2 py-0.5 text-[11px] font-medium text-primary-foreground hover:opacity-90 disabled:opacity-45"
          disabled={clipboardStore.interactionPending || clipActions.isUsing}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => void clipActions.useSelectedClips('default')}
        >
          {mergeLabel}
        </button>
        <button
          type="button"
          class="rounded-md px-2 py-0.5 text-[11px] font-medium hover:bg-accent disabled:opacity-45"
          disabled={clipboardStore.interactionPending || clipActions.isUsing}
          aria-label={t.sequence}
          title={i18n.format(t.sequenceHint, { key: shortcutLabel('CommandOrControl+V') })}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => {
            void clipActions.startSequence().then((started) => {
              if (started) onLearn('sequence');
            });
          }}
        >
          {t.sequence}
        </button>
      {/if}
      <button
        type="button"
        class="rounded-md px-2 py-0.5 text-[11px] font-medium text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-45"
        disabled={clipboardStore.interactionPending || clipActions.isUsing}
        title={t.moreActions + ' · ' + shortcutLabel('CommandOrControl+K')}
        onmousedown={(event) => event.preventDefault()}
        onclick={onMoreActions}
      >
        {t.moreActions}
      </button>
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium text-muted-foreground hover:bg-accent hover:text-foreground"
        onmousedown={(event) => event.preventDefault()}
        onclick={() => void clipboardStore.batchTogglePin([...selectionStore.selectedIds])}
      >
        <Star class="h-3 w-3 {selectedAllPinned ? 'qb-pin-text fill-current' : ''}" />
        {selectedAllPinned ? t.batchUnpin : t.batchPin}
      </button>
      <button
        type="button"
        class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium text-destructive hover:bg-destructive/10"
        onmousedown={(event) => event.preventDefault()}
        onclick={() => void clipboardStore.batchDeleteItems([...selectionStore.selectedIds])}
      >
        <Trash2 class="h-3 w-3" />
        {t.deleteSelected}
      </button>
    </div>
    <button
      type="button"
      class="rounded-md px-2 py-0.5 text-[11px] text-muted-foreground hover:bg-accent hover:text-foreground"
      onmousedown={(event) => event.preventDefault()}
      onclick={() => selectionStore.clearSelection()}
    >
      {t.cancel}
    </button>
  {:else}
    <div class="flex min-w-0 items-center gap-2" role="group" aria-label={t.filterByType}>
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
          <span class="truncate">{clipboardStore.sourceApp}</span><X class="h-3 w-3 flex-none" />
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
        <Plus class="h-3 w-3" />
        {t.newPinned}
      </button>
    {/if}
  {/if}
</div>
