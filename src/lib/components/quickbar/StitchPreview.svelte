<script lang="ts">
  import { getAbortSignal, tick, untrack } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { X } from 'lucide-svelte';
  import { expand, fade, motionDuration, motionEasing } from '$lib/motion';
  import { i18n } from '$lib/i18n';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { selectionOutput } from '$lib/stores/selection-output.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import type { ClipItem, PasteMode } from '$lib/types';
  import { stitchLayout } from '$lib/utils/stitch';
  import { userError } from '$lib/utils/user-error';
  import ClipImage from '../preview/ClipImage.svelte';
  import ZoomControls from '../preview/ZoomControls.svelte';
  import { Viewport } from '../preview/viewport.svelte';
  import { slidingIndicator } from './sliding-indicator';

  type Box = { left: number; top: number; width: number; height: number };

  const MAX_ORIGINAL_BYTES = 16 * 1024 * 1024;
  const EDGE = 28;

  let {
    items,
    options,
    horizontal,
    active = true,
    minimum = 1,
    error = $bindable(''),
    onDirection,
    onReorder,
    onRemove,
  }: {
    items: ClipItem[];
    options: string[];
    horizontal: boolean;
    active?: boolean;
    minimum?: number;
    error?: string;
    onDirection: (horizontal: boolean) => void;
    onReorder: (ids: string[]) => void;
    onRemove: (id: string) => void;
  } = $props();

  const zh = $derived(i18n.locale === 'zh-CN');
  const busy = $derived(clipboardStore.interactionPending || clipActions.isUsing);
  const align = $derived(selectionOutput.align);
  const loaded = new SvelteMap<string, { original: boolean; width: number; height: number }>();
  const sizes = $derived(
    items.map(({ id, imageWidth, imageHeight }) => {
      if (imageWidth && imageHeight) return { width: imageWidth, height: imageHeight };
      const { width, height } = loaded.get(id) ?? { width: 1, height: 1 };
      return { width, height };
    })
  );
  const measured = $derived(
    items.every((item) => item.imageWidth || loaded.get(item.id)?.original)
  );
  const uneven = $derived(
    sizes.some((size) =>
      horizontal ? size.height !== sizes[0].height : size.width !== sizes[0].width
    )
  );
  const layout = $derived(stitchLayout(sizes, horizontal, align));
  const layoutKey = $derived(
    JSON.stringify([horizontal, align, sizes, items.map((item) => item.id)])
  );
  const alignLabel = $derived(
    horizontal ? (zh ? '统一高度' : 'Same height') : zh ? '统一宽度' : 'Same width'
  );

  const insets = { left: 22, right: 22, top: 4, bottom: 16 };
  let dragging = $state('');
  const viewport: Viewport = new Viewport(
    () => {
      const longest = Math.max(...layout.rects.map(length));
      const room = horizontal
        ? viewport.width - insets.left - insets.right
        : viewport.height - insets.top - insets.bottom;
      return {
        area: { x: 0, y: 0, width: layout.width, height: layout.height },
        insets,
        limit: 1,
        fillLimit: room / longest,
      };
    },
    () => !!dragging
  );
  const boxes = $derived(
    layout.rects.map((rect) => ({
      left: viewport.view.x + rect.x * viewport.view.scale,
      top: viewport.view.y + rect.y * viewport.view.scale,
      width: rect.width * viewport.view.scale,
      height: rect.height * viewport.view.scale,
    }))
  );
  let stage = $state<HTMLDivElement>();

  function length(rect: { width: number; height: number }) {
    return horizontal ? rect.width : rect.height;
  }

  function sharp(item: ClipItem, box: Box) {
    if (item.contentBytes > MAX_ORIGINAL_BYTES) return false;
    const visible =
      box.left < viewport.width &&
      box.top < viewport.height &&
      box.left + box.width > 0 &&
      box.top + box.height > 0;
    const shown = loaded.get(item.id);
    if (!visible || !shown || shown.original) return false;
    return !item.imageWidth || box.width * window.devicePixelRatio > shown.width;
  }

  const moving = new WeakMap<Element, Animation>();
  let before: Map<string, Box> | undefined;

  function pieces() {
    return stage!.querySelectorAll<HTMLElement>('[data-stitch]:not([inert])');
  }

  function measure() {
    const origin = stage!.getBoundingClientRect();
    return new Map(
      Array.from(pieces(), (node) => {
        const { left, top, width, height } = node.getBoundingClientRect();
        const box = { left: left - origin.left, top: top - origin.top, width, height };
        return [node.dataset.stitch!, box];
      })
    );
  }

  function glide(from: Map<string, Box>) {
    const duration = motionDuration('slow');
    if (!duration) return;
    for (const node of pieces()) moving.get(node)?.cancel();
    const to = measure();
    for (const node of pieces()) {
      const id = node.dataset.stitch!;
      const start = from.get(id);
      const end = to.get(id)!;
      if (!start || id === dragging) continue;
      if (
        Math.abs(start.left - end.left) < 0.1 &&
        Math.abs(start.top - end.top) < 0.1 &&
        Math.abs(start.width - end.width) < 0.1 &&
        Math.abs(start.height - end.height) < 0.1
      )
        continue;
      const frame = {
        offset: 0,
        left: start.left + 'px',
        top: start.top + 'px',
        width: start.width + 'px',
        height: start.height + 'px',
      };
      moving.set(node, node.animate([frame], { duration, easing: motionEasing() }));
    }
  }

  $effect.pre(() => {
    void layoutKey;
    before = untrack(() => (stage ? measure() : undefined));
  });
  $effect(() => {
    void layoutKey;
    const from = before;
    before = undefined;
    if (!from) return;
    untrack(() => {
      glide(from);
      const added = items.findIndex((item) => !from.has(item.id));
      if (added >= 0) viewport.reveal(layout.rects[added]);
    });
  });

  let retry = $state(0);
  let pending = $state(false);
  const imageKey = $derived(
    active && !clipboardStore.interactionPending && !dragging && items.length > 1
      ? JSON.stringify([horizontal, align, items.map(({ id, imageVersion }) => [id, imageVersion])])
      : ''
  );
  let prepare: (() => Promise<number | undefined>) | undefined;
  $effect.pre(() => {
    error = '';
    pending = false;
    void retry;
    if (!imageKey) return;
    const signal = getAbortSignal();
    const ids = untrack(() => items.map((item) => item.id));
    const [side, same] = untrack(() => [horizontal, align]);
    pending = true;
    async function generate() {
      try {
        return await clipActions.prepareStitch(signal, ids, side, same);
      } catch (reason) {
        if (!signal.aborted) error = userError(reason);
      } finally {
        if (!signal.aborted) pending = false;
      }
    }
    let request: Promise<number | undefined> | undefined;
    prepare = () => (request ??= generate());
    const timer = setTimeout(prepare, 90);
    return () => {
      clearTimeout(timer);
      prepare = undefined;
    };
  });

  export async function take(mode: PasteMode) {
    if (dragging || error) return false;
    const revision = selectionStore.beginUse();
    const token = await prepare?.();
    if (token === undefined || !selectionStore.isCurrentUse(revision)) return false;
    const used = await clipActions.useImage({ token, tier: null }, mode);
    if (!used || clipboardStore.keepOpen) retry++;
    return used;
  }

  function choose(value: boolean) {
    if (value === horizontal) return;
    selectionStore.beginUse();
    viewport.reset(false);
    onDirection(value);
  }

  export function cycle(delta: number) {
    if (items.length < 2) return false;
    const next = Number(horizontal) + delta;
    if (next === 0 || next === 1) choose(next === 1);
    return true;
  }

  function toggleAlign() {
    selectionStore.beginUse();
    viewport.reset(false);
    selectionOutput.align = !align;
  }

  function move(id: string, to: number) {
    const ids = items.map((item) => item.id);
    const from = ids.indexOf(id);
    if (from < 0 || to === from || to < 0 || to >= ids.length || busy) return false;
    ids.splice(from, 1);
    ids.splice(to, 0, id);
    onReorder(ids);
    return true;
  }

  async function keydown(event: KeyboardEvent, id: string, index: number) {
    const [back, forward] = horizontal ? ['ArrowLeft', 'ArrowRight'] : ['ArrowUp', 'ArrowDown'];
    if (event.key !== back && event.key !== forward) return;
    event.preventDefault();
    const button = event.currentTarget as HTMLElement;
    const to = index + (event.key === back ? -1 : 1);
    if (!move(id, to)) return;
    await tick();
    button.focus({ preventScroll: true });
    viewport.reveal(layout.rects[to]);
  }

  let press: { id: string; x: number; y: number; grab: number } | undefined;
  let pointer = 0;
  let position = $state(0);

  function along(point: { x: number; y: number }) {
    return horizontal ? point.x : point.y;
  }

  function down(event: PointerEvent) {
    press = undefined;
    const image = (event.target as Element).closest<HTMLElement>('[data-image]');
    if (!image || event.button !== 0 || !event.isPrimary || busy || items.length < 2) return;
    const id = image.dataset.image!;
    const box = boxes[items.findIndex((item) => item.id === id)];
    const grab = along(viewport.point(event)) - (horizontal ? box.left : box.top);
    press = { id, x: event.clientX, y: event.clientY, grab };
  }

  function drag(event: PointerEvent) {
    if (!press || !event.isPrimary) return;
    if (!dragging) {
      if (Math.hypot(event.clientX - press.x, event.clientY - press.y) < 3) return;
      viewport.pan(viewport.view, 0, 0);
      stage!.setPointerCapture(event.pointerId);
      dragging = press.id;
    }
    pointer = along(viewport.point(event));
    place();
  }

  function place() {
    const index = items.findIndex((item) => item.id === dragging);
    if (!press || index < 0) return;
    const { scale } = viewport.view;
    const start = along(viewport.view);
    const total = (horizontal ? layout.width : layout.height) * scale;
    const size = length(layout.rects[index]) * scale;
    position = Math.max(start, Math.min(start + total - size, pointer - press.grab));
    let slot = start;
    let to = 0;
    let nearest = Math.abs(position - slot);
    for (const [i, rect] of layout.rects.filter((_, i) => i !== index).entries()) {
      slot += length(rect) * scale;
      const distance = Math.abs(position - slot);
      if (distance < nearest) {
        nearest = distance;
        to = i + 1;
      }
    }
    move(dragging, to);
  }

  async function drop() {
    press = undefined;
    if (!dragging) return;
    const from = measure();
    dragging = '';
    await tick();
    glide(from);
  }

  $effect(() => {
    if (!dragging) return;
    let last = performance.now();
    let frame = requestAnimationFrame(function scroll(now) {
      const end = horizontal ? viewport.width : viewport.height;
      const excess = Math.min(0, pointer - EDGE) + Math.max(0, pointer - end + EDGE);
      if (excess) {
        const speed = Math.max(-1, Math.min(1, excess / EDGE)) * 0.65;
        const shift = -speed * Math.min(now - last, 32);
        viewport.pan(viewport.view, horizontal ? shift : 0, horizontal ? 0 : shift);
        place();
      }
      last = now;
      frame = requestAnimationFrame(scroll);
    });
    return () => cancelAnimationFrame(frame);
  });

  function zoomKey(event: KeyboardEvent) {
    if (event.defaultPrevented || confirmStore.open || stage?.closest('[inert]')) return;
    viewport.key(event);
  }
