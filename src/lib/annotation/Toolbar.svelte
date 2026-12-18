<script module lang="ts">
  export const tools = ['rect', 'arrow', 'pen', 'text', 'mask', 'crop'] as const;
</script>

<script lang="ts">
  import {
    Square,
    ArrowUpRight,
    Paintbrush,
    Type,
    RectangleHorizontal,
    Crop,
    Undo2,
  } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { colors, type Tool, type Color } from './model';

  let {
    tool,
    color,
    canUndo,
    choose,
    paint,
    undo,
  }: {
    tool: Tool;
    color: Color;
    canUndo: boolean;
    choose: (tool: Tool) => void;
    paint: (color: Color) => void;
    undo: () => void;
  } = $props();
  const zh = $derived(i18n.locale === 'zh-CN');
  const icons = [Square, ArrowUpRight, Paintbrush, Type, RectangleHorizontal, Crop];
  const labels = $derived(
    zh
      ? ['矩形', '箭头', '画笔', '文字', '遮盖', '裁剪']
      : ['Rectangle', 'Arrow', 'Brush', 'Text', 'Cover', 'Crop']
  );
  const names = $derived(
    zh ? ['红色', '黄色', '蓝色', '黑色'] : ['Red', 'Yellow', 'Blue', 'Black']
  );
</script>

{#each tools as name, i}
  {@const Icon = icons[i]}
  <button
    type="button"
    aria-label={labels[i]}
    aria-pressed={tool === name}
    title={labels[i] + ' · ' + (i + 1)}
    onmousedown={(e) => e.preventDefault()}
    onclick={() => choose(name)}
  >
    <Icon size={17} fill={name === 'mask' ? 'currentColor' : 'none'} />
  </button>
{/each}
<span class="divider"></span>
{#each Object.keys(colors) as key, i}
  {@const name = key as Color}
  <button
    type="button"
    class="swatch"
    class:black={name === 'black'}
    disabled={tool === 'crop'}
    aria-label={names[i]}
    title={names[i]}
    aria-pressed={color === name && tool !== 'crop'}
    onmousedown={(e) => e.preventDefault()}
    onclick={() => paint(name)}
  >
    <span style:background={colors[name]} style:color={colors[name]}></span>
  </button>
{/each}
<span class="divider"></span>
<button
  type="button"
  aria-label={i18n.t.undo}
  title={i18n.t.undo + ' · ' + shortcutLabel('CommandOrControl+Z')}
  disabled={!canUndo}
  onmousedown={(e) => e.preventDefault()}
  onclick={undo}
>
  <Undo2 size={17} />
</button>

<style>
  button {
    display: grid;
    place-items: center;
    width: 34px;
    height: 32px;
    border-radius: 7px;
    color: var(--muted-foreground);
  }
  button:enabled:hover {
    background: var(--qb-hover);
  }
  button:disabled {
    opacity: 0.35;
  }
  button:not(.swatch)[aria-pressed='true'] {
    background: var(--qb-selection);
    color: var(--foreground);
  }
  .swatch {
    width: 24px;
  }
  .swatch span {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--foreground) 15%, transparent);
  }
  .swatch[aria-pressed='true'] span {
    outline: 1.5px solid currentColor;
    outline-offset: 2px;
  }
  :global(.dark) .swatch.black[aria-pressed='true'] span {
    outline-color: white;
  }
  .divider {
    height: 20px;
    width: 1px;
    background: var(--border);
    margin: 0 10px;
  }
  @media (max-width: 620px) {
    button {
      width: 28px;
    }
    .swatch {
      width: 22px;
    }
    .divider {
      margin: 0 4px;
    }
  }
</style>
