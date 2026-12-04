<script lang="ts">
  import { DOCK, DOCK_APPS, DOCK_RECT, DOCK_RUNNING } from './layout';
  import { iconUrl } from './system';

  interface Props {
    pressed: string | null;
  }

  let { pressed }: Props = $props();
</script>

<div
  class="dock"
  style:left="{DOCK_RECT.x}px"
  style:top="{DOCK_RECT.y}px"
  style:width="{DOCK_RECT.width}px"
  style:height="{DOCK_RECT.height}px"
  style:padding="0 {DOCK.padding}px"
  style:gap="{DOCK.gap}px"
>
  {#each DOCK_APPS as app (app)}
    <span class="slot" style:width="{DOCK.icon}px">
      <img
        src={iconUrl(app)}
        alt=""
        width={DOCK.icon}
        height={DOCK.icon}
        style:filter={pressed === app ? 'brightness(0.6)' : 'none'}
      />
      {#if DOCK_RUNNING.has(app)}<span class="dot"></span>{/if}
    </span>
  {/each}
  <span class="separator" style:width="{DOCK.separator - DOCK.gap}px"><span></span></span>
  <span class="slot" style:width="{DOCK.icon}px">
    <img src={iconUrl('Trash')} alt="" width={DOCK.icon} height={DOCK.icon} />
  </span>
</div>

<style>
  .dock {
    position: absolute;
    z-index: 30;
    display: flex;
    align-items: center;
    box-sizing: border-box;
    border-radius: 24px;
    background: rgba(255, 255, 255, 0.3);
    backdrop-filter: blur(24px) saturate(1.7);
    box-shadow:
      inset 0 0 0 0.5px rgba(255, 255, 255, 0.55),
      0 0 0 0.5px rgba(0, 0, 0, 0.1),
      0 12px 32px rgba(0, 0, 0, 0.18);
  }

  .slot {
    position: relative;
    display: flex;
    justify-content: center;
  }

  .dot {
    position: absolute;
    bottom: -6px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: rgba(0, 0, 0, 0.6);
  }

  .separator {
    display: flex;
    justify-content: center;
  }

  .separator span {
    width: 1px;
    height: 42px;
    background: rgba(0, 0, 0, 0.16);
  }
</style>
