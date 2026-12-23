<script lang="ts">
  import type { ImageTextLine } from '$lib/types';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import {
    imageSelection,
    imageTextBands,
    imageTextLayout,
    imageWord,
    nearestSegment,
  } from '$lib/utils/image-text';

  let {
    lines,
    imageRanges,
    selection = $bindable(null),
    selected,
    onSelect,
    onOpen,
  }: {
    lines: ImageTextLine[];
    imageRanges?: [number, number][];
    selection?: ReturnType<typeof imageSelection> | null;
    selected: ReadonlySet<number>;
    onSelect: (row: number | null) => void;
    onOpen?: () => void;
  } = $props();
  const layout = $derived(imageTextLayout(lines, imageRanges));
  let frame: HTMLDivElement;
  let drag: { pointer: number; anchor: number; focus?: number; x: number; y: number } | null = null;

  const bands = $derived([
    ...imageTextBands(layout.segments, (segment) => segment.matched).map((band) => ({
      ...band,
      kind: 'matched',
    })),
    ...(selection || selected.size
      ? imageTextBands(layout.segments, (segment, index) =>
          selection
            ? index >= selection.first && index <= selection.last
            : selected.has(segment.row)
        ).map((band) => ({ ...band, kind: 'selected' }))
      : []),
  ]);

  export function range() {
    return selection;
  }

  export function clearSelection() {
    const active = !!selection || !!drag;
    selection = null;
    drag = null;
    return active;
  }

  function start(event: PointerEvent, anchor: number) {
    if (event.button !== 0 || !event.isPrimary || clipboardStore.interactionPending) return;
    event.preventDefault();
    clearSelection();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    drag = { pointer: event.pointerId, anchor, x: event.clientX, y: event.clientY };
  }

  function move(event: PointerEvent) {
    if (!drag || drag.pointer !== event.pointerId) return;
    if (!selection && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 3) return;
    const index = nearestSegment(
      layout.segments,
      frame.getBoundingClientRect(),
      event.clientX,
      event.clientY
    );
    if (index === drag.focus) return;
    drag.focus = index;
    onSelect(null);
    selection = imageSelection(layout, drag.anchor, index);
  }

  function finish(event: PointerEvent) {
    if (drag?.pointer !== event.pointerId) return;
    if (drag.focus === undefined) onSelect(layout.segments[drag.anchor].row);
    drag = null;
  }

  let backdrop: { x: number; y: number } | undefined;
</script>

<div
  bind:this={frame}
  aria-hidden="true"
  class:overlay={!onOpen}
  class="absolute inset-0"
  onpointerdown={(event) => {
    backdrop = undefined;
    if (event.target !== event.currentTarget || event.button !== 0) return;
    backdrop = { x: event.clientX, y: event.clientY };
  }}
  onpointerup={(event) => {
    finish(event);
    if (backdrop) {
      if (Math.hypot(event.clientX - backdrop.x, event.clientY - backdrop.y) < 3) onOpen?.();
      else clearSelection();
    }
    backdrop = undefined;
  }}
  onpointermove={move}
  onlostpointercapture={() => (drag = null)}
  onpointercancel={clearSelection}
>
  {#each bands as band (band.kind + '-' + band.last)}
    <div
      class="absolute rounded-[3px] {band.kind}"
      style:left={band.x * 100 + '%'}
      style:top={band.y * 100 + '%'}
      style:width={(band.right - band.x) * 100 + '%'}
      style:height={(band.bottom - band.y) * 100 + '%'}
    ></div>
  {/each}
  {#each layout.segments as segment, index (segment)}
    <span
      role="presentation"
      class="absolute cursor-text"
      data-line={segment.row}
      style:left={segment.x * 100 + '%'}
      style:top={segment.y * 100 + '%'}
      style:width={segment.width * 100 + '%'}
      style:height={segment.height * 100 + '%'}
      onpointerdown={(event) => start(event, index)}
      ondblclick={() => {
        if (clipboardStore.interactionPending) return;
        onSelect(null);
        selection = imageWord(layout, index);
      }}
    ></span>
  {/each}
</div>

<style>
  .overlay {
    pointer-events: none;
  }
  .overlay [data-line] {
    pointer-events: auto;
  }
  [data-line]:hover {
    background: rgb(242 150 50 / 22%);
  }
  .matched {
    background: color-mix(in srgb, var(--pin-accent) 35%, transparent);
    box-shadow: inset 0 -1.5px var(--pin-accent);
  }

  .selected {
    background: rgb(242 140 30 / 42%);
    box-shadow: 0 0 0 1.5px var(--pin-accent);
  }
</style>
