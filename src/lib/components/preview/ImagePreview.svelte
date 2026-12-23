<script module lang="ts">
  const displayed = new WeakSet<ClipItem>();
</script>

<script lang="ts">
  import { clipImageUrl } from '$lib/utils/clip-image';
  import { onMount } from 'svelte';
  import type { ClipItem, ClipDetail, ImageTextLine } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import {
    imageSelection,
    imageTextBands,
    imageTextLayout,
    imageWord,
    nearestSegment,
  } from '$lib/utils/image-text';
  import { i18n } from '$lib/i18n';
  import { isSingleUrl } from '$lib/utils/clip-items';
  import { userError } from '$lib/utils/user-error';
  import { Check, Copy, ExternalLink, QrCode } from 'lucide-svelte';

  let {
    item,
    full,
    loading,
    copied,
    loadTextOnly,
    imageRanges,
    onCopy,
    selected,
    onSelect,
    onOpen,
  }: {
    item: ClipItem;
    full: ClipDetail | null;
    loading: boolean;
    copied: boolean;
    loadTextOnly: boolean;
    imageRanges?: [number, number][];
    onCopy: (text: string) => void;
    selected: ReadonlySet<number>;
    onSelect: (row: number | null) => void;
    onOpen: () => void;
  } = $props();

  const t = $derived(i18n.t);
  function backendSize(value: ClipItem | ClipDetail | null | undefined) {
    return value?.imageWidth && value?.imageHeight
      ? { width: value.imageWidth, height: value.imageHeight }
      : null;
  }
  const knownSize = $derived(backendSize(full) ?? backendSize(item));
  const thumbnailUrl = $derived(
    item.imageVersion && clipImageUrl('thumb', item.id, item.imageVersion)
  );
  let loaded = $state.raw<{ url: string; width: number; height: number; reveal: boolean }>();
  const showingFull = $derived(loaded && loaded.url !== thumbnailUrl);
  const imageDimensions = $derived(knownSize ?? loaded);
  const sources = $derived.by(() => {
    if (loaded && showingFull) return [loaded.url];
    const urls = thumbnailUrl ? [thumbnailUrl] : [];
    if (full?.imageVersion && full.imageVersion === item.imageVersion) {
      urls.push(clipImageUrl('image', item.id, full.imageVersion));
    }
    return urls;
  });

  export function size() {
    return knownSize ?? (showingFull ? imageDimensions : null);
  }

  const imageQrText = $derived(full?.qrText ?? null);
  const imageQrIsUrl = $derived(imageQrText !== null && isSingleUrl(imageQrText));
  let recognized = $state.raw<ImageTextLine[]>();
  onMount(() => clipDetails.watchImageText(item.id, loadTextOnly, (lines) => (recognized = lines)));
  const lines = $derived(full?.imageText.length ? full.imageText : (recognized ?? []));
  const layout = $derived(imageTextLayout(lines, imageRanges));
  let frame: HTMLDivElement;
  let selection = $state.raw<ReturnType<typeof imageSelection> | null>(null);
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

  export function actionDetail() {
    if (!full && (!loadTextOnly || !recognized)) return null;
    return { id: item.id, contentType: 'image' as const, imageText: lines };
  }

  export function selectedText() {
    return selection?.text;
  }

  export function clearSelection() {
    const active = !!selection || !!drag;
    selection = null;
    drag = null;
    return active;
  }

  async function handleLoad(event: Event) {
    const img = event.currentTarget as HTMLImageElement;
    try {
      await img.decode();
    } catch (error) {
      if (img.isConnected) toastStore.add(userError(error), 'error');
      return;
    }
    if (!img.isConnected || !img.naturalWidth || !img.naturalHeight) return;
    if (showingFull) return;
    const first = !displayed.has(item);
    displayed.add(item);
    loaded = { url: img.src, width: img.naturalWidth, height: img.naturalHeight, reveal: first };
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
  class:invisible={!loaded}
  class="flex min-h-24 items-center justify-center [container-type:size]"
  style:height={imageQrText || (item.hasQr && !full) || (!loading && !full) || full?.truncated
    ? 'calc(100% - 4.5rem)'
    : '100%'}
>
  <div
    bind:this={frame}
    class="img-checkerboard relative min-w-0 max-w-full overflow-hidden rounded-lg select-none"
    class:reveal={loaded?.reveal}
    style:width={imageDimensions
      ? `min(${imageDimensions.width}px, ${(100 * imageDimensions.width) / imageDimensions.height}cqh)`
      : undefined}
  >
    {#each sources as url (url)}
      <img
        src={url}
        alt={layout.text || item.label || t.image}
        draggable="false"
        class={loaded?.url === url ? 'block h-auto w-full' : 'hidden'}
        style:aspect-ratio={imageDimensions
          ? `${imageDimensions.width} / ${imageDimensions.height}`
          : undefined}
        onload={handleLoad}
      />
    {/each}
    {#if loaded && imageDimensions}
      <div
        aria-hidden="true"
        class="absolute inset-0"
        onpointerdown={(event) => {
          backdrop = undefined;
          if (event.target !== event.currentTarget || event.button !== 0) return;
          clearSelection();
          onSelect(null);
          backdrop = { x: event.clientX, y: event.clientY };
        }}
        onpointerup={(event) => {
          finish(event);
          if (backdrop && Math.hypot(event.clientX - backdrop.x, event.clientY - backdrop.y) < 3)
            onOpen();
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
    {/if}
  </div>
</div>
{#if imageQrText && imageDimensions}
  <div
    role="group"
    aria-label={t.qrCodeContent}
    class="qb-fade-enter mt-2 flex items-center gap-2 rounded-lg border border-border py-1 pr-1 pl-2.5"
  >
    <QrCode class="h-3.5 w-3.5 flex-none text-muted-foreground" aria-hidden="true" />
    <span
      class="min-w-0 flex-1 cursor-text truncate text-[12px] select-text {imageQrIsUrl
        ? 'qb-link-text'
        : 'text-foreground'}"
      title={imageQrText}
    >
      {imageQrText}
    </span>

    <button
      type="button"
      class="preview-icon-btn flex-none"
      title={t.copyQrContent}
      aria-label={t.copyQrContent}
      onmousedown={(event) => event.preventDefault()}
      onclick={() => imageQrText && onCopy(imageQrText)}
    >
      {#if copied}
        <Check class="qb-success-text h-4 w-4" />
      {:else}
        <Copy class="h-4 w-4" />
      {/if}
    </button>
    {#if imageQrIsUrl}
      <button
        type="button"
        class="preview-icon-btn flex-none"
        title={t.openLink}
        aria-label={t.openLink}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => imageQrText && void clipActions.openUrl(imageQrText)}
      >
        <ExternalLink class="h-4 w-4" />
      </button>
    {/if}
  </div>
{/if}

<style>
  .img-checkerboard {
    cursor: zoom-in;
    box-shadow:
      0 0 0 1px var(--qb-divider),
      0 6px 20px rgb(0 0 0 / 10%);
  }
  [data-line]:hover {
    background: rgb(242 150 50 / 22%);
  }
  @media (prefers-reduced-motion: no-preference) {
    .reveal {
      animation: qb-fade-enter 100ms ease-out;
    }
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
