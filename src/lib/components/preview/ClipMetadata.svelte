<script lang="ts">
  import type { ActionHost } from '$lib/actions';
  import type { ClipItem, ClipDetail } from '$lib/types';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails, isRemoteFileClip } from '$lib/stores/clip-details.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { i18n } from '$lib/i18n';
  import { getNow } from '$lib/utils/now.svelte';
  import { formatBytes, formatClipTime, isSingleUrl } from '$lib/utils/clip-items';
  import { formatBytes as formatFileSize } from '$lib/utils/format-bytes';
  import { Monitor } from 'lucide-svelte';

  const LONG_TEXT_CHARS = 100;

  let {
    item,
    full,
    text,
    textIsPartial,
    singleFolder,
    imageDimensions,
    multi,
    host,
  }: {
    item: ClipItem;
    full: ClipDetail | null;
    text: string;
    textIsPartial: boolean;
    singleFolder: boolean;
    imageDimensions: { width: number; height: number } | null;
    multi: boolean;
    host: ActionHost;
  } = $props();

  function siteName(url: string) {
    return new URL(url).hostname.replace(/^www\./, '');
  }

  function linkSite(link: string) {
    try {
      return siteName(link.trim());
    } catch {
      return null;
    }
  }

  const t = $derived(i18n.t);
  const device = $derived(item.sourceDevice);
  const appIcon = $derived(!device && item.sourceApp ? appIconStore.get(item.sourceApp) : null);
  const isLink = $derived(item.contentType === 'text' && (item.isLink || isSingleUrl(text)));
  const webpage = $derived.by(() => {
    const url = item.sourceUrl;
    if (!url) return null;
    const site = siteName(url);
    return isLink && linkSite(text) === site ? null : { url, site };
  });
  const timeLabel = $derived(item.copiedAt === null ? t.infoLastUsed : t.infoTime);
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

  const details = $derived.by(() => {
    const facts: { label: string; value: string }[] = [];
    if (item.contentType === 'image') {
      if (full?.imageUrl && imageDimensions)
        facts.push({
          label: t.infoDimensions,
          value: `${imageDimensions.width} × ${imageDimensions.height}`,
        });
      facts.push({ label: t.infoSize, value: formatBytes(item.contentBytes) });
    } else if (item.contentType === 'files') {
      facts.push({ label: t.files, value: i18n.fileCount(item.fileCount, singleFolder) });
      if (remoteTotalBytes !== null)
        facts.push({ label: t.infoSize, value: formatFileSize(remoteTotalBytes) });
    } else if (!isLink) {
      if (textIsPartial) {
        facts.push({ label: t.infoSize, value: formatBytes(item.contentBytes) });
      } else {
        const lines = text.split(/\r\n|[\r\n\u2028\u2029]/).length;
        const chars = [...text].length;
        if (lines > 1 || chars >= LONG_TEXT_CHARS)
          facts.push({
            label: t.infoChars,
            value: i18n.format(t.characterCount, { n: chars.toLocaleString(i18n.locale) }),
          });
        if (lines > 1)
          facts.push({
            label: t.infoLineCount,
            value: i18n.format(t.infoLines, { n: lines.toLocaleString(i18n.locale) }),
          });
      }
      if (item.hasHtml) facts.push({ label: t.infoFormat, value: t.richTextFormat });
    }
    return facts;
  });
</script>

<dl class="space-y-1 text-muted-foreground">
  <div class="flex min-w-0 items-center gap-1.5">
    {#if item.sourceApp || device}
      <dt class="sr-only">{t.infoSource}</dt>
      <dd class="flex min-w-0 items-center gap-1.5">
        {#if device}
          <Monitor class="h-3.5 w-3.5 flex-none" aria-hidden="true" />
          <span class="min-w-[3em] truncate text-foreground/90" title={device}>{device}</span>
          {#if item.sourceApp}<span class="flex-none" aria-hidden="true">·</span>{/if}
        {/if}
        {#if item.sourceApp}
          <button
            type="button"
            class="flex min-w-[3em] shrink-[100000] items-center gap-1.5 text-foreground/90 enabled:hover:underline"
            disabled={multi}
            title={multi ? item.sourceApp : i18n.format(t.filterSource, { app: item.sourceApp })}
            aria-label={multi
              ? item.sourceApp
              : i18n.format(t.filterSource, { app: item.sourceApp })}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => {
              if (item.sourceApp) host.filter(item.sourceApp);
            }}
          >
            {#if appIcon}
              <img src={appIcon} alt="" class="h-3.5 w-3.5 flex-none rounded-[3px]" />
            {/if}
            <span class="truncate">{item.sourceApp}</span>
          </button>
        {/if}
      </dd>
    {/if}
    {#if webpage}
      <dt class="sr-only">{t.infoWebpage}</dt>
      <dd class="flex min-w-[4.5em] shrink-[100000] items-center gap-1.5">
        {#if item.sourceApp || device}<span class="flex-none" aria-hidden="true">·</span>{/if}
        <button
          type="button"
          class="min-w-0 truncate hover:text-foreground hover:underline"
          title={webpage.url}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => void clipActions.openUrl(webpage.url)}
        >
          {webpage.site}
        </button>
      </dd>
    {/if}
    <dt class="sr-only">{timeLabel}</dt>
    <dd class="ml-auto flex-none pl-2 tabular-nums" title={timeLabel + ' ' + formattedDate}>
      {shortDate}
    </dd>
  </div>
  {#if details.length}
    <div class="flex min-w-0 items-center gap-1.5 tabular-nums">
      {#each details as detail, index (detail.label)}
        <dt class="sr-only">{detail.label}</dt>
        <dd class="flex min-w-0 items-center gap-1.5">
          {#if index}<span class="flex-none" aria-hidden="true">·</span>{/if}
          <span class="truncate">{detail.value}</span>
        </dd>
      {/each}
    </div>
  {/if}
</dl>
