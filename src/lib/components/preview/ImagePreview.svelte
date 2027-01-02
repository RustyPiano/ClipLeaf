<script lang="ts">
  import SwapLabel from '$lib/components/ui/SwapLabel.svelte';
  import ImageTextLayer from './ImageTextLayer.svelte';
  import { imageTextBody } from '$lib/utils/image-text';
  import ClipImage from './ClipImage.svelte';
  import ZoomControls from './ZoomControls.svelte';
  import { Viewport } from './viewport.svelte';
  import type { View } from '$lib/annotation/model';
  import { onDestroy, untrack } from 'svelte';
  import type { ClipItem, ClipDetail, ImageTextLine } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import { i18n } from '$lib/i18n';
  import { isSingleUrl } from '$lib/utils/clip-items';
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
    onReady,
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
    onReady: () => void;
  } = $props();

  const t = $derived(i18n.t);
  function backendSize(value: ClipItem | ClipDetail | null | undefined) {
    return value?.imageWidth && value?.imageHeight
      ? { width: value.imageWidth, height: value.imageHeight }
      : null;
  }
  const knownSize = $derived(backendSize(full) ?? backendSize(item));
  let shown = $state.raw<{ version: string; original: boolean; width: number; height: number }>();
  const imageDimensions = $derived(
    shown && shown.version !== item.imageVersion ? shown : (knownSize ?? shown)
  );

  export function size() {
    return knownSize ?? (shown?.original ? imageDimensions : null);
  }

  function show(image: NonNullable<typeof shown>) {
    if (!knownSize && shown?.version === image.version) viewport.rescale(shown.width / image.width);
    shown = { ...image, ...knownSize };
    onReady();
  }

  const imageQrText = $derived(full?.qrText ?? null);
  const version = $derived(item.imageVersion);
  const reserveQr = $derived.by(() => {
    void version;
    return untrack(() => (full ? full.qrPending || !!full.qrText : item.hasQr !== false));
  });
  const imageQrIsUrl = $derived(imageQrText !== null && isSingleUrl(imageQrText));
  let recognized = $state.raw<ImageTextLine[]>();
  $effect.pre(() => {
    void version;
    recognized = undefined;
    return clipDetails.watchImageText(item.id, loadTextOnly, (lines) => (recognized = lines));
  });
  const lines = $derived(full?.imageText.length ? full.imageText : (recognized ?? []));
  let layer = $state<ImageTextLayer>();
  export function range() {
    return layer?.range();
  }
  export function clearSelection() {
    return layer?.clearSelection();
  }
  export function actionDetail() {
    if (!full && (!loadTextOnly || !recognized)) return null;
    return { id: item.id, contentType: 'image' as const, imageText: lines };
  }

  const limited = $derived((!loading && !full) || !!full?.truncated);
  const showQr = $derived(!!imageQrText && !!imageDimensions);
  const below = $derived(limited ? 12 : showQr ? 8 : reserveQr ? 68 : 20);
  const viewport: Viewport = new Viewport(() => ({
    area: { x: 0, y: 0, ...(imageDimensions ?? { width: 1, height: 1 }) },
    insets: { left: 22, right: 22, top: 4, bottom: 0 },
    limit: 1,
  }));
  let press: { x: number; y: number; view: View; onImage: boolean; moved: boolean } | undefined;
  let panning = $state(false);
  let openTimer: ReturnType<typeof setTimeout>;
  onDestroy(() => clearTimeout(openTimer));

  export function zoomKey(event: KeyboardEvent) {
    return viewport.key(event);
  }

  export function revealLine(row: number) {
    const segments = lines[row]?.segments;
    if (!segments?.length || !imageDimensions) return;
    const { width, height } = imageDimensions;
    const x = Math.min(...segments.map((segment) => segment.x)) * width;
    const y = Math.min(...segments.map((segment) => segment.y)) * height;
    const right = Math.max(...segments.map((segment) => segment.x + segment.width)) * width;
    const bottom = Math.max(...segments.map((segment) => segment.y + segment.height)) * height;
    viewport.reveal({ x, y, width: right - x, height: bottom - y });
  }

  function onText(event: Event) {
    return !!(event.target as Element).closest('[data-line]');
  }

  function down(event: PointerEvent) {
    clearTimeout(openTimer);
    press = undefined;
    if (event.button !== 0 || !event.isPrimary || onText(event)) return;
    const onImage = !!(event.target as Element).closest('[data-preview-image]');
    press = { x: event.clientX, y: event.clientY, view: viewport.view, onImage, moved: false };
    if (viewport.pannable) (event.currentTarget as Element).setPointerCapture(event.pointerId);
  }

  function move(event: PointerEvent) {
    if (!press || !event.isPrimary) return;
    const x = event.clientX - press.x;
    const y = event.clientY - press.y;
    if (!press.moved && Math.hypot(x, y) < 3) return;
    press.moved = true;
    if (!viewport.pannable) return;
    panning = true;
    viewport.pan(press.view, x, y);
  }

  function up() {
    const released = press;
    press = undefined;
    panning = false;
    if (!released) return;
    if (released.moved) {
      if (!viewport.pannable) clearSelection();
    } else if (viewport.zoomed) {
      clearSelection();
      onSelect(null);
    } else if (released.onImage) openTimer = setTimeout(onOpen, 250);
  }

  function toggleZoom(event: MouseEvent) {
    clearTimeout(openTimer);
    if (!onText(event)) viewport.toggle(viewport.point(event));
  }
