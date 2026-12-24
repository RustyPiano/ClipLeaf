<script module lang="ts">
  export const tools = ['rect', 'arrow', 'pen', 'text', 'mask', 'crop'] as const;
</script>

<script lang="ts">
  import { quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { Square, Pencil, Type, Crop, Redo2, Undo2, MousePointer2, X } from 'lucide-svelte';
  import ArrowIcon from './ArrowIcon.svelte';
  import CoverIcon from './CoverIcon.svelte';
  import { i18n } from '$lib/i18n';
  import { colors, type Tool, type Color } from './model';

  let {
    tool,
    color,
    canUndo,
    canRedo,
    choose,
    paint,
    step,
    selectedText,
    clearSelection,
    uncrop,
  }: {
    tool: Tool;
    color: Color;
    canUndo: boolean;
    canRedo: boolean;
    choose: (tool: Tool) => void;
    paint: (color: Color) => void;
    step: (forward: boolean) => void;
    selectedText: string;
    clearSelection: () => void;
    uncrop?: () => void;
  } = $props();
  const zh = $derived(i18n.locale === 'zh-CN');
  const icons = [Square, ArrowIcon, Pencil, Type, CoverIcon, Crop];
  const labels = $derived(
    zh
      ? ['矩形', '箭头', '画笔', '文字', '遮盖', '裁剪']
      : ['Rectangle', 'Arrow', 'Pen', 'Text', 'Cover', 'Crop']
  );
  const names = $derived(
    zh ? ['红色', '黄色', '蓝色', '黑色'] : ['Red', 'Yellow', 'Blue', 'Black']
  );
</script>

<button
  type="button"
  class="pressable"
  data-tip={zh ? '选择文字' : 'Select text'}
  aria-label={zh ? '选择文字' : 'Select text'}
  aria-pressed={tool === 'select'}
  onmousedown={(event) => event.preventDefault()}
  onclick={() => choose('select')}
>
  <MousePointer2 size={18} />
  {#if tool === 'select'}<span class="name">{zh ? '选择文字' : 'Select text'}</span>{/if}
</button>
{#each tools as name, i (name)}
  {@const Icon = icons[i]}
  <button
    type="button"
    class="pressable"
    aria-label={labels[i]}
    aria-pressed={tool === name}
    data-tip={labels[i]}
    data-tip-keys={String(i + 1)}
    onmousedown={(e) => e.preventDefault()}
    onclick={() => choose(name)}
  >
    <Icon size={18} />
    {#if tool === name}<span class="name">{labels[i]}</span>{/if}
  </button>
{/each}
<span class="divider"></span>
{#if tool === 'select'}
  {#if selectedText}<button class="pressable clear" type="button" onclick={clearSelection}>
      <X size={14} />{selectedText}
    </button>{/if}
{:else}
  {#if tool === 'crop'}
    {#if uncrop}<button type="button" class="pressable clear" onclick={uncrop}>
        {zh ? '取消裁剪' : 'Reset crop'}
      </button>{/if}
  {:else}
    {#each Object.keys(colors) as key, i (key)}
      {@const name = key as Color}
      <button
        type="button"
        class="pressable swatch"
        class:black={name === 'black'}
        aria-label={names[i]}
        data-tip={names[i]}
        aria-pressed={color === name}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => paint(name)}
      >
        <span style:background={colors[name]} style:color={colors[name]}></span>
      </button>
    {/each}
  {/if}
  <span class="divider"></span>
  <button
    type="button"
    class="pressable"
    aria-label={i18n.t.undo}
    data-tip={i18n.t.undo}
    data-tip-keys={quickbarLabel('undo')}
    disabled={!canUndo}
    onmousedown={(e) => e.preventDefault()}
    onclick={() => step(false)}
  >
    <Undo2 size={18} />
  </button>
  <button
    type="button"
    class="pressable"
    aria-label={i18n.t.redo}
    data-tip={i18n.t.redo}
    data-tip-keys={quickbarLabel('redo')}
    disabled={!canRedo}
    onmousedown={(event) => event.preventDefault()}
    onclick={() => step(true)}
  >
    <Redo2 size={18} />
  </button>
{/if}

<style>
  .name {
    display: none;
  }
  button.clear {
    width: auto;
    display: flex;
    gap: 4px;
    align-items: center;
    padding: 0 8px;
    font-size: 13px;
  }
  @media (min-width: 795px) {
    button:not(.swatch)[aria-pressed='true'] {
      width: auto;
      display: flex;
      gap: 6px;
      padding: 0 9px;
    }
    .name {
      display: inline;
      font-size: 13px;
    }
  }
  button :global(svg) {
    stroke-width: 2;
  }
  button {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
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
    width: 28px;
  }
  .swatch span {
    width: 15px;
    height: 15px;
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
      width: 25px;
    }
    .swatch {
      width: 21px;
    }
    .divider {
      margin: 0 4px;
    }
  }
</style>
