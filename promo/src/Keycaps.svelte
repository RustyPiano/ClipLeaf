<script lang="ts">
  import { ACTIONS, easeOut, progress } from './timeline';

  interface Props {
    time: number;
  }

  let { time }: Props = $props();
  const withCaps = ACTIONS.filter((action) => action.caps);
  const STAGGER = 0.07;
  const HOLD = 0.22;

  const current = $derived.by(() => {
    let index = -1;
    for (let i = 0; i < withCaps.length; i++) if (withCaps[i].t <= time) index = i;
    if (index < 0) return null;
    const action = withCaps[index];
    const end = Math.min(action.t + 1.15, withCaps[index + 1]?.t ?? Infinity);
    if (time >= end) return null;
    const caps = (action.caps ?? []).map((label, capIndex) => {
      const down = action.t + capIndex * STAGGER;
      const release = action.t + (action.caps!.length - 1) * STAGGER + HOLD;
      return {
        label,
        visible: easeOut(progress(time, down, 0.1)),
        pressed: time >= down && time < release,
      };
    });
    return { caps, opacity: 1 - progress(time, end - 0.2, 0.2) };
  });
</script>

{#if current}
  <div class="keycaps" style:opacity={current.opacity}>
    {#each current.caps as cap, index (index)}
      <span
        class="keycap"
        class:wide={cap.label.length > 1}
        class:pressed={cap.pressed}
        style:opacity={cap.visible}
        style:transform="translateY({(1 - cap.visible) * 6 + (cap.pressed ? 2 : 0)}px)"
      >
        {cap.label}
      </span>
    {/each}
  </div>
{/if}

<style>
  .keycaps {
    position: absolute;
    right: 26px;
    bottom: 26px;
    z-index: 120;
    display: flex;
    gap: 8px;
    padding: 10px;
    border-radius: 18px;
    background: rgba(28, 28, 30, 0.82);
    backdrop-filter: blur(20px);
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.28);
  }

  .keycap {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 46px;
    height: 46px;
    padding: 0 12px;
    box-sizing: border-box;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.14);
    box-shadow:
      inset 0 -3px 0 rgba(0, 0, 0, 0.35),
      inset 0 0.5px 0 rgba(255, 255, 255, 0.2);
    font-family: -apple-system, 'PingFang SC', sans-serif;
    font-size: 22px;
    color: #f5f5f7;
  }

  .keycap.pressed {
    background: rgba(255, 255, 255, 0.26);
    box-shadow: inset 0 -1px 0 rgba(0, 0, 0, 0.35);
  }

  .keycap.wide {
    font-size: 16px;
  }
</style>
