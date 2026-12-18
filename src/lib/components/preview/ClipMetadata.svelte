<script lang="ts">
  import { runQuickAction, trackingActions, type ActionHost, type Action } from '$lib/actions';
  import { getAbortSignal } from 'svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { MAX_TEXT_DETAIL_BYTES } from '$lib/utils/template';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { userError } from '$lib/utils/user-error';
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
    singleFolder,
    imageDimensions,
    multi,
    host,
    suggestClean,
  }: {
    item: ClipItem;
    full: ClipDetail | null;
    text: string;
    textIsPartial: boolean;
    singleFolder: boolean;
    imageDimensions: { width: number; height: number } | null;
    multi: boolean;
    host: ActionHost;
    suggestClean: boolean;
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

  const tracking = $derived(
    full && !multi ? { actions: trackingActions(full), signal: getAbortSignal() } : null
  );

  async function runTracking(action: Action) {
    if (!full || !tracking) return;
    if (action.id !== 'original') return runQuickAction(action, host, full.text);
    const revision = selectionStore.beginUse();
    const { signal } = tracking;
    try {
      const complete =
        full.originalText && full.originalText.length >= MAX_TEXT_DETAIL_BYTES
          ? await clipDetails.forActions(full.id, signal)
          : full;
      if (signal.aborted || !selectionStore.isCurrentUse(revision)) return;
      if (!complete?.originalText) throw new Error(t.loadContentFailed);
      await action.run('default', complete.originalText);
    } catch (error) {
      if (!signal.aborted) toastStore.add(userError(error, 'loadContentFailed'), 'error');
    }
  }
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
              if (item.sourceApp) host.filter(item.sourceApp);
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
    {#if full?.originalText || full?.cleanedText}
      <div class="flex items-center gap-2">
        <dt class="min-w-0 truncate" title={t.trackingParams}>{t.trackingParams}</dt>
        {#if full.originalText}
          <dd class="min-w-0 flex-1 truncate text-right" title={full.removedTracking.join(', ')}>
            {full.removedTracking.join(', ')}
          </dd>
        {/if}
        {#if tracking}
          <dd class="ml-auto flex shrink-0 items-center gap-2">
            {#each tracking.actions as action (action.id)}
              <button
                type="button"
                class="qb-link-text shrink-0 hover:underline"
                class:underline={suggestClean && action.id === 'cleanLinks'}
                disabled={clipActions.isUsing}
                onmousedown={(event) => event.preventDefault()}
                onclick={() => runTracking(action)}
              >
                {action.id === 'original'
                  ? t.useOriginal
                  : action.id === 'report'
                    ? t.report
                    : t.cleanUp}
              </button>
            {/each}
          </dd>
        {/if}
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
        {i18n.fileCount(item.fileCount, singleFolder)}
      </dd>
      {#if remoteTotalBytes !== null}
        <dt class="sr-only">{t.infoSize}</dt>
        <dd class="text-right">{formatFileSize(remoteTotalBytes)}</dd>
      {/if}
    </div>
  {/if}
</dl>
