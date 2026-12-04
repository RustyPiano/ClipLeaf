<script lang="ts">
  import Symbol from './Symbol.svelte';
  import { MENU_EXTRAS, MENU_HEIGHT, menuExtraCenter } from './layout';
  import { story } from './variant';
  import trayIconUrl from '../../src-tauri/icons/tray-icon@2x.png';

  interface Props {
    app: string;
    menus: string[];
    trayOpen: boolean;
  }

  let { app, menus, trayOpen }: Props = $props();
  const extras = ['switch.2', 'magnifyingglass', 'wifi', 'battery.100percent'];
</script>

<div class="menubar" style:height="{MENU_HEIGHT}px">
  <div class="left">
    <Symbol name="apple.logo" size={14} color="#000000" />
    <span class="app">{app}</span>
    {#each menus as menu (menu)}
      <span>{menu}</span>
    {/each}
  </div>
  {#each extras as name, index (name)}
    <span class="extra" style:left="{menuExtraCenter(index)}px">
      <Symbol {name} size={name === 'battery.100percent' ? 13 : 14} color="#000000" />
    </span>
  {/each}
  <span class="extra tray" class:open={trayOpen} style:left="{menuExtraCenter(4)}px">
    <img src={trayIconUrl} alt="" width="16" height="16" />
  </span>
  <span class="date" style:right="{MENU_EXTRAS.right}px" style:width="{MENU_EXTRAS.date}px">
    {story.clock}
  </span>
</div>

<style>
  .menubar {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    z-index: 40;
    font-size: 13px;
    color: #000000;
    text-shadow: 0 0 6px rgba(255, 255, 255, 0.35);
  }

  .left {
    position: absolute;
    left: 18px;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    gap: 20px;
  }

  .app {
    font-weight: 700;
  }

  .extra {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 30px;
    margin-left: -15px;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .tray {
    top: 2px;
    bottom: 2px;
    border-radius: 6px;
  }

  .tray.open {
    background: rgba(0, 0, 0, 0.12);
  }

  .date {
    position: absolute;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
  }
</style>
