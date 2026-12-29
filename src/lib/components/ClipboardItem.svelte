<script lang="ts">
  import { fade } from '$lib/motion';
  import SwapLabel from '$lib/components/ui/SwapLabel.svelte';
  import { phoneLink } from '$lib/stores/phone.svelte';
  import { phoneText } from '$lib/i18n/phone';
  import { clipImageUrl } from '$lib/utils/clip-image';
  import { onDestroy, untrack } from 'svelte';
  import type { Action } from '$lib/actions';
  import { actionIcons } from './quickbar/action-icons';
  import type { ClipItem } from '$lib/types';
  import { i18n } from '$lib/i18n';
  import {
    describeClip,
    fileBasename,
    fileDirname,
    formatClipTime,
    highlightSegments,
  } from '$lib/utils/clip-items';
  import { ROW_HEIGHT_REM, SEARCH_INPUT_ID } from '$lib/constants';
  import { quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { splitContent } from '$lib/split/model';
  import { getNow } from '$lib/utils/now.svelte';
  import {
    Copy,
    ClipboardPaste,
    Trash2,
    Star,
    Check,
    MoreHorizontal,
    X,
    MonitorOff,
    Pencil,
  } from 'lucide-svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { copyTime } from '$lib/stores/copy-history.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails, trackTransfer } from '$lib/stores/clip-details.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import Button from './ui/Button.svelte';
  import FileBadge from './FileBadge.svelte';
  import ClipGlyph from './ClipGlyph.svelte';
  import SourceDeviceIcon from './SourceDeviceIcon.svelte';
  import TransferProgress from './TransferProgress.svelte';

  const MATCH_LEADING_CHARS = 12;

  let {
    item,
    gallery,
    selected = false,
    transferInPreview = false,
    multiSelected = false,
    multiSelecting = false,
    selectionPosition,
    showPreview,
    featured,
    onAction,
    dragTop,
    shift,
    labeled,
    searchQuery = '',
    slotLabel = null,
    position,
    menuOpen,
    suggestMenu,
    onMenu,
    onSelect,
    onToggleSelect,
    onExtendSelect,
    onUse,
    onReorder,
  }: {
    item: ClipItem;
    gallery: boolean;
    selected?: boolean;
    transferInPreview?: boolean;
    multiSelected?: boolean;
    multiSelecting?: boolean;
    selectionPosition?: number;
    showPreview: boolean;
    featured: Action[];
    onAction: (action: Action) => void;
    dragTop?: number;
    shift: number;
    labeled: boolean;
    searchQuery?: string;
    slotLabel?: string | null;
    position: number;
    menuOpen: boolean;
    suggestMenu: boolean;
    onMenu: () => void;
    onSelect: () => void;
    onToggleSelect: () => void;
    onExtendSelect: () => void;
    onUse: () => void | Promise<void>;
    onReorder?: (press: PointerEvent, event: PointerEvent) => void;
  } = $props();

  const t = $derived(i18n.t);
  const clip = $derived(
    describeClip(
      item,
      t.emptyContent,
      item.contentType === 'files' && clipDetails.fileInfo(item.id)?.[0]?.directory
    )
  );
  const { paths, text } = $derived(clip);
  const visiblePaths = $derived(item.label ? paths.slice(0, 1) : paths.slice(0, 2));
  const history = $derived(clipboardStore.copyHistory);
  const timestamp = $derived((history ? copyTime(item) : item.timestamp) * 1000);
  const time = $derived(
    formatClipTime(timestamp, getNow(), i18n.locale, {
      justNow: t.justNow,
      minutesAgo: (n) => i18n.format(t.minutesAgo, { n }),
      yesterday: t.yesterday,
    })
  );

  const clock = $derived(
    history || clipboardStore.displayPanel === 'pinned' || getNow() - timestamp < 3600000
      ? time
      : new Date(timestamp).toTimeString().slice(0, 5)
  );
  const meta = $derived(
    [
      item.sourceDevice ?? item.sourceApp,
      time,
      item.contentType === 'files' ? i18n.fileCount(item.fileCount, clip.kind === 'folder') : null,
      item.hasHtml ? 'HTML' : null,
    ]
      .filter(Boolean)
      .join('\u00a0·\u00a0')
  );

  const appIcon = $derived(
    item.contentType === 'text' && !clip.color && !item.sourceDevice && item.sourceApp
      ? appIconStore.get(item.sourceApp)
      : null
  );
  const marks = $derived(searchQuery ? item.highlights : undefined);

  const link = $derived.by(() => {
    if (clip.kind !== 'link' || item.label || searchQuery || !URL.canParse(text)) return;
    const url = new URL(text);
    return {
      host: url.host.replace(/^www\./, ''),
      path: url.pathname.slice(1) || (i18n.locale === 'en' ? 'Home' : '首页'),
    };
  });
  const table = $derived.by(() => {
    if (item.label || searchQuery || !text.includes('\t')) return;
    if (new TextEncoder().encode(text).length < item.contentBytes) return;
    const { cells, columns, text: value } = splitContent(text);
    if (!columns) return;
    const rows = cells.length / columns;
    const separator = i18n.locale === 'en' ? ', ' : '、';
    return {
      title: cells
        .slice(0, columns)
        .map(({ start, end }) => value.slice(start, end))
        .join(separator),
      size: i18n.locale === 'en' ? `${rows} × ${columns}` : `${rows} 行 ${columns} 列`,
    };
  });
  const editing = $derived(clipboardStore.editingLabelId === item.id);
  const missing = $derived(clipDetails.fileMissing(item.id));
  const remoteStatus = $derived(item.sourceDevice ? clipDetails.remote.get(item.id) : undefined);
  const remoteOffline = $derived(!!remoteStatus && !remoteStatus.ready && !remoteStatus.online);
  const sending = $derived(phoneLink.progress.get(item.id));
  const transfer = $derived(!transferInPreview && clipDetails.progress.get(item.id));
  const saving = $derived(clipboardStore.savingLabelIds.has(item.id));
  const showActions = $derived(
    !showPreview &&
      selected &&
      !multiSelecting &&
      !transfer &&
      sending === undefined &&
      !clipboardStore.editingLabelId
  );
  let copied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout>;

  async function takeAlternate() {
    if (!clipboardStore.autoPaste) return clipActions.useClip(item, 'paste');
    if (await clipActions.copyToClipboard(item)) {
      copied = true;
      clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copied = false), 1500);
    }
  }

  const transferCompleted = trackTransfer(() => item.id);
  const busy = $derived(clipActions.isUsing || clipboardStore.interactionPending || saving);

  onDestroy(() => clearTimeout(copyTimer));

  function closeLabelEditor(id: string, restoreFocus = true) {
    delete clipboardStore.labelDrafts[id];
    if (clipboardStore.editingLabelId !== id) return;
    clipboardStore.editingLabelId = null;
    if (restoreFocus) {
      document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
    }
  }

  async function saveLabel(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    const form = event.currentTarget as HTMLFormElement;
    const id = item.id;
    const draft = clipboardStore.labelDrafts[id];
    try {
      await clipboardStore.setClipLabel(id, draft);
      if (clipboardStore.labelDrafts[id] !== draft) return;
      const active = document.activeElement;
      closeLabelEditor(id, form.isConnected && (active === document.body || form.contains(active)));
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  let press: PointerEvent | null = null;
  let dragged = false;

  function pointerDown(event: PointerEvent) {
    dragged = false;
    const target = event.target as Element;
    if (
      event.button !== 0 ||
      event.pointerType !== 'mouse' ||
      busy ||
      editing ||
      target.closest('button:not(.clip-hit), .row-actions, input')
    )
      return;
    event.preventDefault();
    const source = target.closest('.clip-hit:enabled') ?? (event.currentTarget as Element);
    source.setPointerCapture(event.pointerId);
    press = event;
  }

  function pointerMove(event: PointerEvent) {
    if (press?.pointerId !== event.pointerId) return;
    if (!(event.buttons & 1)) {
      press = null;
      return;
    }
    if (Math.hypot(event.clientX - press.clientX, event.clientY - press.clientY) <= 5) return;
    const start = press;
    press = null;
    dragged = true;
    if (onReorder) return onReorder(start, event);
    (event.target as Element).releasePointerCapture(event.pointerId);
    void clipActions.drag(item);
  }

  function use(event: MouseEvent) {
    if (dragged && event.detail) return;
    if (history && (event.shiftKey || event.metaKey || event.ctrlKey)) return;
    if (event.shiftKey) onExtendSelect();
    else if (event.metaKey || event.ctrlKey || multiSelecting) {
      onSelect();
      onToggleSelect();
    } else {
      void onUse();
    }
  }
</script>

{#snippet highlighted(value: string, ranges?: [number, number][])}
  {#each highlightSegments( value, ranges ?? [], { maxLeadingChars: MATCH_LEADING_CHARS } ) as seg, i (i)}
    {#if seg.match}<mark class="qb-mark">{seg.text}</mark>{:else}{seg.text}{/if}
  {/each}
{/snippet}

{#snippet thumbnail()}
  {#if item.imageVersion}
    {#key item.imageVersion}
      <img
        class="shot"
        src={clipImageUrl('thumb', item.id, item.imageVersion)}
        onerror={(event) => event.currentTarget.setAttribute('hidden', '')}
        draggable="false"
        alt={item.label || t.image}
        loading="lazy"
      />
    {/key}
  {:else}
    <ClipGlyph {clip} size={22} />
  {/if}
  {#if item.hasAnnotation}
    <span class="annotated" role="img" aria-label={t.annotated} data-tip={t.annotated}>
      <Pencil size={10} />
    </span>
  {/if}
{/snippet}

{#snippet deviceBadge()}
  {#if item.sourceDevice}
    <span
      class="badge device"
      class:overlay={item.contentType !== 'text' || !!clip.color}
      role="img"
      aria-label={item.sourceDevice}
      data-tip={item.sourceDevice}
    >
      {#if transferCompleted()}<Check size={14} class="qb-success-text qb-fade-enter" />
      {:else if remoteOffline}<MonitorOff size={14} />
      {:else}<SourceDeviceIcon {item} />{/if}
    </span>
  {/if}
{/snippet}

{#snippet tile()}
  <span class="tile">
    {#if item.contentType === 'image'}
      {@render thumbnail()}
    {:else if clip.color}
      <span class="swatch" style:background-color={clip.color.css}></span>
    {:else if item.contentType === 'files' && paths.length}
      <FileBadge
        path={paths[0]}
        directory={clipDetails.fileInfo(item.id)?.[0]?.directory}
        next={paths[1]}
      />
    {:else if !appIcon}
      <ClipGlyph {clip} size={22} />
    {/if}
    {@render deviceBadge()}
    {#if appIcon}
      <img class="app" src={appIcon} draggable="false" alt={item.sourceApp ?? ''} />
    {/if}
  </span>
{/snippet}

<div
  role="row"
  tabindex="-1"
  id={`clip-item-${item.id}`}
  aria-selected={multiSelecting ? multiSelected : selected}
  aria-rowindex={position + 1}
  data-active={selected}
  data-multi={multiSelected}
  data-pinned={item.isPinned}
  class:reordering={dragTop !== undefined}
  class:selecting={multiSelecting}
  class:unavailable={missing}
  class:photo={gallery}
  style:top={dragTop !== undefined ? dragTop + 'px' : undefined}
  style:translate={shift ? '0 ' + shift + 'px' : undefined}
  style:height={gallery ? '110px' : `${ROW_HEIGHT_REM}rem`}
  class="clip-row row-content"
  onpointerdown={pointerDown}
  onpointermove={pointerMove}
  onlostpointercapture={() => (press = null)}
>
  <div role="gridcell" class="glyph-cell">
    {#if history}
      <span class="clip-glyph">{@render tile()}</span>
    {:else}
      <button
        type="button"
        class="clip-glyph"
        data-tip={t.toggleSelection}
        aria-label={selectionPosition
          ? `${t.toggleSelection} · ${i18n.format(t.selectionPosition, { n: selectionPosition })}`
          : t.toggleSelection}
        aria-pressed={multiSelected}
        tabindex={selected ? 0 : -1}
        disabled={busy || editing}
        onmousedown={(event) => event.preventDefault()}
        onclick={(event) => {
          if (event.shiftKey) return onExtendSelect();
          onSelect();
          onToggleSelect();
        }}
      >
        {#if !gallery}{@render tile()}{/if}
        <span class="clip-check" class:numbered={!!selectionPosition} aria-hidden="true">
          {selectionPosition ?? ''}
        </span>
      </button>
    {/if}
  </div>

  {#if editing}
    <div in:fade role="gridcell" class="min-w-0 flex-1 self-stretch" class:photo-editor={gallery}>
      <form data-row-editor class="flex h-full items-center gap-1" onsubmit={saveLabel}>
        <input
          aria-label={t.editLabel}
          class="h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2.5 text-xs text-foreground"
          bind:value={clipboardStore.labelDrafts[item.id]}
          disabled={saving}
          {@attach (element) => {
            element.focus({ preventScroll: true });
            if (untrack(() => clipboardStore.labelDrafts[item.id] === (item.label ?? '')))
              element.select();
            return () => {
              if (document.activeElement === document.body)
                document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
            };
          }}
          onkeydown={(event) => {
            if (event.isComposing || event.keyCode === 229) return;
            if (event.key === 'Escape') {
              event.preventDefault();
              closeLabelEditor(item.id);
            }
          }}
        />
        <Button
          type="submit"
          size="icon"
          variant="ghost"
          class="h-7 w-7"
          data-tip={t.save}
          aria-label={t.save}
          disabled={busy}
        >
          <Check class="h-4 w-4" />
        </Button>
        <Button
          size="icon"
          variant="ghost"
          class="h-7 w-7"
          data-tip={t.cancel}
          aria-label={t.cancel}
          disabled={saving}
          onclick={() => closeLabelEditor(item.id)}
        >
          <X class="h-4 w-4" />
        </Button>
      </form>
    </div>
  {:else}
    <div role="gridcell" class="min-w-0 flex-1 self-stretch">
      <button
        type="button"
        tabindex="-1"
        class="clip-hit flex h-full w-full min-w-0 flex-col justify-center text-left"
        data-tip={showPreview ? undefined : meta}
        {...{ 'aria-description': meta }}
        class:pointer-events-none={missing && !multiSelecting}
        disabled={busy || (missing && !multiSelecting)}
        onmousedown={(event) => event.preventDefault()}
        onclick={use}
      >
        {#if gallery}
          {@render thumbnail()}
          {@render deviceBadge()}
          {#if slotLabel}<span class="photo-slot" aria-hidden="true">{position + 1}</span>{/if}
        {:else}
          <span class="summary" class:compact={!showActions} class:transferring={!!transfer}>
            <span class="min-w-0 flex-1">
              {#if item.label}
                <span class="line">{@render highlighted(item.label, marks?.label)}</span>
              {/if}
              {#if item.contentType === 'files'}
                <span class="flex min-w-0 items-center gap-1" class:secondary={!!item.label}>
                  {#if clipDetails.withoutLocation.has(item.id)}
                    <span class="shrink-0 text-xs text-primary">
                      {i18n.locale === 'zh-CN' ? '不带位置' : 'No location'}
                    </span>
                  {/if}
                  {#each visiblePaths as path, index (`${path}-${index}`)}
                    {#if index > 0}<span class="text-muted-foreground" aria-hidden="true">
                        ·
                      </span>{/if}
                    <span class="truncate">
                      {@render highlighted(fileBasename(path) || path, marks?.filenames[index])}
                    </span>
                  {/each}
                  {#if item.fileCount > visiblePaths.length}
                    <span
                      class="shrink-0 text-xs text-muted-foreground"
                      data-tip={i18n.fileCount(item.fileCount, clip.kind === 'folder')}
                    >
                      +{item.fileCount - visiblePaths.length}
                    </span>
                  {/if}
                </span>
                {#if transfer}
                  <span class="qb-fade-enter mt-0.5 flex h-4 w-full min-w-0 items-center">
                    <TransferProgress progress={transfer} variant="row" />
                  </span>
                {:else if !item.label}
                  {#if missing && !remoteOffline}
                    <span class="line secondary">{t.fileMissing}</span>
                  {:else if item.sourceDevice}
                    <span class="line secondary">
                      {item.sourceDevice}
                    </span>
                  {:else if item.fileCount === 1 && paths.length && fileDirname(paths[0])}
                    <span class="line secondary">
                      {@render highlighted(fileDirname(paths[0]), marks?.directory)}
                    </span>
                  {/if}
                {/if}
              {:else if item.contentType === 'image'}
                {#if marks?.imageExcerpt}
                  <span class="line" class:secondary={!!item.label}>
                    {@render highlighted(marks.imageExcerpt, marks.title)}
                  </span>
                {:else if !item.label}
                  <span class="line">{t.image}</span>
                {/if}
                {#if item.imageWidth && item.imageHeight && !(item.label && marks?.imageExcerpt)}
                  <span class="line secondary">{item.imageWidth} × {item.imageHeight}</span>
                {/if}
              {:else if link}
                <span class="line">{link.host}</span>
                <span class="line secondary">{link.path}</span>
              {:else if table}
                <span class="line">{table.title}</span>
                <span class="line secondary">{table.size}</span>
              {:else if clip.color && !item.label}
                <span class="line">{@render highlighted(text, marks?.title)}</span>
                <span class="line secondary">
                  {text === clip.color.rgb ? clip.color.hex : clip.color.rgb}
                </span>
              {:else if item.label || marks?.sourceApp.length || item.sourceDevice}
                <span class="line" class:secondary={!!item.label}>
                  {@render highlighted(text, marks?.title)}
                </span>
                {#if !item.label}
                  {#if item.sourceDevice}
                    <span class="line secondary">{item.sourceDevice}</span>
                  {:else if item.sourceApp}
                    <span class="line secondary">
                      {@render highlighted(item.sourceApp, marks?.sourceApp)}
                    </span>
                  {/if}
                {/if}
              {:else}
                <span class="two" class:code={clip.kind === 'code'}>
                  {@render highlighted(text, marks?.title)}
                </span>
              {/if}
            </span>
            {#if !showActions && !transfer && sending === undefined}
              <span class="row-meta">
                <span class="at">
                  {#if item.isPinned && (clipboardStore.displayPanel !== 'pinned' || history)}
                    <span
                      class="qb-pin-text animate-pin-pop"
                      data-pin-badge
                      data-tip={t.pinnedBadge}
                      aria-label={t.pinnedBadge}
                    >
                      <Star size={11} class="fill-current" />
                    </span>
                  {/if}
                  {clock}
                </span>
                {#if slotLabel}
                  <span class="slot-hint" aria-hidden="true" data-tip={slotLabel}>
                    {position + 1}
                  </span>
                {/if}
              </span>
            {/if}
          </span>
        {/if}
      </button>
    </div>

    {#if sending !== undefined && !transfer}
      <div
        role="gridcell"
        class="flex shrink-0 items-center gap-1 text-xs tabular-nums"
        class:photo-send={gallery}
      >
        <span
          role="progressbar"
          aria-label={phoneText[i18n.locale].send}
          aria-valuenow={sending}
          aria-valuemin="0"
          aria-valuemax="100"
        >
          {sending}%
        </span>
        <button
          type="button"
          class="row-action-btn"
          aria-label={phoneText[i18n.locale].stop}
          data-tip={phoneText[i18n.locale].stop}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => phoneLink.stop(item.id)}
        >
          <X class="size-4" />
        </button>
      </div>
    {/if}
    {#if transfer}
      <div role="gridcell" class="qb-fade-enter absolute right-2 top-1/2 -translate-y-1/2">
        <button
          type="button"
          class="row-action-btn"
          aria-label={t.cancel}
          data-tip={t.cancel}
          onpointermove={(event) => event.stopPropagation()}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => clipDetails.cancel(item.id)}
        >
          <X class="h-4 w-4" />
        </button>
      </div>
    {/if}
    {#if showActions}
      {@const alternate = clipboardStore.autoPaste ? (copied ? t.copied : t.copy) : t.paste}
      <div role="gridcell" class="row-actions flex shrink-0 items-center gap-0.5" class:labeled>
        {#each featured as action (action.id)}
          {@const Icon = actionIcons[action.id]}
          <button
            type="button"
            class="row-action-btn featured"
            data-tip={action.label}
            data-tip-clipped={labeled ? '' : undefined}
            aria-label={action.label}
            disabled={busy}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => onAction(action)}
          >
            <Icon size={labeled ? 14 : 16} />
            <span>{action.label}</span>
          </button>
        {/each}
        <button
          type="button"
          class="row-action-btn"
          data-tip={alternate}
          data-tip-keys={quickbarLabel('oppositeAction')}
          aria-label={alternate}
          disabled={busy || missing}
          onmousedown={(event) => event.preventDefault()}
          onclick={takeAlternate}
        >
          <SwapLabel value={copied} instant={copied}>
            {#if !clipboardStore.autoPaste}
              <ClipboardPaste class="h-4 w-4" />
            {:else if copied}
              <Check class="qb-success-text h-4 w-4" />
            {:else}
              <Copy class="h-4 w-4" />
            {/if}
          </SwapLabel>
        </button>
        {#if clipboardStore.displayPanel !== 'pinned' || history}
          <button
            type="button"
            class="row-action-btn {item.isPinned ? 'is-pinned' : ''}"
            data-tip={item.isPinned ? t.unpin : t.pin}
            aria-label={item.isPinned ? t.unpin : t.pin}
            aria-pressed={item.isPinned}
            disabled={busy}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => {
              onSelect();
              void clipboardStore.togglePin(item.id);
            }}
          >
            <Star class="h-4 w-4 {item.isPinned ? 'animate-pin-pop fill-current' : ''}" />
          </button>
        {/if}
        <button
          type="button"
          class="row-action-btn danger"
          data-tip={t.delete}
          aria-label={t.delete}
          disabled={busy}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => void clipboardStore.deleteItem(item.id)}
        >
          <Trash2 class="h-4 w-4" />
        </button>
        <button
          type="button"
          class="row-action-btn"
          class:suggested={suggestMenu}
          data-tip={t.actions}
          aria-label={t.actions}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          disabled={busy}
          onmousedown={(event) => event.preventDefault()}
          onclick={onMenu}
        >
          <MoreHorizontal class="h-4 w-4" />
        </button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .photo-send {
    position: absolute;
    right: 5px;
    top: 5px;
    padding-left: 7px;
    background: var(--qb-preview-surface);
    border-radius: 8px;
  }

  .row-content {
    display: flex;
    align-items: center;
    gap: 11px;
    position: relative;
    min-width: 0;
    padding: 0 11px 0 9px;
    border-radius: 11px;
  }

  .glyph-cell {
    flex: none;
    display: flex;
  }

  .clip-glyph,
  .tile {
    display: grid;
    place-items: center;
    width: 36px;
    height: 40px;
    position: relative;
    color: var(--muted-foreground);
    border-radius: 7px;
  }

  .tile {
    width: 32px;
    height: 32px;
    transition: opacity var(--motion-fast);
  }
  .app {
    width: 24px;
    height: 24px;
  }
  .tile :global(.file-badge) {
    width: 24px;
    height: 28px;
  }
  .shot {
    width: 32px;
    max-width: none;
    height: 32px;
    object-fit: cover;
    object-position: left top;
    border-radius: 6px;
    box-shadow: 0 0 0 1px var(--qb-divider);
  }

  .annotated,
  .badge {
    position: absolute;
    bottom: -1px;
    width: 17px;
    height: 17px;
    display: grid;
    place-items: center;
  }
  .device {
    right: -4px;
    bottom: -4px;
  }
  .device.overlay {
    right: -8px;
    bottom: -5px;
    border-radius: 5px;
    background: var(--qb-surface);
    color: var(--foreground);
  }
  .clip-row[data-active='true'] .device.overlay {
    background: var(--qb-preview-surface);
  }
  :global(.dark) .clip-row[data-active='true'] .device.overlay {
    background: #303034;
  }
  .annotated {
    left: -4px;
    bottom: -4px;
    color: var(--primary-foreground);
    background: var(--primary);
    border-radius: 50%;
  }
  .swatch {
    width: 24px;
    height: 24px;
    border-radius: 7px;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.12);
  }
  .clip-check {
    position: absolute;
    inset: 0;
    margin: auto;
    width: 20px;
    height: 20px;
    display: grid;
    place-items: center;
    border-radius: 999px;
    background: var(--qb-preview-surface);
    border: 1px solid color-mix(in srgb, var(--muted-foreground) 80%, transparent);
    opacity: 0;
    visibility: hidden;
    transition:
      opacity var(--motion-fast),
      visibility var(--motion-fast);
  }
  .clip-glyph:is(:hover, :focus-visible) .clip-check,
  .clip-row:is(.selecting, .photo):hover .clip-check,
  .clip-check.numbered {
    opacity: 1;
    visibility: visible;
  }
  .clip-row.unavailable .tile,
  .clip-row.unavailable .summary {
    opacity: 0.55;
  }
  .clip-glyph:is(:hover, :focus-visible) .tile,
  .clip-row.selecting:hover .tile,
  .clip-glyph[aria-pressed='true'] .tile {
    opacity: 0;
  }
  .clip-check.numbered {
    min-width: 22px;
    height: 22px;
    width: fit-content;
    padding-inline: 4px;
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: white;
    background: var(--pin-accent);
    border: none;
    animation: number-in var(--motion-base) var(--qb-ease);
  }
  :global(.dark) .clip-check.numbered {
    color: #1b1b1d;
  }

  @keyframes number-in {
    from {
      transform: scale(0.6);
    }
  }
  .summary {
    display: flex;
    width: 100%;
    font-size: 13.5px;
    line-height: 19px;
    overflow: hidden;
    align-items: center;
  }
  .summary.compact {
    gap: 11px;
    align-items: flex-start;
  }
  .summary.transferring {
    padding-right: 26px;
  }
  .two {
    display: -webkit-box;
    overflow-wrap: anywhere;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .two.code {
    font-family: var(--font-mono);
    font-size: 12px;
    line-height: 18px;
  }
  .line {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .secondary {
    color: var(--muted-foreground);
    font-size: 12.5px;
  }
  .summary > .row-meta {
    position: relative;
    flex: none;
    min-width: 24px;
    text-align: right;
    font-size: 11.5px;
    color: var(--muted-foreground);
    font-variant-numeric: tabular-nums;
  }
  .slot-hint,
  .at,
  .photo-slot {
    display: block;
    transition: opacity var(--motion-fast);
  }
  .at {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
  }
  .slot-hint {
    position: absolute;
    right: 0;
    top: 0;
    color: var(--foreground);
    font-weight: 600;
    font-size: 13px;
    opacity: 0;
  }
  :global(.modifier) .at:has(+ .slot-hint) {
    opacity: 0;
  }
  :global(.modifier) .slot-hint,
  :global(.modifier) .photo-slot {
    opacity: 1;
  }
  .photo {
    margin-bottom: 10px;
    padding: 0;
  }
  .photo .clip-hit {
    display: grid;
    place-items: center;
    border-radius: 10px;
    background: var(--qb-hover);
  }
  .photo .shot {
    width: 100%;
    height: 110px;
    border-radius: inherit;
    transition: box-shadow var(--motion-fast);
  }
  .photo[data-active='true'] .clip-hit {
    box-shadow:
      0 0 0 2px var(--qb-surface),
      0 0 0 4.5px var(--foreground);
  }
  .photo .glyph-cell {
    position: absolute;
    right: 5px;
    bottom: 5px;
    z-index: 1;
  }
  .photo .clip-glyph {
    width: 36px;
    height: 36px;
  }
  .photo .annotated {
    top: 6px;
    left: 6px;
  }
  .photo .device {
    inset: 6px 6px auto auto;
    width: 20px;
    height: 20px;
  }
  .photo-slot {
    position: absolute;
    left: 8px;
    bottom: 8px;
    min-width: 22px;
    height: 22px;
    padding: 0 6px;
    border-radius: 6px;
    color: var(--qb-surface);
    background: var(--foreground);
    font-size: 12.5px;
    line-height: 22px;
    font-weight: 600;
    text-align: center;
    opacity: 0;
  }
  .photo-editor {
    align-self: center;
  }
  :global([data-os='win']) :is(.clip-row, .photo .clip-hit) {
    border-radius: 6px;
  }
  :global([data-os='win']) :is(.shot, .swatch, .photo-slot) {
    border-radius: 4px;
  }
  @media (forced-colors: active) {
    .photo[data-active='true'] .clip-hit {
      outline: 2px solid Highlight;
    }
    .swatch {
      forced-color-adjust: none;
    }
  }
  .clip-row.reordering {
    position: absolute;
    width: auto;
    inset-inline: 0.5rem;
    z-index: 1;
    pointer-events: none;
    cursor: grabbing;
    background: var(--qb-selection);
    border: none;
    box-shadow: 0 3px 10px rgb(0 0 0 / 14%);
  }
  .clip-row.reordering:focus-visible,
  .clip-row.reordering :global(:focus-visible) {
    outline: none;
  }
  .featured span {
    display: none;
  }
  .labeled .row-action-btn.featured {
    width: auto;
    padding-inline: 0.5rem;
    gap: 0.25rem;
    font-size: 12px;
  }
  .labeled .featured span {
    display: inline;
  }
  .row-action-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.625rem;
    height: 1.625rem;
    border-radius: 5px;
    color: var(--muted-foreground);
  }
  .row-action-btn:hover:not(:disabled) {
    background: color-mix(in srgb, var(--foreground) 7%, transparent);
    color: var(--foreground);
  }
  .row-action-btn.danger:hover:not(:disabled) {
    color: var(--destructive);
  }
  .row-action-btn.is-pinned {
    color: var(--pin-accent);
  }
  .row-action-btn.is-pinned:hover:not(:disabled) {
    color: var(--pin-accent);
  }
  .row-action-btn:disabled {
    opacity: 0.3;
    pointer-events: none;
  }
  .row-action-btn.suggested {
    color: var(--primary);
    background: var(--qb-selection);
  }
</style>
