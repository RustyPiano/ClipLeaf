<script lang="ts">
  import type { Snippet } from 'svelte';

  let { value, children }: { value: number; children?: Snippet } = $props();
</script>

<span class="grid size-9 place-items-center *:[grid-area:1/1]" aria-hidden="true">
  <svg viewBox="0 0 36 36" class="size-9 -rotate-90 fill-none stroke-current stroke-[2.5]">
    <circle cx="18" cy="18" r="16.5" class="opacity-20" />
    <circle cx="18" cy="18" r="16.5" pathLength="1" class="value" stroke-dashoffset={1 - value} />
  </svg>
  {@render children?.()}
</span>

<style>
  .value {
    stroke-dasharray: 1;
    stroke-linecap: round;
    transition: stroke-dashoffset var(--motion-slow) linear;
  }
</style>
