<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fadeAfterLeave, leaveInPlace } from '$lib/motion';

  let {
    value,
    reserve = [],
    instant = false,
    class: className,
    children,
  }: {
    value: unknown;
    reserve?: string[];
    instant?: boolean;
    class?: string;
    children: Snippet;
  } = $props();

  const current = $derived(value);
  const turn = $derived({ value: current });

  function enter(node: HTMLElement) {
    return instant ? { duration: 0 } : fadeAfterLeave(node);
  }

  function leave(node: HTMLElement) {
    return instant ? { duration: 0 } : leaveInPlace(node);
  }
</script>

<span class={['stack', className]}>
  {#each reserve as label (label)}
    <span class="reserve" data-label={label} aria-hidden="true"></span>
  {/each}
  {#key turn}
    <span class="content" in:enter out:leave>{@render children()}</span>
  {/key}
</span>

<style>
  .stack {
    position: relative;
    display: inline-grid;
    align-items: center;
    justify-items: center;
    grid-template-columns: minmax(0, auto);
    max-width: 100%;
    white-space: nowrap;
  }
  .stack > * {
    grid-area: 1 / 1;
  }
  .content {
    display: inline-flex;
    min-width: 0;
    max-width: 100%;
    align-items: center;
    justify-content: center;
    gap: inherit;
  }
  .reserve {
    height: 0;
    overflow: hidden;
    visibility: hidden;
  }
  .reserve::before {
    content: attr(data-label);
  }
</style>
