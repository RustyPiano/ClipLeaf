<script module lang="ts">
  const displayed = new WeakSet<ClipItem>();
</script>

<script lang="ts">
  import ImageTextLayer from './ImageTextLayer.svelte';
  import { imageTextBody } from '$lib/utils/image-text';
  import { clipImageUrl } from '$lib/utils/clip-image';
  import { onMount } from 'svelte';
  import type { ClipItem, ClipDetail, ImageTextLine } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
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
  let layer = $state<ImageTextLayer>();
  export function selectedText() {
    return layer?.selectedText();
  }
  export function clearSelection() {
    return layer?.clearSelection();
  }
  export function actionDetail() {
    if (!full && (!loadTextOnly || !recognized)) return null;
    return { id: item.id, contentType: 'image' as const, imageText: lines };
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
</script>

<div
  class:invisible={!loaded}
  class="flex min-h-24 items-center justify-center [container-type:size]"
  style:height={imageQrText || (item.hasQr && !full) || (!loading && !full) || full?.truncated
    ? 'calc(100% - 4.5rem)'
    : '100%'}
>
  <div
    data-preview-image={item.id}
    class="img-checkerboard relative min-w-0 max-w-full overflow-hidden rounded-lg select-none"
    class:reveal={loaded?.reveal}
    style:width={imageDimensions
      ? `min(${imageDimensions.width}px, ${(100 * imageDimensions.width) / imageDimensions.height}cqh)`
      : undefined}
  >
    {#each sources as url (url)}
      <img
        src={url}
        alt={imageTextBody(lines) || item.label || t.image}
        draggable="false"
        class={loaded?.url === url ? 'block h-auto w-full' : 'hidden'}
        style:aspect-ratio={imageDimensions
          ? `${imageDimensions.width} / ${imageDimensions.height}`
          : undefined}
        onload={handleLoad}
      />
    {/each}
    {#if loaded && imageDimensions}
      <ImageTextLayer bind:this={layer} {lines} {imageRanges} {selected} {onSelect} {onOpen} />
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
  @media (prefers-reduced-motion: no-preference) {
    .reveal {
      animation: qb-fade-enter 100ms ease-out;
    }
  }
</style>
