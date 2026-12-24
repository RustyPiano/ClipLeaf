<script lang="ts">
  import { onMount } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import type { AccessibilityInfo, AccessLevel } from '$lib/types';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { X } from 'lucide-svelte';
  import { i18n, type Locale } from '$lib/i18n';
  import { userError } from '$lib/utils/user-error';
  import appIcon from '../../../src-tauri/icons/128x128.png';

  const panel = getCurrentWindow();
  const t = $derived(i18n.t);
  const zh = $derived(i18n.locale === 'zh-CN');
  let info = $state<AccessibilityInfo>();
  let bundled = $state(false);
  const draggable = $derived(info?.pane === 'accessibility' && bundled);
  let error = $state('');
  let press: PointerEvent | undefined;

  function reportError(reason: unknown) {
    error = userError(reason);
  }

  onMount(() => {
    document.documentElement.classList.add('quickbar-window');
    let level: AccessLevel | undefined;
    const subscription = listen<AccessLevel>('accessibility-level', ({ payload }) => {
      level = payload;
      if (info) info.level = payload;
    });
    void subscription
      .then(() => invoke<[Locale, boolean, AccessibilityInfo]>('accessibility_guide_info'))
      .then(([locale, canDrag, current]) => {
        i18n.setLocale(locale);
        bundled = canDrag;
        info = { pane: current.pane, level: level ?? current.level };
      })
      .catch(reportError);
    return () => void subscription.then((stop) => stop()).catch(reportError);
  });

  function pointerDown(event: PointerEvent) {
    if (event.button !== 0 || !(event.target instanceof Element) || event.target.closest('button'))
      return;
    event.preventDefault();
    if (draggable && event.target instanceof HTMLImageElement) {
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
  class:invisible={!info && !error}
  role="status"
  onpointerdown={pointerDown}
  onpointermove={pointerMove}
  onlostpointercapture={() => (press = undefined)}
>
  <button
    type="button"
    class="pressable absolute top-1.5 right-1.5 grid size-6 place-items-center rounded-full text-muted-foreground hover:bg-muted hover:text-foreground"
    aria-label={t.close}
    onclick={() => panel.close().catch(reportError)}
  >
    <X size={15} />
  </button>
  {#if error}
    <p role="alert" class="text-xs text-destructive">{error}</p>
  {:else if info?.pane === 'protectionOverride'}
    <div class="flex w-full flex-col gap-2 px-1 text-left text-[13px] leading-[18px] text-wrap">
      <div class="flex items-center gap-2 pr-5 font-semibold">
        <img src={appIcon} alt="ClipLeaf" draggable="false" class="size-6" />
        {t.accessibilityTitle}
      </div>
      {#if info.level === 'partial'}
        <p>
          {#if zh}
            现在只能粘贴到你选中的 App。要粘贴到所有 App，请选中 ClipLeaf，点 <strong>−</strong>
            移除，再重新添加并选“<strong>覆盖系统保护</strong>”。
          {:else}
            ClipLeaf can only paste into the apps you chose. To paste anywhere, select ClipLeaf,
            click <strong>−</strong> to remove it, then add it again and choose
            <strong>Override System Protections</strong>.
          {/if}
        </p>
      {:else}
        <ol class="list-decimal space-y-1.5 pl-5 marker:font-semibold">
          {#if zh}
            <li>
              点 <strong>+</strong>，选 ClipLeaf。没有就点“<strong>
                选取App…
              </strong>”，到“应用程序”里选。
            </li>
            <li>点“<strong>覆盖系统保护</strong>”，不要点蓝色的“<strong>选取App</strong>”。</li>
            <li>逐条点“<strong>好</strong>”，再点“<strong>允许系统与App保护覆盖</strong>”。</li>
          {:else}
            <li>
              Click <strong>+</strong> and select ClipLeaf. If it’s missing, click
              <strong>Choose App…</strong> and select it in Applications.
            </li>
            <li>
              Click <strong>Override System Protections</strong>. Avoid the blue
              <strong>Choose Apps</strong> button.
            </li>
            <li>
              Click <strong>OK</strong> for each warning, then
              <strong>Allow System &amp; App Protection Override</strong>.
            </li>
          {/if}
        </ol>
      {/if}
      <p class="text-[12px] leading-4 text-muted-foreground">{t.accessibilityWarning}</p>
    </div>
  {:else if info}
    <img
      src={appIcon}
      alt="ClipLeaf"
      draggable="false"
      class="size-12"
      class:cursor-grab={draggable}
    />
    <p class="font-semibold leading-[18px]">{t.accessibilityEnable}</p>
    {#if draggable}
      <p class="text-xs whitespace-pre-line">{t.accessibilityDrag}</p>
    {:else if info.pane === 'deviceControl'}
      <p class="text-xs">{t.accessibilityAdd}</p>
    {/if}
    <p class="mt-1 text-xs text-muted-foreground">{t.accessibilityReadd}</p>
  {/if}
</div>

<style>
  .guide.quickbar-panel {
    border-radius: 14px;
    background: var(--card);
  }
</style>
