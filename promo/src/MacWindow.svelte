<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Rect } from './layout';

  interface Props {
    rect: Rect;
    active: boolean;
    z: number;
    radius: number;
    chromeHeight: number;
    lightsHeight: number;
    chrome: Snippet;
    children: Snippet;
  }

  let { rect, active, z, radius, chromeHeight, lightsHeight, chrome, children }: Props = $props();
</script>

<div
  class="window"
  class:active
  style:left="{rect.x}px"
  style:top="{rect.y}px"
  style:width="{rect.width}px"
  style:height="{rect.height}px"
  style:z-index={z}
  style:border-radius="{radius}px"
>
  <div class="body" style:top="{chromeHeight}px">
    {@render children()}
  </div>
  <div class="chrome" style:height="{chromeHeight}px">
    <div class="lights" style:height="{lightsHeight}px">
      <span class="light red"></span>
      <span class="light yellow"></span>
      <span class="light green"></span>
    </div>
    {@render chrome()}
  </div>
</div>

<style>
  .window {
    position: absolute;
    overflow: hidden;
    background: #ffffff;
    box-shadow:
      0 0 0 0.5px rgba(0, 0, 0, 0.18),
      0 8px 24px rgba(0, 0, 0, 0.12),
      0 1px 3px rgba(0, 0, 0, 0.06);
  }

  .window.active {
    box-shadow:
      0 0 0 0.5px rgba(0, 0, 0, 0.22),
      0 26px 70px rgba(0, 0, 0, 0.32),
      0 6px 16px rgba(0, 0, 0, 0.1);
  }

  .chrome {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    z-index: 2;
    color: #1d1d1f;
    background: #ffffff;
  }

  .lights {
    position: absolute;
    left: 20px;
    top: 0;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .light {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: #dddddd;
    box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.1);
  }

  .active .red {
    background: #ff5f57;
    box-shadow: inset 0 0 0 0.5px #e2463f;
  }

  .active .yellow {
    background: #febc2e;
    box-shadow: inset 0 0 0 0.5px #e1a116;
  }

  .active .green {
    background: #28c840;
    box-shadow: inset 0 0 0 0.5px #14ae2a;
  }

  .body {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 1;
    overflow: hidden;
  }
</style>
