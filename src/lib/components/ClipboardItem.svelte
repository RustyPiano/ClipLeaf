<script lang="ts">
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
  import { getNow } from '$lib/utils/now.svelte';
  import {
    Copy,
    ClipboardPaste,
    Trash2,
    Star,
    Check,
    MoreHorizontal,
    X,
    Monitor,
    MonitorOff,
    Pencil,
  } from 'lucide-svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { copyTime } from '$lib/stores/copy-history.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import Button from './ui/Button.svelte';
  import ClipGlyph from './ClipGlyph.svelte';
  import TransferProgress from './TransferProgress.svelte';

  const MATCH_LEADING_CHARS = 12;

  let {
    item,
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
    onMenu: (button: HTMLButtonElement) => void;
    onSelect: () => void;
    onToggleSelect: () => void;
    onExtendSelect: () => void;
    onUse: () => void | Promise<void>;
    onReorder?: (press: PointerEvent, event: PointerEvent) => void;
  } = $props();

  const t = $derived(i18n.t);
  const clip = $derived(describeClip(item, t.emptyContent));
  const { paths, text } = $derived(clip);
  const visiblePaths = $derived(item.label ? paths.slice(0, 1) : paths.slice(0, 2));
  const history = $derived(clipboardStore.copyHistory);
  const time = $derived(
    formatClipTime((history ? copyTime(item) : item.timestamp) * 1000, getNow(), i18n.locale, {
      justNow: t.justNow,
      minutesAgo: (n) => i18n.format(t.minutesAgo, { n }),
      yesterday: t.yesterday,
    })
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
    !item.sourceDevice && item.sourceApp ? appIconStore.get(item.sourceApp) : null
  );
  const marks = $derived(searchQuery ? item.highlights : undefined);

  const editing = $derived(clipboardStore.editingLabelId === item.id);
  const missing = $derived(clipDetails.fileMissing(item.id));
  const remoteStatus = $derived(item.sourceDevice ? clipDetails.remote.get(item.id) : undefined);
  const remoteOffline = $derived(!!remoteStatus && !remoteStatus.ready && !remoteStatus.online);
  const activeTransfer = $derived(clipDetails.progress.has(item.id));
  const transfer = $derived(!transferInPreview && clipDetails.progress.get(item.id));
  const saving = $derived(clipboardStore.savingLabelIds.has(item.id));
  const showActions = $derived(
    !showPreview && selected && !multiSelecting && !transfer && !clipboardStore.editingLabelId
  );
  let copied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout>;

  async function takeAlternate() {
    if (!clipboardStore.autoPaste) return clipActions.useClip(item, 'opposite');
    if (await clipActions.copyToClipboard(item)) {
      copied = true;
      clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copied = false), 1500);
    }
  }

  let wasTransferring = false;
  let trackedId = '';
  let transferCompleted = $state(false);
  let transferDoneTimer: ReturnType<typeof setTimeout>;
  const busy = $derived(clipActions.isUsing || clipboardStore.interactionPending || saving);

  $effect(() => {
    const id = item.id;
    const transferring = activeTransfer;
    const isReady = !!remoteStatus?.ready;
    if (id !== trackedId) {
      trackedId = id;
      wasTransferring = transferring;
      transferCompleted = false;
      clearTimeout(transferDoneTimer);
      return;
    }
    if (transferring) {
      wasTransferring = true;
      transferCompleted = false;
      clearTimeout(transferDoneTimer);
    } else if (wasTransferring) {
      wasTransferring = false;
      if (isReady) {
        transferCompleted = true;
        clearTimeout(transferDoneTimer);
        transferDoneTimer = setTimeout(() => (transferCompleted = false), 1500);
      }
    }
  });

  onDestroy(() => {
    clearTimeout(copyTimer);
    clearTimeout(transferDoneTimer);
  });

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
      onSelect();
      void onUse();
    }
  }
</script>

