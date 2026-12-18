<script lang="ts">
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import Toast from '../Toast.svelte';
  import type { Snippet } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { scale } from 'svelte/transition';
  import { i18n } from '$lib/i18n';
  import { confirmStore } from '$lib/stores/confirm.svelte';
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
    onSave,
    canSave,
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
    onSave?: () => void;
    canSave?: boolean;
    onUse: (mode: PasteMode) => void;
    onKey: (event: KeyboardEvent) => void;
  } = $props();
  const primary = $derived(primaryLabel ?? (clipboardStore.autoPaste ? i18n.t.paste : i18n.t.copy));
  const alternate = $derived(clipboardStore.autoPaste ? i18n.t.copy : i18n.t.paste);
  let panel: HTMLElement;

  function handleKey(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
    if (panel.inert || confirmStore.open) {
      if (panel.inert || event.metaKey || event.ctrlKey) event.preventDefault();
      return;
    }
    if (busy) return;
    if (ready) onKey(event);
    if (event.defaultPrevented) return;
    if (onSave && quickbarAction(event) === 'save') {
      event.preventDefault();
      if (ready && canSave && !event.repeat) onSave();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      if (!event.repeat) onExit();
    } else if (
      event.key === 'Enter' &&
      !(event.target instanceof HTMLTextAreaElement) &&
      !(event.target instanceof HTMLButtonElement)
    ) {
      event.preventDefault();
      if (!event.repeat && ready && !disabled)
        onUse(quickbarAction(event) === 'oppositeAction' ? 'opposite' : 'default');
    }
  }
</script>

<svelte:window onkeydown={handleKey} />
<section
  bind:this={panel}
  in:scale|global={{ start: 0.98, duration: prefersReducedMotion.current ? 0 : 140 }}
  out:scale|global={{
    start: 0.98,
    duration: clipboardStore.quickbarOpen && !prefersReducedMotion.current ? 100 : 0,
  }}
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
  {#if clipboardStore.quickbarOpen}<Toast inline />{/if}
  <footer
    class="flex shrink-0 flex-wrap items-center gap-x-2 gap-y-1.5 border-t text-xs whitespace-nowrap"
    inert={busy || !ready}
  >
    <div class="flex min-w-0 items-center">
      {@render tools()}
    </div>
    <div class="ml-auto flex shrink-0 items-center gap-1">
      <button
        type="button"
        class="rounded-md px-2 py-1.5 text-muted-foreground hover:bg-accent hover:text-foreground"
        title={i18n.t.cancel + ' · Esc'}
        onmousedown={(e) => e.preventDefault()}
        onclick={onExit}
      >
        {i18n.t.cancel}
      </button>
      {#if onSave}
        <button
          type="button"
          disabled={!canSave}
          class="rounded-md px-2 py-1.5 text-muted-foreground enabled:hover:bg-accent enabled:hover:text-foreground disabled:opacity-45"
          title={i18n.t.save + ' · ' + quickbarLabel('save')}
          onmousedown={(e) => e.preventDefault()}
          onclick={onSave}
        >
          {i18n.t.save}
        </button>
      {/if}
      {#if !primaryLabel}
        <button
          type="button"
          class="rounded-md px-2 py-1.5 text-muted-foreground hover:bg-accent hover:text-foreground"
          title={alternate + ' · ' + quickbarLabel('oppositeAction')}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => onUse('opposite')}
        >
          {alternate}
        </button>
      {/if}
      <button
        type="button"
        {disabled}
        class="disabled:opacity-55 flex items-center gap-1.5 rounded-md bg-primary px-2.5 py-1.5 font-medium text-primary-foreground hover:bg-primary/90"
        title={primary + ' · ' + shortcutLabel('Enter')}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => onUse('default')}
      >
        {primary}{#if !disabled}<CornerDownLeft
            size={14}
            class="opacity-65"
            aria-hidden="true"
          />{/if}
      </button>
    </div>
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
