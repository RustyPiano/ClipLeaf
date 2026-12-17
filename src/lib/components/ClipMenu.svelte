<script lang="ts">
  import { onMount } from 'svelte';
  import { menuActions, type ActionHost } from '$lib/actions';
  import { clipboardStore as store } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { i18n } from '$lib/i18n';
  import type { ClipItem } from '$lib/types';
  let {
    item,
    x,
    y,
    close,
    host,
  }: { item: ClipItem; x: number; y: number; close: () => void; host: ActionHost } = $props();
  const t = $derived(i18n.t);
  const options = $derived(menuActions(item, host));
  let menu: HTMLDivElement;
  let height = $state(0);
  let viewportHeight = $state(window.innerHeight);
  const top = $derived(Math.max(6, Math.min(y, viewportHeight - height - 6)));
  onMount(() => {
    menu.querySelector<HTMLButtonElement>('button:enabled')?.focus({ preventScroll: true });
  });
</script>

<svelte:window onresize={() => (viewportHeight = window.innerHeight)} />
<div
  role="menu"
  aria-label={t.actions}
  bind:this={menu}
  bind:offsetHeight={height}
  class="qb-popover-panel fixed z-50 w-64 max-w-[95vw] max-h-[94vh] overflow-y-auto rounded-xl border bg-card p-1.5 text-card-foreground shadow-lg"
  style:left={`min(${x}px,100vw - min(16rem,95vw) - 5px)`}
  style:top={`${top}px`}
>
  {#each options as action (action.id)}
    {#if action.id === 'pin' || action.id === 'delete'}<hr class="my-1" />{/if}
    <button
      type="button"
      role="menuitem"
      disabled={action.disabled}
      class="flex items-center w-full gap-4 rounded-md px-2.5 py-1.5 text-xs text-left hover:bg-accent focus-visible:bg-accent disabled:opacity-45"
      class:text-destructive={action.id === 'delete'}
      onclick={() => {
        if (store.interactionPending || clipActions.isUsing) return;
        close();
        action.run('default', '');
      }}
    >
      <span class="min-w-0 flex-1 truncate">{action.label}</span>
      {#if action.shortcut}<span class="text-muted-foreground">
          {shortcutLabel(action.shortcut)}
        </span>{/if}
    </button>
  {/each}
</div>