</script>

<svelte:window onkeydown={zoomKey} />

<div class="flex min-h-0 flex-1 flex-col">
  {#if items.length > 1}
    <div transition:expand class="shrink-0">
      <div class="flex h-[42px] items-center gap-2 px-[22px] pb-2">
        <div
          {@attach slidingIndicator}
          class="qb-tabs flex shrink-0 rounded-[9px] p-0.5 text-[13px]"
          role="group"
          aria-label={zh ? '拼接方向' : 'Direction'}
        >
          {#each options as label, index (label)}
            <button
              type="button"
              class="rounded-[7px] px-3 py-[5px]"
              aria-pressed={index === Number(horizontal)}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => choose(index === 1)}
            >
              {label}
            </button>
          {/each}
        </div>
        {#if uneven}
          <button
            transition:fade={{ speed: 'fast' }}
            type="button"
            class="qb-action shrink-0"
            aria-pressed={align}
            onmousedown={(event) => event.preventDefault()}
            onclick={toggleAlign}
          >
            {alignLabel}
          </button>
        {/if}
        <span
          class="ml-auto min-w-0 text-right text-[11.5px] leading-[1.35] tabular-nums text-muted-foreground"
        >
          {#if measured}
            <span data-stitch-size class="whitespace-nowrap">
              {layout.width} × {layout.height}
            </span>
            {#if layout.percent < 100}
              <span class="whitespace-nowrap">
                {zh ? '已缩小到 ' + layout.percent + '%' : 'scaled to ' + layout.percent + '%'}
              </span>
            {/if}
          {/if}
        </span>
      </div>
    </div>
  {/if}
  {#if error}
    <div transition:expand class="shrink-0">
      <p role="alert" class="px-[22px] pb-2 text-[13px] text-destructive">{error}</p>
    </div>
  {/if}
  <div data-zoom-area class="relative min-h-0 flex-1">
    <div
      bind:this={stage}
      role="group"
      aria-label={i18n.format(i18n.t.selectedCount, { n: items.length })}
      aria-busy={pending}
      data-stitch-stage
      class="absolute inset-0 overflow-clip select-none"
      class:dragging
      bind:clientWidth={viewport.width}
      bind:clientHeight={viewport.height}
      {@attach viewport.attach}
      onpointerdown={down}
      onpointermove={drag}
      onpointerup={() => (press = undefined)}
      onlostpointercapture={drop}
      ondblclick={(event) => {
        if (!(event.target as Element).closest('[data-remove]'))
          viewport.toggle(viewport.point(event));
      }}
    >
      <div
        data-stitch=""
        class="paper"
        style:left={viewport.view.x + 'px'}
        style:top={viewport.view.y + 'px'}
        style:width={layout.width * viewport.view.scale + 'px'}
        style:height={layout.height * viewport.view.scale + 'px'}
      ></div>
      {#each items as item, index (item.id)}
        {@const box = boxes[index]}
        {@const lifted = dragging === item.id}
        {@const left = lifted && horizontal ? position : box.left}
        {@const top = lifted && !horizontal ? position : box.top}
        <div
          transition:fade={{ speed: 'fast' }}
          data-stitch={item.id}
          class="piece"
          class:lifted
          style:left={left + 'px'}
          style:top={top + 'px'}
          style:width={box.width + 'px'}
          style:height={box.height + 'px'}
        >
          <button
            type="button"
            data-image={item.id}
            class="image"
            aria-label={(zh ? '第 ' + (index + 1) + ' 张，共 ' : index + 1 + ' of ') +
              items.length +
              (zh ? ' 张，' : ', ') +
              sizes[index].width +
              ' × ' +
              sizes[index].height}
            onmousedown={(event) => event.preventDefault()}
            onkeydown={(event) => keydown(event, item.id, index)}
          >
            {#if item.imageVersion}
              <ClipImage
                id={item.id}
                version={item.imageVersion}
                original={sharp(item, box)}
                onShow={(image) => loaded.set(item.id, image)}
              />
            {/if}
          </button>
          {#if items.length > minimum}
            <button
              type="button"
              data-remove
              class="pressable remove"
              style:top={Math.max(6, Math.min(box.height - 30, 6 - top)) + 'px'}
              style:right={Math.max(
                6,
                Math.min(box.width - 30, left + box.width - viewport.width + 6)
              ) + 'px'}
              aria-label={zh ? '移出' : 'Remove'}
              disabled={busy}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => onRemove(item.id)}
            >
              <X size={14} />
            </button>
          {/if}
        </div>
      {/each}
    </div>
    <ZoomControls {viewport} quiet />
  </div>
</div>

<style>
  .paper,
  .piece {
    position: absolute;
  }
  .paper {
    background: #fff;
    box-shadow:
      0 0 0 1px var(--qb-divider),
      0 6px 20px rgb(0 0 0 / 10%);
  }
  .image {
    display: block;
    width: 100%;
    height: 100%;
    cursor: grab;
    touch-action: none;
  }
  .image:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: -2px;
  }
  .dragging,
  .dragging .image {
    cursor: grabbing;
  }
  .lifted {
    z-index: 2;
    box-shadow:
      0 0 0 1px var(--border),
      0 10px 28px rgb(0 0 0 / 0.28);
  }
  .remove {
    position: absolute;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--card);
    color: var(--foreground);
    box-shadow:
      0 0 0 1px var(--border),
      0 2px 6px rgb(0 0 0 / 0.18);
    opacity: 0;
    transition:
      opacity var(--motion-fast),
      scale var(--motion-fast);
  }
  .piece:hover .remove,
  .piece:focus-within .remove {
    opacity: 1;
  }
  .dragging .remove {
    opacity: 0;
  }
</style>
