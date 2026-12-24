<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import { fadeAfterLeave, followHeight, leaveInPlace } from '$lib/motion';

  let {
    value,
    align = 'start',
    animate = () => true,
    class: className,
    children,
  }: {
    value: unknown;
    align?: 'start' | 'end';
    animate?: (from: unknown, to: unknown) => boolean;
    class?: string;
    children: Snippet;
  } = $props();

  const current = $derived(value);
  const turn = $derived({ value: current });
  let from: unknown;
  let to = untrack(() => value);

  function animated() {
    if (value !== to) {
      from = to;
      to = value;
    }
    return animate(from, to);
  }

  function enter(node: HTMLElement) {
    return animated() ? fadeAfterLeave(node) : { duration: 0 };
  }

  function leave(node: HTMLElement) {
    return animated() ? leaveInPlace(node, { align }) : { duration: 0 };
  }
</script>

<div class={className} {@attach (node) => followHeight(node, () => animate(from, to))}>
  <div class="stack">
    {#key turn}
      <div in:enter out:leave>{@render children()}</div>
    {/key}
  </div>
</div>

<style>
  .stack {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }
  .stack > * {
    grid-area: 1 / 1;
  }
</style>
