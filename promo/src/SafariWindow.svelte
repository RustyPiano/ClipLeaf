<script lang="ts">
  import MacWindow from './MacWindow.svelte';
  import Symbol from './Symbol.svelte';
  import { ROUTE_BLOCK, SAFARI } from './layout';
  import { system } from './system';
  import { selectionRects } from './timeline';
  import { story } from './variant';

  interface Props {
    active: boolean;
    z: number;
    selected: number;
  }

  let { active, z, selected }: Props = $props();
  const CHROME = 52;
  const bodyTop = ROUTE_BLOCK.top - SAFARI.y - CHROME;
  const bodyLeft = ROUTE_BLOCK.left - SAFARI.x;
  const page = story.safari;
  const photoTop = bodyTop + page.routeLines.length * ROUTE_BLOCK.lineHeight + 22;
  const selectionColor = $derived(
    active ? system.manifest.colors.selection : system.manifest.colors.selectionInactive
  );
</script>

<MacWindow rect={SAFARI} {active} {z} radius={24} chromeHeight={CHROME} lightsHeight={CHROME}>
  {#snippet chrome()}
    <div class="toolbar" class:inactive={!active}>
      <span class="pill" style:left="92px" style:width="54px">
        <Symbol name="sidebar.left" size={14} />
        <Symbol name="chevron.down" size={9} />
      </span>
      <span class="pill" style:left="154px" style:width="74px">
        <Symbol name="chevron.left" size={14} />
        <span class="pill-divider"></span>
        <Symbol name="chevron.right" size={14} color="#b0b0b5" />
      </span>
      <span class="address">
        <Symbol name="doc.text" size={12} color="#6e6e73" />
        <span class="domain">{page.domain}</span>
        <Symbol name="arrow.clockwise" size={12} color="#6e6e73" />
      </span>
      <span class="pill" style:right="20px" style:width="120px">
        <Symbol name="square.and.arrow.up" size={14} />
        <Symbol name="plus" size={14} />
        <Symbol name="square.on.square" size={14} />
      </span>
    </div>
  {/snippet}
  <div class="page" style:--web-font={story.fonts.web}>
    <h1 class="title">{page.title}</h1>
    <p class="meta">{page.meta}</p>
    <p class="text" style:top="130px">
      {#each page.intro as line, index (index)}{#if index > 0}<br />{/if}{line}{/each}
    </p>
    {#each selectionRects('route', selected) as rect, index (index)}
      <span
        class="selection"
        style:left="{rect.left - SAFARI.x}px"
        style:top="{rect.top - SAFARI.y - CHROME}px"
        style:width="{rect.width}px"
        style:height="{rect.height}px"
        style:background={selectionColor}
      ></span>
    {/each}
    {#each page.routeLines as line, index (index)}
      <p
        class="route"
        style:left="{bodyLeft}px"
        style:top="{bodyTop + index * ROUTE_BLOCK.lineHeight}px"
      >
        {#each line.split(page.link) as part, partIndex (partIndex)}
          {#if partIndex > 0}<span class="link">{page.link}</span>{/if}{part}
        {/each}
      </p>
    {/each}
    <div class="photo" style:top="{photoTop}px"></div>
    <p class="text" style:top="{photoTop + 226}px">
      {#each page.outro as line, index (index)}{#if index > 0}<br />{/if}{line}{/each}
    </p>
  </div>
</MacWindow>

<style>
  .toolbar {
    position: absolute;
    inset: 0;
    color: #3c3c43;
  }

  .toolbar.inactive {
    color: #b0b0b5;
  }

  .pill,
  .address {
    position: absolute;
    top: 10px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: space-around;
    border-radius: 16px;
    background: rgba(120, 120, 128, 0.09);
    box-shadow:
      inset 0 0.5px 0 rgba(255, 255, 255, 0.8),
      0 0 0 0.5px rgba(0, 0, 0, 0.04);
  }

  .pill-divider {
    width: 1px;
    height: 16px;
    background: rgba(0, 0, 0, 0.08);
  }

  .address {
    left: 244px;
    width: 400px;
    justify-content: space-between;
    padding: 0 14px;
    box-sizing: border-box;
  }

  .domain {
    font-size: 13px;
    color: #1d1d1f;
  }

  .inactive .domain {
    color: #8e8e93;
  }

  .page {
    position: absolute;
    inset: 0;
    font-family: var(--web-font), sans-serif;
  }

  .page > * {
    position: absolute;
    margin: 0;
  }

  .title {
    left: 96px;
    top: 48px;
    font-size: 28px;
    font-weight: 600;
    color: #1d1d1f;
  }

  .meta {
    left: 96px;
    top: 94px;
    font-size: 14px;
    color: #8e8e93;
  }

  .text {
    left: 96px;
    font-size: 17px;
    line-height: 31px;
    color: #48484a;
  }

  .route {
    font-size: 17px;
    line-height: 31px;
    white-space: nowrap;
    color: #1d1d1f;
  }

  .link {
    color: #0066cc;
  }

  .photo {
    left: 96px;
    width: 578px;
    height: 200px;
    border-radius: 12px;
    overflow: hidden;
    background:
      radial-gradient(38% 60% at 68% 52%, rgba(255, 240, 216, 0.95), rgba(255, 240, 216, 0) 70%),
      linear-gradient(180deg, #f2d1aa 0%, #e3a47c 55%, #8c7383 100%);
  }

  .photo::after {
    content: '';
    position: absolute;
    left: -10%;
    right: -10%;
    bottom: -44px;
    height: 120px;
    border-radius: 50% 50% 0 0;
    background: #5c4d5a;
  }
</style>
