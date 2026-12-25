<script lang="ts">
  import { Minus, Plus } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import { quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import type { Viewport } from './viewport.svelte';

  let { viewport, quiet = false }: { viewport: Viewport; quiet?: boolean } = $props();
  const zh = $derived(i18n.locale === 'zh-CN');
</script>

<div
  role="group"
  aria-label={zh ? '缩放' : 'Zoom'}
  class={[
    'zoom absolute right-3 bottom-3 flex items-center rounded-[10px] bg-card p-[3px]',
    quiet && !viewport.zoomed && 'quiet',
  ]}
>
  <button
    type="button"
    aria-label={zh ? '缩小' : 'Zoom out'}
    class="pressable"
    disabled={!viewport.canZoomOut}
    onmousedown={(event) => event.preventDefault()}
    onclick={() => viewport.step(-1)}
  >
    <Minus size={14} />
  </button>
  <button
    type="button"
    aria-label={i18n.t.resetZoom}
    data-tip={i18n.t.resetZoom}
    data-tip-keys={quickbarLabel('resetZoom')}
    class="pressable percent"
    onmousedown={(event) => event.preventDefault()}
    onclick={() => viewport.reset()}
  >
    {Math.round(viewport.view.scale * 100)}%
  </button>
  <button
    type="button"
    aria-label={zh ? '放大' : 'Zoom in'}
    class="pressable"
    disabled={!viewport.canZoomIn}
    onmousedown={(event) => event.preventDefault()}
    onclick={() => viewport.step(1)}
  >
    <Plus size={14} />
  </button>
</div>

<style>
  .zoom {
    box-shadow:
      0 0 0 1px var(--border),
      0 4px 12px rgb(0 0 0 / 0.1);
    transition: opacity var(--motion-base);
  }
  .quiet {
    opacity: 0;
  }
  :global([data-zoom-area]:hover) .quiet,
  .quiet:focus-within {
    opacity: 1;
  }
  button {
    display: grid;
    place-items: center;
    width: 28px;
    height: 26px;
    border-radius: 7px;
  }
  .percent {
    width: 46px;
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
  }
  button:enabled:hover {
    background: var(--qb-hover);
  }
  button:disabled {
    opacity: 0.35;
  }
</style>
