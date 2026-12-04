<script lang="ts">
  import { SYSTEM_BASE, system } from './system';

  interface Props {
    name: string;
    size?: number;
    color?: string;
  }

  let { name, size = 15, color = 'currentColor' }: Props = $props();
  const info = $derived(system.manifest.symbols[name]);
  const scale = $derived(size / 15);
</script>

<span
  class="symbol"
  style:width="{info.width * scale}px"
  style:height="{info.height * scale}px"
  style:background-color={color}
  style:mask-image="url('{SYSTEM_BASE}/symbols/{name}.png')"
></span>

<style>
  .symbol {
    display: inline-block;
    flex: none;
    mask-size: 100% 100%;
    mask-repeat: no-repeat;
  }
</style>
