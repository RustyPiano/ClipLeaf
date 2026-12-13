<script lang="ts">
  import type { ClipItem, ClipDetail } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { i18n } from '$lib/i18n';
  import { isSingleUrl } from '$lib/utils/clip-items';
  import { Check, Copy, ExternalLink, QrCode } from 'lucide-svelte';

  let {
    item,
    full,
    loading,
    multi,
    copied,
    imageQrText,
    imageDimensions = $bindable(),
    onCopy,
  }: {
    item: ClipItem;
    full: ClipDetail | null;
    loading: boolean;
    multi: boolean;
    copied: boolean;
    imageQrText: string | null;
    imageDimensions: { width: number; height: number } | null;
    onCopy: (text: string) => void;
  } = $props();

  const t = $derived(i18n.t);
  const imageUrl = $derived(full?.imageUrl || item.content);
  const imageQrIsUrl = $derived(imageQrText !== null && isSingleUrl(imageQrText));
</script>

<div
  class="img-checkerboard flex min-h-24 items-center justify-center overflow-hidden rounded-lg border border-border p-2"
  style:height={imageQrText || (!loading && !full) || full?.truncated
    ? 'calc(100% - 4.5rem)'
    : '100%'}
>
  <img
    src={imageUrl}
    alt={item.label || t.image}
    class="max-h-full max-w-full rounded object-contain"
    onload={(event) => {
      const img = event.currentTarget as HTMLImageElement;
      if (img.naturalWidth && img.naturalHeight) {
        imageDimensions = { width: img.naturalWidth, height: img.naturalHeight };
      }
    }}
  />
</div>
{#if imageQrText}
  <div
    role="group"
    aria-label={t.qrCodeContent}
    class="mt-2 flex items-center gap-2 rounded-lg border border-border py-1 pr-1 pl-2.5"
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
          <Check class="qb-success-text h-3.5 w-3.5" />
        {:else}
          <Copy class="h-3.5 w-3.5" />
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
          <ExternalLink class="h-3.5 w-3.5" />
        </button>
      {/if}
    {/if}
  </div>
{/if}
