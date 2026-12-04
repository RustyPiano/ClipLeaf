<script lang="ts">
  import MacWindow from './MacWindow.svelte';
  import Symbol from './Symbol.svelte';
  import { POLICY_BLOCK, PREVIEW } from './layout';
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
  const PAGE = { left: 90, top: 28 };
  const COLUMN = { left: 44, top: 44 };
  const columnLeft = PREVIEW.x + PAGE.left + COLUMN.left;
  const columnTop = PREVIEW.y + CHROME + PAGE.top + COLUMN.top;
  const targetTop = POLICY_BLOCK.top - columnTop;
  const selectionColor = $derived(
    active ? system.manifest.colors.selection : system.manifest.colors.selectionInactive
  );

  const pdf = story.preview;
  const LINE = 28;
  const rightBlocks = (() => {
    let top = 0;
    return pdf.right.map((block) => {
      const placed = { ...block, headingTop: top, linesTop: top + 36 };
      top = placed.linesTop + block.lines.length * LINE + 18;
      return placed;
    });
  })();
</script>

<MacWindow rect={PREVIEW} {active} {z} radius={24} chromeHeight={CHROME} lightsHeight={CHROME}>
  {#snippet chrome()}
    <div class="toolbar" class:inactive={!active}>
      <span class="pill" style:left="92px" style:width="40px">
        <Symbol name="sidebar.left" size={14} />
      </span>
      <div class="titles">
        <span class="name">{pdf.fileName}</span>
        <span class="sub">{pdf.pageLabel}</span>
      </div>
      <div class="right">
        <span class="pill-static" style:width="112px">
          <Symbol name="info.circle" size={14} />
          <Symbol name="minus.magnifyingglass" size={14} />
          <Symbol name="plus.magnifyingglass" size={14} />
        </span>
        <span class="pill-static" style:width="40px">
          <Symbol name="square.and.arrow.up" size={14} />
        </span>
        <span class="pill-static" style:width="76px">
          <Symbol name="highlighter" size={14} />
          <Symbol name="pencil.tip.crop.circle" size={14} />
        </span>
        <span class="pill-static" style:width="40px">
          <Symbol name="magnifyingglass" size={14} />
        </span>
      </div>
    </div>
  {/snippet}
  <div class="canvas" style:background={system.manifest.colors.underPage}>
    <div
      class="paper"
      style:left="{PAGE.left}px"
      style:top="{PAGE.top}px"
      style:--pdf-font={story.fonts.pdf}
    >
      <div class="column" style:left="{COLUMN.left}px" style:top="{COLUMN.top}px">
        <p class="heading">{pdf.heading}</p>
        {#each pdf.before as line, index (index)}
          <p
            class="line"
            class:last={index === pdf.before.length - 1}
            style:top="{36 + index * LINE}px"
          >
            {line}
          </p>
        {/each}
        {#each selectionRects('policy', selected) as rect, index (index)}
          <span
            class="selection"
            style:left="{rect.left - columnLeft}px"
            style:top="{rect.top - columnTop}px"
            style:width="{rect.width}px"
            style:height="{rect.height}px"
            style:background={selectionColor}
          ></span>
        {/each}
        {#each pdf.policyLines as line, index (index)}
          <p
            class="line"
            class:last={index === pdf.policyLines.length - 1}
            style:top="{targetTop + index * POLICY_BLOCK.lineHeight}px"
          >
            {line}
          </p>
        {/each}
        {#each pdf.after as line, index (index)}
          <p
            class="line"
            class:last={index === pdf.after.length - 1}
            style:top="{targetTop + 130 + index * LINE}px"
          >
            {line}
          </p>
        {/each}
      </div>
      <div class="column" style:left="{COLUMN.left + 268}px" style:top="{COLUMN.top}px">
        {#each rightBlocks as block, blockIndex (blockIndex)}
          {#if block.heading}
            <p class="heading" style:top="{block.headingTop}px">{block.heading}</p>
          {/if}
          {#each block.lines as line, index (index)}
            <p
              class="line"
              class:last={index === block.lines.length - 1}
              style:top="{block.linesTop + index * LINE}px"
            >
              {line}
            </p>
          {/each}
        {/each}
      </div>
    </div>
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
  .pill-static {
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

  .pill {
    position: absolute;
    top: 10px;
  }

  .titles {
    position: absolute;
    left: 146px;
    top: 9px;
    display: flex;
    flex-direction: column;
    line-height: 1.2;
  }

  .name {
    font-size: 13px;
    font-weight: 600;
    color: #1d1d1f;
  }

  .sub {
    font-size: 11px;
    color: #8e8e93;
  }

  .inactive .name {
    color: #8e8e93;
  }

  .right {
    position: absolute;
    right: 20px;
    top: 10px;
    display: flex;
    gap: 8px;
  }

  .canvas {
    position: absolute;
    inset: 0;
  }

  .paper {
    position: absolute;
    width: 600px;
    height: 820px;
    background: #ffffff;
    box-shadow:
      0 0 0 0.5px rgba(0, 0, 0, 0.12),
      0 2px 8px rgba(0, 0, 0, 0.1);
  }

  .column {
    position: absolute;
    width: 244px;
    height: 600px;
    font-family: var(--pdf-font), serif;
  }

  .column > * {
    position: absolute;
    left: 0;
    margin: 0;
  }

  .heading {
    top: 0;
    font-size: 16px;
    font-weight: 700;
    color: #111111;
  }

  .line {
    width: 244px;
    font-size: 15px;
    line-height: 28px;
    white-space: nowrap;
    text-align: justify;
    text-align-last: justify;
    color: #222222;
  }

  .line.last {
    text-align-last: left;
  }
</style>
