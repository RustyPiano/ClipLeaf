<script lang="ts">
  import type { ClipItem, ClipDetail } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails, isRemoteFileClip } from '$lib/stores/clip-details.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { i18n } from '$lib/i18n';
  import { getNow } from '$lib/utils/now.svelte';
  import { formatBytes, formatClipTime } from '$lib/utils/clip-items';
  import { formatBytes as formatFileSize } from '$lib/utils/format-bytes';

  let {
    item,
    full,
    text,
    textIsPartial,
    imageDimensions,
    multi,
    onFilterSource,
  }: {
    item: ClipItem;
    full: ClipDetail | null;
    text: string;
    textIsPartial: boolean;
    imageDimensions: { width: number; height: number } | null;
    multi: boolean;
    onFilterSource: (app: string) => void;
  } = $props();

  const t = $derived(i18n.t);
  const device = $derived(item.sourceDevice);
  const appIcon = $derived(!device && item.sourceApp ? appIconStore.get(item.sourceApp) : null);
  const timeMs = $derived((item.copiedAt ?? item.timestamp) * 1000);
  const formattedDate = $derived(
    new Date(timeMs).toLocaleString(i18n.locale, {
      dateStyle: 'medium',
      timeStyle: 'medium',
    })
  );
  const shortDate = $derived(
    formatClipTime(timeMs, getNow(), i18n.locale, {
      justNow: t.justNow,
      minutesAgo: (n) => i18n.format(t.minutesAgo, { n }),
      yesterday: t.yesterday,
    })
  );
  const lineCount = $derived(text ? text.split(/\r\n|[\r\n\u2028\u2029]/).length : 0);
  const charCount = $derived([...text].length);
  const remoteStatus = $derived(
    isRemoteFileClip(item) ? clipDetails.remote.get(item.id) : undefined
  );
  const hasUnknownFolder = $derived(
    full?.remoteFiles?.some((file) => file.directory && file.bytes === 0) ?? false
  );
  const remoteTotalBytes = $derived.by(() => {
    if (!isRemoteFileClip(item)) return null;
    if (remoteStatus?.total) return remoteStatus.total;
    const files = full?.remoteFiles;
    if (!files?.length) return null;
    const sum = files.reduce((total, file) => total + file.bytes, 0);
    return sum > 0 || !hasUnknownFolder ? sum : null;
  });
</script>

<dl class="space-y-1 text-muted-foreground">
  <div
    class={[
      'min-w-0 items-center gap-x-2 gap-y-1',
      device ? 'grid grid-cols-[auto_minmax(0,1fr)]' : 'flex justify-between',
    ]}
  >
    {#if device}
      <dt>{t.infoSource}</dt>
    {/if}
    {#if item.sourceApp || device}
      {#if !device}<dt class="sr-only">{t.infoSource}</dt>{/if}
      <dd class="flex min-w-0 items-center gap-1.5" class:justify-end={!!device}>
        {#if item.sourceApp}
          <button
            type="button"
            class="flex min-w-0 max-w-full items-center gap-1.5 text-foreground/90 enabled:hover:underline"
            disabled={multi}
            title={multi ? item.sourceApp : i18n.format(t.filterSource, { app: item.sourceApp })}
            aria-label={multi
              ? item.sourceApp
              : i18n.format(t.filterSource, { app: item.sourceApp })}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => {
              if (item.sourceApp) onFilterSource(item.sourceApp);
            }}
          >
            {#if appIcon}
              <img src={appIcon} alt="" class="h-3.5 w-3.5 flex-none rounded-[3px]" />
            {/if}
            <span class="truncate">{item.sourceApp}</span>
          </button>
        {/if}
        {#if device}
          {#if item.sourceApp}<span class="flex-none">·</span>{/if}
          <span
            class="truncate text-foreground/90 {item.sourceApp
              ? 'max-w-[45%] flex-none'
              : 'min-w-0'}"
            title={device}
          >
            {device}
          </span>
        {/if}
      </dd>
    {/if}
    <dt class={['flex-none', { 'ml-auto': item.sourceApp && !device }]}>
      {item.copiedAt === null ? t.infoLastUsed : t.infoTime}
    </dt>
    <dd class="flex-none text-right tabular-nums" title={formattedDate}>{shortDate}</dd>
  </div>
  {#if item.sourceUrl}
    <div class="flex items-center justify-between gap-2">
      <dt class="flex-none">{t.infoWebpage}</dt>
      <dd class="min-w-0">
        <button
          type="button"
          class="block max-w-full truncate text-foreground/90 hover:underline"
          title={item.sourceUrl}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => item.sourceUrl && void clipActions.openUrl(item.sourceUrl)}
        >
          {item.sourceUrl}
        </button>
      </dd>
    </div>
  {/if}
  {#if item.contentType === 'text'}
    <div class="flex flex-wrap items-center justify-between gap-x-2 tabular-nums">
      {#if !textIsPartial}
        <dt class="sr-only">{t.infoChars}</dt>
        <dd>
          {i18n.format(t.characterCount, { n: charCount.toLocaleString(i18n.locale) })} · {i18n.format(
            t.infoLines,
            { n: lineCount.toLocaleString(i18n.locale) }
          )}
        </dd>
      {/if}
      <dt class="sr-only">{t.infoFormat}</dt>
      <dd>
        {item.hasHtml ? t.richTextFormat : t.plainTextFormat}
      </dd>
    </div>
    {#if full?.originalText}
      <div class="flex items-center justify-between gap-2">
        <dt class="flex-none">{t.infoTracking}</dt>
        <dd
          class="min-w-0 truncate text-right text-foreground/90"
          title={full.removedTracking.join(', ')}
        >
          {full.removedTracking.length ? full.removedTracking.join(', ') : t.trackingParams}
        </dd>
      </div>
    {/if}
  {:else if item.contentType === 'image'}
    <div>
      <dt class="sr-only">{t.infoSize}</dt>
      <dd class="tabular-nums">
        {#if full?.imageUrl && imageDimensions}
          {imageDimensions.width} × {imageDimensions.height} ·
        {/if}
        {formatBytes(item.contentBytes)}
      </dd>
    </div>
  {:else}
    <div class="flex items-center justify-between gap-2 tabular-nums">
      <dt class="sr-only">{t.files}</dt>
      <dd>
        {i18n.format(t.fileCount, { n: item.fileCount })}
      </dd>
      {#if remoteTotalBytes !== null}
        <dt class="sr-only">{t.infoSize}</dt>
        <dd class="text-right">{formatFileSize(remoteTotalBytes)}</dd>
      {/if}
    </div>
  {/if}
</dl>