</script>

<div
  class="relative min-h-24"
  style:height={limited ? 'calc(100% - 4.5rem)' : reserveQr ? 'calc(100% - 48px)' : '100%'}
>
  <div
    data-zoom-area
    class="absolute -inset-x-[22px] -top-1 bottom-0"
    bind:clientWidth={viewport.width}
    bind:clientHeight={viewport.height}
    {@attach viewport.attach}
  >
    <div
      role="presentation"
      data-image-stage
      class="absolute inset-x-0 top-0 overflow-clip select-none"
      style:bottom={-below + 'px'}
      style:cursor={panning ? 'grabbing' : viewport.pannable ? 'grab' : undefined}
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={() => {
        press = undefined;
        panning = false;
      }}
      ondblclick={toggleZoom}
    >
      <div
        data-preview-image={item.id}
        class="img-checkerboard absolute overflow-hidden rounded-lg"
        class:invisible={!shown}
        style:cursor={viewport.zoomed || panning ? 'inherit' : 'zoom-in'}
        style:left={viewport.view.x + 'px'}
        style:top={viewport.view.y + 'px'}
        style:width={(imageDimensions?.width ?? 0) * viewport.view.scale + 'px'}
        style:height={(imageDimensions?.height ?? 0) * viewport.view.scale + 'px'}
      >
        {#if item.imageVersion}
          <ClipImage
            id={item.id}
            version={item.imageVersion}
            original={full?.imageVersion === item.imageVersion}
            {loading}
            alt={imageTextBody(lines) || item.label || t.image}
            onShow={show}
            onFail={onReady}
          />
        {/if}
        {#if shown}
          <ImageTextLayer bind:this={layer} {lines} {imageRanges} {selected} {onSelect} />
        {/if}
      </div>
    </div>
    {#if shown}
      <div class="absolute right-0 {limited || reserveQr ? 'bottom-0' : '-bottom-5'}">
        <ZoomControls {viewport} quiet />
      </div>
    {/if}
  </div>
</div>
{#if showQr}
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
      data-tip={imageQrText}
      data-tip-clipped
    >
      {imageQrText}
    </span>

    <button
      type="button"
      class="preview-icon-btn flex-none"
      data-tip={t.copyQrContent}
      aria-label={t.copyQrContent}
      onmousedown={(event) => event.preventDefault()}
      onclick={() => imageQrText && onCopy(imageQrText)}
    >
      <SwapLabel value={!!copied} instant={!!copied}>
        {#if copied}
          <Check class="qb-success-text h-4 w-4" />
        {:else}
          <Copy class="h-4 w-4" />
        {/if}
      </SwapLabel>
    </button>
    {#if imageQrIsUrl}
      <button
        type="button"
        class="preview-icon-btn flex-none"
        data-tip={t.openLink}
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
    box-shadow:
      0 0 0 1px var(--qb-divider),
      0 6px 20px rgb(0 0 0 / 10%);
  }
</style>
