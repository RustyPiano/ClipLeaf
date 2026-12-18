<script lang="ts">
  import { Check, Copy } from 'lucide-svelte';
  import type { ParsedColor } from '$lib/utils/clip-items';

  let {
    color,
    multi,
    copied,
    onCopy,
  }: {
    color: ParsedColor;
    multi: boolean;
    copied: string | number | null;
    onCopy: (value: string, label: string) => void;
  } = $props();
</script>

<div class="flex flex-col gap-4">
  <div class="img-checkerboard h-24 w-full overflow-hidden rounded-lg border border-border">
    <div class="h-full w-full" style:background-color={color.css}></div>
  </div>
  <div class="divide-y divide-border border-y border-border">
    {#each [['HEX', color.hex], ['RGB', color.rgb], ['HSL', color.hsl]] as [label, value] (label)}
      <button
        type="button"
        class="group flex w-full items-center justify-between py-2 text-left enabled:hover:text-foreground"
        disabled={multi}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => onCopy(value, label)}
      >
        <span class="text-[11px] text-muted-foreground">{label}</span>
        <span class="flex items-center gap-2 font-mono text-xs text-foreground">
          {value}
          {#if copied === label}
            <Check class="qb-success-text h-3.5 w-3.5" />
          {:else if !multi}
            <Copy
              class="h-3.5 w-3.5 text-muted-foreground/40 transition-colors group-hover:text-foreground"
            />
          {/if}
        </span>
      </button>
    {/each}
  </div>
</div>
