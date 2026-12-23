<script lang="ts">
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import Toast from '../Toast.svelte';
  import type { Snippet } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { scale } from 'svelte/transition';
  import { growButton } from './grow-button';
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
  function panelTransition(node: HTMLElement, enter: boolean) {
    const duration =
      prefersReducedMotion.current || !clipboardStore.quickbarOpen ? 0 : enter ? 180 : 100;
    if (!onSave) return scale(node, { start: 0.98, duration });
    const color = getComputedStyle(node).backgroundColor;
    return {
      duration: duration && (enter ? 160 : 170),
      css: (t: number) => `background-color:color-mix(in srgb, ${color} ${t * 100}%, transparent)`,
    };
  }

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
  in:panelTransition|global={true}
  out:panelTransition|global={false}
  aria-label={label}
  class="quickbar-panel fixed inset-0 z-40 flex flex-col overflow-hidden rounded-xl"
  aria-busy={busy}
>
  <div class="relative min-h-0 flex-1 overflow-hidden" inert={busy}>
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
    class:tools-enter={!!onSave}
    class="flex shrink-0 flex-wrap items-center gap-x-2 gap-y-1.5 text-xs whitespace-nowrap"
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
        class="qb-go"
        {@attach growButton}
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
  @media (prefers-reduced-motion: no-preference) {
    .tools-enter {
      animation: tools-in 200ms var(--qb-ease);
    }
    @keyframes tools-in {
      from {
        opacity: 0;
        translate: 0 10px;
      }
    }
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
