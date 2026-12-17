<script lang="ts">
  import type { ClipItem, ClipDetail } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { i18n } from '$lib/i18n';
  import { getNow } from '$lib/utils/now.svelte';
  import { formatBytes, formatClipTime } from '$lib/utils/clip-items';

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
  const appIcon = $derived(item.sourceApp ? appIconStore.get(item.sourceApp) : null);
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
</script>

<dl class="space-y-1 text-muted-foreground">
  <div class="flex min-w-0 items-center justify-between gap-2">
    {#if item.sourceApp}
      <dt class="sr-only">{t.infoSource}</dt>
      <dd class="min-w-0">
        <button
          type="button"
          class="flex max-w-full items-center gap-1.5 text-foreground/90 enabled:hover:underline"
          disabled={multi}
          title={multi ? item.sourceApp : i18n.format(t.filterSource, { app: item.sourceApp })}
          aria-label={multi ? item.sourceApp : i18n.format(t.filterSource, { app: item.sourceApp })}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => {
            if (item.sourceApp) onFilterSource(item.sourceApp);
          }}
        >
          {#if appIcon}<img src={appIcon} alt="" class="h-3.5 w-3.5 flex-none rounded-[3px]" />{/if}
          <span class="truncate">{item.sourceApp}</span>
        </button>
      </dd>
    {/if}
    <dt class={['flex-none', { 'ml-auto': item.sourceApp }]}>
      {item.copiedAt === null ? t.infoLastUsed : t.infoTime}
    </dt>
    <dd class="flex-none tabular-nums" title={formattedDate}>{shortDate}</dd>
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
    <div>
      <dt class="sr-only">{t.files}</dt>
      <dd class="tabular-nums">
        {i18n.format(t.fileCount, { n: item.fileCount })}
      </dd>
    </div>
  {/if}
</dl>
