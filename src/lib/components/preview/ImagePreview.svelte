<script module lang="ts">
  const displayed = new WeakSet<ClipItem>();
</script>

<script lang="ts">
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
    multi,
    copied,
    loadTextOnly,
    onCopy,
  }: {
    item: ClipItem;
    full: ClipDetail | null;
    loading: boolean;
    multi: boolean;
    copied: boolean;
    loadTextOnly: boolean;
    onCopy: (text: string) => void;
  } = $props();

  const t = $derived(i18n.t);
  function backendSize(value: ClipItem | ClipDetail | null | undefined) {
    return value?.imageWidth && value?.imageHeight
      ? { width: value.imageWidth, height: value.imageHeight }
      : null;
  }
  const knownSize = $derived(backendSize(full) ?? backendSize(item));
  const thumbnailUrl = $derived(item.content || null);
  const fullUrl = $derived(full?.imageUrl ?? null);
  let decoded = $state.raw<{ id: string; url: string }>();
  const imageUrl = $derived.by(() => {
    if (fullUrl && decoded?.id === item.id && decoded.url === fullUrl) return fullUrl;
    return thumbnailUrl;
  });
  let loaded = $state.raw<{ url: string; width: number; height: number; reveal: boolean }>();
  const imageDimensions = $derived.by(() => {
    if (!imageUrl) return null;
    if (knownSize) return knownSize;
    if (loaded?.url === imageUrl) return { width: loaded.width, height: loaded.height };
    return null;
  });
  $effect(() => {
    const url = full?.imageUrl;
    const id = item.id;
    if (!url || url === item.content) return;
    let cancelled = false;
    const image = new Image();
    image.src = url;
    void image
      .decode()
      .then(() => {
        if (!cancelled) decoded = { id, url };
      })
      .catch((error) => {
        if (!cancelled) toastStore.add(userError(error), 'error');
      });
    return () => {
      cancelled = true;
    };
  });

  export function size() {
    return knownSize ?? (imageUrl === fullUrl ? imageDimensions : null);
  }

  const imageQrText = $derived(full?.qrText ?? null);
  const imageQrIsUrl = $derived(imageQrText !== null && isSingleUrl(imageQrText));
  let recognized = $state.raw<ImageTextLine[]>();
  onMount(() => clipDetails.watchImageText(item.id, loadTextOnly, (lines) => (recognized = lines)));
  const lines = $derived(full?.imageText.length ? full.imageText : (recognized ?? []));
  const layout = $derived(
    imageTextLayout(lines, clipboardStore.displayQuery ? item.highlights?.imageRanges : undefined)
  );
  let frame: HTMLDivElement;
  let selection = $state.raw<ReturnType<typeof imageSelection> | null>(null);
  let drag: { pointer: number; anchor: number; focus?: number; x: number; y: number } | null = null;

  const bands = $derived([
    ...imageTextBands(layout.segments, (segment) => segment.matched).map((band) => ({
      ...band,
      kind: 'matched',
    })),
    ...(selection
      ? imageTextBands(
          layout.segments,
          (_, index) => index >= selection!.first && index <= selection!.last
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

  function handleLoad(event: Event) {
    const img = event.currentTarget as HTMLImageElement;
    if (!imageUrl || !img.naturalWidth || !img.naturalHeight) return;
    const first = !displayed.has(item);
    if (first) displayed.add(item);
    loaded = { url: imageUrl, width: img.naturalWidth, height: img.naturalHeight, reveal: first };
  }

  function start(event: PointerEvent, anchor: number) {
    if (event.button !== 0 || !event.isPrimary || clipboardStore.interactionPending) return;
    event.preventDefault();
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
    selection = imageSelection(layout, drag.anchor, index);
  }
</script>

<svelte:window onpointerdowncapture={clearSelection} />

<div
  class:invisible={!imageUrl || !imageDimensions}
  class="bg-muted flex min-h-24 items-center justify-center overflow-hidden rounded-lg border border-border p-2 [container-type:size]"
  style:height={imageQrText || (item.hasQr && !full) || (!loading && !full) || full?.truncated
    ? 'calc(100% - 4.5rem)'
    : '100%'}
>
  <div
    bind:this={frame}
    class="img-checkerboard relative min-w-0 max-w-full overflow-hidden rounded select-none"
    class:reveal={loaded?.reveal && loaded.url === imageUrl}
    style:width={imageDimensions
      ? `min(${imageDimensions.width}px, ${(100 * imageDimensions.width) / imageDimensions.height}cqh)`
      : undefined}
  >
    <img
      src={imageUrl}
      alt={layout.text || item.label || t.image}
      draggable="false"
      class="block h-auto w-full"
      style:aspect-ratio={imageDimensions
        ? `${imageDimensions.width} / ${imageDimensions.height}`
        : undefined}
      onload={handleLoad}
    />
    {#if imageDimensions}
      <div
        aria-hidden="true"
        class="absolute inset-0"
        onpointermove={move}
        onlostpointercapture={() => (drag = null)}
        onpointercancel={clearSelection}
      >
        {#each bands as band}
          <div
            class="absolute rounded-[3px] {band.kind}"
            style:left={band.x * 100 + '%'}
            style:top={band.y * 100 + '%'}
            style:width={(band.right - band.x) * 100 + '%'}
            style:height={(band.bottom - band.y) * 100 + '%'}
          ></div>
        {/each}
        {#each layout.segments as segment, index}
          <span
            role="presentation"
            class="absolute cursor-text"
            style:left={segment.x * 100 + '%'}
            style:top={segment.y * 100 + '%'}
            style:width={segment.width * 100 + '%'}
            style:height={segment.height * 100 + '%'}
            onpointerdown={(event) => start(event, index)}
            ondblclick={() => {
              if (!clipboardStore.interactionPending) selection = imageWord(layout, index);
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
    {#if !multi}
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
    {/if}
  </div>
{/if}

<style>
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
    background: color-mix(in srgb, var(--link-accent) 38%, transparent);
  }
</style>
