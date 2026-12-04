<script lang="ts">
  import { SYSTEM_BASE, system } from './system';

  interface Props {
    x: number;
    y: number;
    kind: 'arrow' | 'ibeam';
    ripple: number;
  }

  let { x, y, kind, ripple }: Props = $props();
  const info = $derived(system.manifest.cursors[kind]);
</script>

{#if ripple >= 0}
  <span
    class="ripple"
    style:left="{x}px"
    style:top="{y}px"
    style:opacity={0.35 * (1 - ripple)}
    style:transform="translate(-50%, -50%) scale({0.3 + ripple * 0.9})"
  ></span>
{/if}
<img
  class="cursor"
  src="{SYSTEM_BASE}/cursors/{kind}.png"
  alt=""
  width={info.width}
  height={info.height}
  style:left="{x - info.hotX}px"
  style:top="{y - info.hotY}px"
/>

<style>
  .cursor {
    position: absolute;
    z-index: 100;
    pointer-events: none;
  }

  .ripple {
    position: absolute;
    z-index: 99;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: rgba(0, 122, 255, 0.55);
    pointer-events: none;
  }
</style>
