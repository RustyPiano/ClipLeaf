<script lang="ts">
  import { ChevronRight } from 'lucide-svelte';
  import type { Snippet } from 'svelte';
  import { on } from 'svelte/events';
  import { resizeDuration } from '$lib/motion';
  import type { HighlightSetting } from '$lib/types';

  let {
    label,
    highlight,
    class: className,
    buttonClass,
    children,
  }: {
    label: string;
    highlight?: HighlightSetting;
    class?: string;
    buttonClass?: string;
    children: Snippet;
  } = $props();

  const id = $props.id();
  let expanded = $state(false);
  let animate = $state(false);
  let duration = $state(0);
  let body: HTMLDivElement;

  function reveal() {
    animate = false;
    expanded = true;
  }
</script>

<div
  class={className}
  class:animate
  style:--duration="{duration}ms"
  {@attach (node) => on(node, 'reveal-setting', reveal)}
>
  <button
    type="button"
    class={[
      'flex min-h-11 w-full cursor-pointer items-center justify-between gap-2 text-left',
      buttonClass,
    ]}
    aria-expanded={expanded}
    aria-controls={id}
    {@attach highlight?.(label)}
    onclick={() => {
      animate = true;
      duration = resizeDuration(body.scrollHeight);
      expanded = !expanded;
    }}
  >
    <span>{label}</span>
    <ChevronRight size={16} class="shrink-0 text-muted-foreground" aria-hidden="true" />
  </button>
  <div {id} class="panel" inert={!expanded}>
    <div class="body" bind:this={body}>{@render children()}</div>
  </div>
</div>

<style>
  button :global(svg),
  .panel {
    transition-property: none;
  }
  button[aria-expanded='true'] :global(svg) {
    transform: rotate(90deg);
  }
  .panel {
    display: grid;
    grid-template-rows: 1fr;
  }
  .panel[inert] {
    grid-template-rows: 0fr;
    opacity: 0;
    visibility: hidden;
  }
  .body {
    min-height: 0;
    overflow: hidden;
    mask: linear-gradient(#000 calc(100% - 20px), transparent) 0 0 / 100% calc(100% + 20px)
      no-repeat;
    margin-inline: -4px;
    padding-inline: 4px;
  }
  .panel[inert] > .body {
    mask-size: 100% 100%;
  }
  @media (prefers-reduced-motion: no-preference) {
    .animate > .panel,
    .animate > .panel > .body,
    .animate > button :global(svg) {
      transition-duration: var(--duration);
      transition-timing-function: var(--qb-ease-resize);
    }
    .animate > .panel > .body {
      transition-property: mask-size;
    }
    .animate > .panel {
      transition-property: grid-template-rows, opacity, visibility;
    }
    .animate > button :global(svg) {
      transition-property: transform;
    }
  }
</style>
