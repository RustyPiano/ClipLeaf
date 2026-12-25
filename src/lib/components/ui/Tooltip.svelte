<script lang="ts">
  import { clipboardStore } from '$lib/stores/clipboard.svelte';

  const DELAY = 500;
  const GRACE = 80;
  const GAP = 6;
  const MARGIN = 8;

  let bubble: HTMLDivElement;
  let trigger: HTMLElement | null = null;
  let timer: ReturnType<typeof setTimeout>;
  let pointerX: number | undefined;
  let pointerY: number | undefined;
  let text = $state('');
  let keys = $state<string>();
  let shown = $state(false);
  let switching = $state(false);

  function isClipped(element: HTMLElement) {
    return [element, ...element.querySelectorAll<HTMLElement>('*')].some(
      (node) =>
        node.clientWidth > 0 &&
        (node.scrollWidth > node.clientWidth || node.scrollHeight > node.clientHeight + 1) &&
        getComputedStyle(node).overflow !== 'visible'
    );
  }

  function read() {
    if (!trigger?.isConnected || !trigger.dataset.tip) return dismiss();
    if (trigger.dataset.tipClipped !== undefined && !isClipped(trigger)) return dismiss();
    text = trigger.dataset.tip;
    keys = trigger.dataset.tipKeys;
  }

  function show() {
    if (!trigger?.isConnected) return dismiss();
    const host = trigger.closest<HTMLElement>('dialog, [data-os]')!;
    if (bubble.parentElement !== host) {
      host.append(bubble);
      void bubble.offsetWidth;
    }
    switching = shown;
    shown = true;
    read();
  }

  function dismiss() {
    clearTimeout(timer);
    switching = true;
    shown = false;
  }

  function target(next: HTMLElement | null) {
    if (next === trigger) return;
    trigger = next;
    clearTimeout(timer);
    if (!next) {
      timer = setTimeout(() => {
        switching = false;
        shown = false;
      }, GRACE);
    } else if (shown) show();
    else timer = setTimeout(show, DELAY);
  }

  function place() {
    const { left, right, top, bottom, width, height } = trigger!.getBoundingClientRect();
    const { offsetWidth, offsetHeight } = bubble;
    const clamp = (value: number, size: number, limit: number) =>
      Math.max(MARGIN, Math.min(value, limit - size - MARGIN));
    let x = clamp(left + width / 2 - offsetWidth / 2, offsetWidth, innerWidth);
    let y = bottom + GAP;
    if (y + offsetHeight > innerHeight - MARGIN) y = top - GAP - offsetHeight;
    if (y < MARGIN) {
      const beside = right + GAP;
      x = beside + offsetWidth > innerWidth - MARGIN ? left - GAP - offsetWidth : beside;
      y = clamp(top + height / 2 - offsetHeight / 2, offsetHeight, innerHeight);
    }
    bubble.style.left = Math.round(x) + 'px';
    bubble.style.top = Math.round(y) + 'px';
  }

  $effect(() => {
    if (!shown) return;
    void text;
    void keys;
    place();
  });

  $effect(() => {
    if (!shown) return;
    const observer = new MutationObserver((records) => {
      if (records.every(({ target }) => bubble.contains(target))) return;
      read();
      if (shown) place();
    });
    observer.observe(document.body, {
      subtree: true,
      childList: true,
      attributeFilter: ['data-tip', 'data-tip-keys'],
    });
    return () => observer.disconnect();
  });

  $effect(() => {
    if (clipboardStore.quickbarOpen) return;
    dismiss();
    trigger = null;
    pointerX = pointerY = undefined;
  });
</script>

<svelte:window onblur={dismiss} onresize={dismiss} />
<svelte:document
  onpointermove={({ target: element, pointerType, buttons, clientX, clientY }) => {
    const moved = pointerX !== undefined && (clientX !== pointerX || clientY !== pointerY);
    pointerX = clientX;
    pointerY = clientY;
    if (!moved || pointerType === 'touch' || buttons) return;
    target((element as Element).closest('[data-tip]'));
  }}
  onpointerout={({ target: element, relatedTarget }) => {
    if (trigger?.contains(element as Node) && !trigger.contains(relatedTarget as Node | null))
      target(null);
  }}
  onpointerdowncapture={dismiss}
  onkeydowncapture={dismiss}
  onscrollcapture={({ target: scroller }) => {
    if (trigger && (scroller as Node).contains(trigger)) dismiss();
  }}
  onfocusin={({ target: element }) => {
    const next = (element as Element).closest<HTMLElement>('[data-tip]');
    if (next?.matches(':focus-visible')) target(next);
  }}
  onfocusout={({ target: element }) => {
    if (trigger && (element as Element).closest('[data-tip]') === trigger) target(null);
  }}
/>

<div class="contents">
  <div bind:this={bubble} class={['tip', { shown, switching }]} aria-hidden="true">
    <span>{text}</span>
    {#if keys}<kbd class="kbd-keycap">{keys}</kbd>{/if}
  </div>
</div>

<style>
  .tip {
    position: fixed;
    z-index: 10001;
    top: 0;
    left: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    width: max-content;
    max-width: min(320px, calc(100vw - 16px));
    padding: 4px 8px;
    border: 0.5px solid var(--tip-border);
    border-radius: 7px;
    background: var(--tip-bg);
    box-shadow: 0 4px 14px rgb(0 0 0 / 14%);
    color: var(--foreground);
    font: 12px/1.45 var(--font-sans);
    text-align: left;
    pointer-events: none;
    opacity: 0;
    visibility: hidden;
    transition:
      opacity var(--motion-fast) ease-out,
      visibility var(--motion-fast);
  }
  .tip.shown {
    opacity: 1;
    visibility: visible;
  }
  .tip.switching {
    transition: none;
  }
  .tip span {
    display: -webkit-box;
    min-width: 0;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 8;
    line-clamp: 8;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }
  .tip kbd {
    flex: none;
  }
  :global([data-os='win']) .tip {
    border-radius: 4px;
  }
</style>
