<script lang="ts">
  import type { Snippet } from 'svelte';
  import { i18n } from '$lib/i18n';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import type { PasteMode } from '$lib/types';
  import { CornerDownLeft } from 'lucide-svelte';

  let {
    label,
    primaryLabel,
    disabled = false,
    children,
    tools,
    busy,
    ready,
    error,
    onExit,
    onUse,
    onKey,
  }: {
    label: string;
    primaryLabel?: string;
    disabled?: boolean;
    children: Snippet;
    tools: Snippet;
    busy: boolean;
    ready: boolean;
    error: string;
    onExit: () => void;
    onUse: (mode: PasteMode) => void;
    onKey: (event: KeyboardEvent) => void;
  } = $props();
  const primary = $derived(primaryLabel ?? (clipboardStore.autoPaste ? i18n.t.paste : i18n.t.copy));
  const alternate = $derived(clipboardStore.autoPaste ? i18n.t.copy : i18n.t.paste);

  function handleKey(event: KeyboardEvent) {
    if (busy || event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
    if (ready) onKey(event);
    if (event.defaultPrevented) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      if (!event.repeat) onExit();
    } else if (
      event.key === 'Enter' &&
      !(event.target instanceof HTMLTextAreaElement) &&
      !(event.target instanceof HTMLButtonElement)
    ) {
      event.preventDefault();
      if (!event.repeat && ready && !disabled)
        onUse(event.metaKey || event.ctrlKey ? 'opposite' : 'default');
    }
  }
</script>

<svelte:window onkeydown={handleKey} />
<section
  aria-label={label}
  class="quickbar-panel fixed inset-0 z-40 flex flex-col overflow-hidden rounded-xl"
  aria-busy={busy}
>
  <div class="relative min-h-0 flex-1 overflow-hidden bg-[var(--qb-selection)]" inert={busy}>
    {@render children()}
  </div>
  {#if error}<div
      role="alert"
      class="absolute top-3 left-1/2 -translate-x-1/2 rounded-lg bg-card px-3 py-2 text-xs text-destructive shadow"
    >
      {error}
    </div>{/if}
  <footer
    class="flex shrink-0 items-center border-t text-xs whitespace-nowrap"
    inert={busy || !ready}
  >
    {@render tools()}
    {#if !primaryLabel}
      <button
        type="button"
        class="ml-auto rounded-md px-2 py-1.5 text-muted-foreground hover:bg-accent"
        title={alternate + ' · ' + shortcutLabel('CommandOrControl+Enter')}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => onUse('opposite')}
      >
        {alternate}
      </button>
    {/if}
    <button
      type="button"
      {disabled}
      class="{primaryLabel
        ? 'ml-auto'
        : 'ml-1'} disabled:opacity-55 flex items-center gap-1.5 rounded-md bg-primary px-2.5 py-1.5 font-medium text-primary-foreground hover:bg-primary/90"
      title={primary + ' · ' + shortcutLabel('Enter')}
      onmousedown={(e) => e.preventDefault()}
      onclick={() => onUse('default')}
    >
      {primary}{#if !disabled}<CornerDownLeft
          size={12}
          class="opacity-65"
          aria-hidden="true"
        />{/if}
    </button>
  </footer>
</section>

<style>
  footer {
    padding: 9px 14px;
  }
  @media (max-width: 620px) {
    footer {
      padding: 8px;
    }
    footer button {
      padding-inline: 6px;
    }
  }
</style>
