<script lang="ts">
  import SwapLabel from '$lib/components/ui/SwapLabel.svelte';
  import { Check, Copy } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import type { ParsedColor } from '$lib/utils/clip-items';

  let {
    color,
    selected,
    copied,
    onCopy,
  }: {
    color: ParsedColor;
    selected: ReadonlySet<number>;
    copied: string | number | null;
    onCopy: (value: string, label: string) => void;
  } = $props();
</script>

<section class="flex min-h-full flex-col justify-end">
  {#if color.hex.length > 7}
    <div class="img-checkerboard mb-3 min-h-16 flex-1 overflow-hidden rounded-xl">
      <div class="h-full min-h-16" style:background-color={color.css}></div>
    </div>
  {/if}
  {#each [['HEX', color.hex], ['RGB', color.rgb], ['HSL', color.hsl]] as [label, value], index (label)}
    <div class="group -mx-3 flex items-center">
      <button
        type="button"
        data-part={index}
        class="format"
        class:hex={!index}
        aria-pressed={selected.has(index)}
        onmousedown={(event) => event.preventDefault()}
      >
        {#if index}<span>{label}</span>{/if}{value}
      </button>

      <button
        type="button"
        class="preview-icon-btn opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
        aria-label={i18n.t.copy + ' ' + label}
        data-tip={i18n.t.copy + ' ' + label}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => onCopy(value, label)}
      >
        <SwapLabel value={copied === label} instant={copied === label}>
          {#if copied === label}<Check size={15} />{:else}<Copy size={15} />{/if}
        </SwapLabel>
      </button>
    </div>
  {/each}
</section>

<style>
  .format {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 18px;
    text-align: left;
    overflow-wrap: anywhere;
    padding: 9px 12px;
    border-radius: 8px;
    font: 13.5px/1.6 var(--font-mono);
  }
  .format:hover {
    background: var(--qb-hover);
  }
  .format[aria-pressed='true'] {
    background: var(--qb-pick);
  }
  .format span {
    color: var(--muted-foreground);
    width: 34px;
  }
  .hex {
    font-size: clamp(24px, 7vw, 38px);
    line-height: 1.35;
    font-weight: 600;
    letter-spacing: -0.02em;
    margin-bottom: 6px;
  }
</style>
