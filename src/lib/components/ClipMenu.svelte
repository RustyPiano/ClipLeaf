<script lang="ts">
  import { onMount, getAbortSignal } from 'svelte';
  import { menuActions, runQuickAction, type ActionHost } from '$lib/actions';
  import { clipboardStore as store } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { i18n } from '$lib/i18n';
  import { clipDetails, trackSplitTable } from '$lib/stores/clip-details.svelte';
  import type { ClipItem, ClipDetail, ImageTextLine } from '$lib/types';
  let {
    item,
    position,
    close,
    host,
  }: {
    item: ClipItem;
    position: { x: number; y: number; anchor?: 'row' | 'preview' };
    close: () => void;
    host: ActionHost;
  } = $props();
  const t = $derived(i18n.t);
  let full = $state.raw<ClipDetail | null>(null);
  let imageText = $state.raw<ImageTextLine[]>([]);
  $effect(() => {
    const id = item.id;
    void item.timestamp;
    full = null;
    if (item.contentType === 'image') {
      imageText = [];
      return clipDetails.watchImageText(id, true, (lines) => (imageText = lines));
    }
    if (clipDetails.needsDownload(item)) return;
    const signal = getAbortSignal();
    void clipDetails.fetchFullClip(id).then((detail) => {
      if (!signal.aborted) full = detail;
    });
  });
  const isTable = trackSplitTable(
    () => full,
    () => item.hasHtml
  );
  const groups = $derived(menuActions(item, host, full, { table: isTable(), imageText }));
  let menu: HTMLDivElement;
  let width = $state(0);
  let height = $state(0);
  let viewportHeight = $state(window.innerHeight);
  const left = $derived(position.x - (position.anchor ? width : 0));
  const top = $derived(Math.max(6, Math.min(position.y, viewportHeight - height - 6)));
  onMount(() => {
    menu.querySelector<HTMLButtonElement>('button:enabled')?.focus({ preventScroll: true });
  });
</script>

<svelte:window onresize={() => (viewportHeight = window.innerHeight)} />
<div
  role="menu"
  aria-label={t.actions}
  bind:this={menu}
  bind:offsetWidth={width}
  bind:offsetHeight={height}
  class="qb-popover-panel fixed z-50 w-64 max-w-[95vw] max-h-[94vh] overflow-y-auto rounded-xl border bg-card p-1.5 text-card-foreground shadow-lg"
  style:left={`clamp(6px, ${left}px, 100vw - ${width}px - 6px)`}
  style:top={`${top}px`}
>
  {#each groups as group, index (group[0].id)}
    {#if index}<hr class="my-1" />{/if}
    {#each group as action (action.id)}
      <button
        type="button"
        role="menuitem"
        disabled={action.disabled}
        class="flex items-center w-full gap-4 rounded-md px-2.5 py-1.5 text-xs text-left hover:bg-accent focus-visible:bg-accent disabled:opacity-45"
        class:text-destructive={action.id === 'delete'}
        onclick={() => {
          if (store.interactionPending || clipActions.isUsing) return;
          close();
          runQuickAction(action, host);
        }}
      >
        <span class="min-w-0 flex-1 truncate">{action.label}</span>
        {#if action.shortcut}<span class="text-muted-foreground">
            {shortcutLabel(action.shortcut)}
          </span>{/if}
      </button>
    {/each}
  {/each}
</div>