{#snippet highlighted(value: string, ranges?: [number, number][])}
  {#each highlightSegments( value, ranges ?? [], { maxLeadingChars: MATCH_LEADING_CHARS } ) as seg, i (i)}
    {#if seg.match}<mark class="qb-mark">{seg.text}</mark>{:else}{seg.text}{/if}
  {/each}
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
  style:top={dragTop !== undefined ? dragTop + 'px' : undefined}
  style:translate={shift ? '0 ' + shift + 'px' : undefined}
  style:height={`${ROW_HEIGHT_REM}rem`}
  class="clip-row group relative flex w-full items-center gap-2.5 rounded-lg px-2.5"
  onpointerdown={pointerDown}
  onpointermove={pointerMove}
  onlostpointercapture={() => (press = null)}
>
  <div role="gridcell" class="flex flex-none items-center">
    {#if history}
      <span class="clip-glyph flex h-6 w-6 items-center justify-center"><ClipGlyph {clip} /></span>
    {:else}
      <button
        type="button"
        class="clip-glyph group/glyph flex h-6 w-6 items-center justify-center rounded-md"
        title={t.toggleSelection}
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
        <span
          class="clip-check items-center justify-center rounded-full {multiSelected ||
          multiSelecting
            ? 'flex'
            : 'hidden group-hover/glyph:flex'}"
          aria-hidden="true"
        >
          {#if selectionPosition}<span class="px-0.5 text-[9px] font-semibold tabular-nums">
              {selectionPosition}
            </span>{:else if multiSelected}<Check class="h-2.5 w-2.5" strokeWidth={3} />{/if}
        </span>
        <span class={multiSelected || multiSelecting ? 'hidden' : 'group-hover/glyph:hidden'}>
          <ClipGlyph {clip} size={16} />
        </span>
      </button>
    {/if}
  </div>

  {#if editing}
    <div role="gridcell" class="min-w-0 flex-1 self-stretch">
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
          title={t.save}
          aria-label={t.save}
          disabled={busy}
        >
          <Check class="h-4 w-4" />
        </Button>
        <Button
          size="icon"
          variant="ghost"
          class="h-7 w-7"
          title={t.cancel}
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
        class:pr-14={!showActions}
        class:pointer-events-none={missing && !multiSelecting}
        disabled={busy || (missing && !multiSelecting)}
        onmousedown={(event) => event.preventDefault()}
        onclick={use}
      >
        <span class="flex min-w-0 flex-col justify-center">
          {#if item.label}
            <span class="truncate text-[13px] font-medium leading-[1.3] text-foreground">
              {@render highlighted(item.label, marks?.label)}
            </span>
          {/if}
          {#if item.contentType === 'text'}
            <span
              class="{item.label
                ? 'truncate text-[12px] text-muted-foreground'
                : 'truncate text-[13px] text-foreground'} leading-[1.35] {clip.kind === 'code'
                ? 'font-mono text-[12px]'
                : clip.kind === 'link'
                  ? 'qb-link-text'
                  : ''}"
            >
              {@render highlighted(text, marks?.title)}
            </span>
          {:else if item.contentType === 'files'}
            <span class="flex min-w-0 items-center gap-1">
              {#each visiblePaths as path, index (`${path}-${index}`)}
                {#if index > 0}
                  <span class="flex-none text-xs text-muted-foreground/50" aria-hidden="true">
                    ·
                  </span>
                {/if}
                <span class="truncate text-[13px] leading-[1.35] text-foreground">
                  {@render highlighted(fileBasename(path) || path, marks?.filenames[index])}
                </span>
              {/each}
              {#if item.fileCount > visiblePaths.length}
                <span
                  class="flex-none text-[11px] font-medium text-muted-foreground"
                  title={i18n.fileCount(item.fileCount, clip.kind === 'folder')}
                >
                  +{item.fileCount - visiblePaths.length}
                </span>
              {/if}
            </span>
            {#if item.fileCount === 1 && !item.label && fileDirname(paths[0])}
              <span class="truncate text-[11px] leading-[1.25] text-muted-foreground">
                {@render highlighted(fileDirname(paths[0]), marks?.directory)}
              </span>
            {/if}
          {:else}
            <span class="flex min-w-0 items-center gap-2">
              {#if item.imageVersion}
                {#key item.imageVersion}
                  <span class="relative flex shrink-0">
                    <img
                      src={clipImageUrl('thumb', item.id, item.imageVersion)}
                      onerror={(event) => event.currentTarget.setAttribute('hidden', '')}
                      draggable="false"
                      alt={item.label || t.image}
                      class="{item.label
                        ? 'h-4'
                        : 'h-7'} w-auto max-w-[120px] rounded border border-border object-cover"
                      loading="lazy"
                    />
                    {#if item.hasAnnotation}
                      <span
                        class="absolute -right-1 -bottom-0.5 rounded-full bg-primary p-0.5 text-primary-foreground"
                        title={t.annotated}
                      >
                        <Pencil size={10} />
                      </span>
                    {/if}
                  </span>
                {/key}
              {/if}
              {#if marks?.imageExcerpt}
                <span
                  class="truncate {item.label
                    ? 'text-[12px] text-muted-foreground'
                    : 'text-[13px] text-foreground'} leading-[1.35]"
                >
                  {@render highlighted(marks.imageExcerpt, marks.title)}
                </span>
              {/if}
            </span>
          {/if}
        </span>

        {#if transfer}
          <span class="qb-transfer-enter mt-0.5 flex h-4 w-full min-w-0 items-center">
            <TransferProgress progress={transfer} variant="row" />
          </span>
        {:else}
          <span class="row-meta mt-0.5 flex h-4 min-w-0 flex-none items-center gap-1.5">
            {#if item.sourceDevice}
              {#if transferCompleted}
                <Check
                  class="qb-success-text qb-transfer-enter h-3.5 w-3.5 flex-none"
                  aria-hidden="true"
                />
              {:else if remoteOffline}
                <MonitorOff
                  class="h-3.5 w-3.5 flex-none text-muted-foreground/65"
                  aria-hidden="true"
                />
              {:else}
                <Monitor class="h-3.5 w-3.5 flex-none text-muted-foreground" aria-hidden="true" />
              {/if}
            {:else if appIcon}
              <img
                src={appIcon}
                draggable="false"
                alt=""
                class="h-3.5 w-3.5 flex-none rounded-[3px]"
              />
            {/if}
            <span class="truncate text-[12px] leading-4 text-muted-foreground">
              {@render highlighted(meta, item.sourceDevice ? undefined : marks?.sourceApp)}
            </span>
          </span>
        {/if}
      </button>
    </div>

    {#if transfer}
      <div role="gridcell" class="qb-fade-enter absolute right-2 top-1/2 -translate-y-1/2">
        <button
          type="button"
          class="row-action-btn"
          aria-label={t.cancel}
          title={t.cancel}
          onpointermove={(event) => event.stopPropagation()}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => clipDetails.cancel(item.id)}
        >
          <X class="h-4 w-4" />
        </button>
      </div>
    {:else if !showActions}
      <div
        class="pointer-events-none absolute right-2.5 top-1/2 flex -translate-y-1/2 items-center gap-1.5"
      >
        {#if item.isPinned}
          <span
            class="qb-pin-text animate-pin-pop inline-flex items-center"
            data-pin-badge
            title={t.pinnedBadge}
            aria-label={t.pinnedBadge}
          >
            <Star class="h-3 w-3 fill-current" />
          </span>
        {/if}
        {#if slotLabel}
          <span
            class="slot-hint text-[11px] font-medium tabular-nums text-muted-foreground"
            aria-hidden="true"
          >
            {slotLabel}
          </span>
        {/if}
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
            title={action.label}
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
          title={alternate}
          aria-label={alternate}
          disabled={busy || missing}
          onmousedown={(event) => event.preventDefault()}
          onclick={takeAlternate}
        >
          {#if !clipboardStore.autoPaste}
            <ClipboardPaste class="h-4 w-4" />
          {:else if copied}
            <Check class="qb-success-text h-4 w-4" />
          {:else}
            <Copy class="h-4 w-4" />
          {/if}
        </button>
        {#if selectionStore.panel !== 'pinned' || history}
          <button
            type="button"
            class="row-action-btn {item.isPinned ? 'is-pinned' : ''}"
            title={item.isPinned ? t.unpin : t.pin}
            aria-label={item.isPinned ? t.unpin : t.pin}
            aria-pressed={item.isPinned}
            disabled={busy}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => {
              onSelect();
              void clipboardStore.togglePin(item.id, false);
            }}
          >
            <Star class="h-4 w-4 {item.isPinned ? 'animate-pin-pop fill-current' : ''}" />
          </button>
        {/if}
        <button
          type="button"
          class="row-action-btn danger"
          title={t.delete}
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
          title={t.actions}
          aria-label={t.actions}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          disabled={busy}
          onmousedown={(event) => event.preventDefault()}
          onclick={(event) => onMenu(event.currentTarget)}
        >
          <MoreHorizontal class="h-4 w-4" />
        </button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .clip-row {
    --row-surface: var(--qb-surface);
    background-color: var(--row-surface);
    border-block: 1px solid transparent;
    background-clip: padding-box;
  }
  .clip-row:hover:not([data-active='true']) {
    transition: background-color 70ms ease-out;
    --row-surface: var(--qb-hover);
  }
  .clip-row[data-multi='true'] {
    --row-surface: var(--qb-multi);
  }
  .clip-row[data-active='true'] {
    --row-surface: var(--qb-selection);
  }
  .clip-row[data-active='true'][data-multi='true'] {
    --row-surface: color-mix(in srgb, var(--primary) 16%, var(--qb-surface));
  }
  .clip-glyph {
    color: color-mix(in srgb, var(--muted-foreground) 80%, transparent);
  }
  .clip-row[data-active='true'] .clip-glyph {
    color: var(--foreground);
  }
  .clip-check {
    min-width: 15px;
    height: 15px;
    box-shadow: inset 0 0 0 1.3px color-mix(in srgb, var(--muted-foreground) 70%, transparent);
  }
  .clip-row[data-multi='true'] .clip-check {
    color: var(--primary-foreground);
    background: var(--primary);
    box-shadow: none;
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
