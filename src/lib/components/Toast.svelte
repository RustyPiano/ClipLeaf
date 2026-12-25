<script lang="ts">
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { fade, motionDuration } from '$lib/motion';
  import { fly } from 'svelte/transition';
  import { Check, AlertCircle, Info, Star } from 'lucide-svelte';
  function holdTimer(node: HTMLElement, hold: (value: boolean) => void) {
    const update = () => hold(node.matches(':hover, :focus-within'));
    node.addEventListener('pointerenter', update);
    node.addEventListener('pointerleave', update);
    node.addEventListener('focusin', update);
    node.addEventListener('focusout', update);
    return () => {
      node.removeEventListener('pointerenter', update);
      node.removeEventListener('pointerleave', update);
      node.removeEventListener('focusin', update);
      node.removeEventListener('focusout', update);
      hold(false);
    };
  }

  function leave(node: HTMLElement) {
    const { width, bottom } = node.getBoundingClientRect();
    const parent = node.parentElement!.getBoundingClientRect();
    node.style.position = 'absolute';
    node.style.width = width + 'px';
    node.style.maxWidth = 'none';
    node.style.bottom = parent.bottom - bottom + 'px';
    return fade(node, { speed: 'fast' });
  }

  let { inline = false }: { inline?: boolean } = $props();
</script>

<div
  class={inline
    ? 'pointer-events-none relative z-30 col-start-1 row-start-2 h-0 min-w-0'
    : 'pointer-events-none fixed bottom-11 left-1/2 z-[9999] -translate-x-1/2'}
  role="status"
  aria-live="polite"
  aria-atomic="true"
>
  <div
    class={[
      'flex flex-col items-center gap-1.5',
      inline ? 'absolute inset-x-2 bottom-2' : 'relative',
    ]}
  >
    {#each toastStore.toasts as toast (toast.id)}
      <div
        {@attach (node) => holdTimer(node, toast.hold)}
        class="qb-toast-pill pointer-events-auto flex max-w-full items-center justify-center gap-1.5 rounded-full px-3.5 py-1.5 text-xs font-medium shadow-lg"
        in:fly={{ y: 8, duration: motionDuration('base') }}
        out:leave
      >
        {#if toast.type === 'success'}
          <Check class="h-3.5 w-3.5 flex-none text-emerald-400" />
        {:else if toast.type === 'error'}
          <AlertCircle class="h-3.5 w-3.5 flex-none text-rose-400" />
        {:else if toast.type === 'pin'}
          <Star class="h-3.5 w-3.5 flex-none fill-current text-amber-400" />
        {:else}
          <Info class="h-3.5 w-3.5 flex-none text-zinc-400" />
        {/if}
        <span class="min-w-0 [overflow-wrap:anywhere]">{toast.message}</span>
        {#if toast.undo}
          <button
            aria-label={i18n.t.undo}
            type="button"
            class="pointer-events-auto shrink-0 px-1 underline"
            onclick={() => toastStore.undo(toast.id)}
          >
            {i18n.t.undo} <kbd>{shortcutLabel('CommandOrControl+Z')}</kbd>
          </button>
        {:else if toast.action}
          <button
            class="pointer-events-auto shrink-0 px-1 underline"
            type="button"
            onclick={toast.action.run}
          >
            {toast.action.label}
          </button>
        {/if}
      </div>
    {/each}
  </div>
</div>
