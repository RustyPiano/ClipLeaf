<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { X } from 'lucide-svelte';
  import { i18n, type Locale } from '$lib/i18n';
  import { userError } from '$lib/utils/user-error';
  import appIcon from '../../../src-tauri/icons/128x128.png';

  const panel = getCurrentWindow();
  const t = $derived(i18n.t);
  let bundled = $state<boolean>();
  let error = $state('');
  let press: PointerEvent | undefined;

  function reportError(reason: unknown) {
    error = userError(reason);
  }

  onMount(() => {
    document.documentElement.classList.add('quickbar-window');
    void invoke<[Locale, boolean]>('accessibility_guide_info')
      .then(([locale, canDrag]) => {
        i18n.setLocale(locale);
        bundled = canDrag;
      })
      .catch(reportError);
  });

  function pointerDown(event: PointerEvent) {
    if (event.button !== 0 || !(event.target instanceof Element) || event.target.closest('button'))
      return;
    event.preventDefault();
    if (bundled && event.target instanceof HTMLImageElement) {
      event.target.setPointerCapture(event.pointerId);
      press = event;
    } else {
      void panel.startDragging().catch(reportError);
    }
  }

  function pointerMove(event: PointerEvent) {
    if (press?.pointerId !== event.pointerId || !(event.buttons & 1)) return;
    if (Math.hypot(event.clientX - press.clientX, event.clientY - press.clientY) <= 5) return;
    press = undefined;
    (event.target as Element).releasePointerCapture(event.pointerId);
    error = '';
    void invoke('drag_application').catch(reportError);
  }
</script>

<div
  class="guide quickbar-panel relative flex h-screen select-none flex-col items-center justify-center gap-1.5 px-3 text-center text-balance"
  class:invisible={bundled === undefined && !error}
  role="status"
  onpointerdown={pointerDown}
  onpointermove={pointerMove}
  onlostpointercapture={() => (press = undefined)}
>
  <button
    type="button"
    class="absolute top-1.5 right-1.5 grid size-6 place-items-center rounded-full text-muted-foreground hover:bg-muted hover:text-foreground"
    aria-label={t.close}
    onclick={() => panel.close().catch(reportError)}
  >
    <X size={15} />
  </button>
  <img src={appIcon} alt="ClipLeaf" draggable="false" class="size-12" class:cursor-grab={bundled} />
  <p class="font-semibold leading-[18px]">{t.accessibilityEnable}</p>
  {#if error}
    <p role="alert" class="text-xs text-destructive">{error}</p>
  {:else if bundled}
    <p class="text-xs whitespace-pre-line">{t.accessibilityDrag}</p>
  {/if}
  <p class="mt-1 text-xs text-muted-foreground">{t.accessibilityReadd}</p>
</div>

<style>
  .guide.quickbar-panel {
    border-radius: 14px;
    background: var(--card);
  }
</style>
