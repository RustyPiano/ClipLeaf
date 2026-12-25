<script lang="ts">
  import { expand, followHeight, motionDuration } from '$lib/motion';
  import { flushSync } from 'svelte';
  import { flip } from 'svelte/animate';
  import StitchPreview from './StitchPreview.svelte';
  import TemplateFields from './TemplateFields.svelte';
  import TransferProgress from '../TransferProgress.svelte';
  import { selectionKind, selectionOutput } from '$lib/stores/selection-output.svelte';
  import { ChevronLeft, Ellipsis, GripVertical, ListOrdered, Star, Trash2, X } from 'lucide-svelte';
  import { type Action, sequenceAction } from '$lib/actions';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import { i18n } from '$lib/i18n';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { decodeFilePaths, fileBasename } from '$lib/utils/clip-items';
  import { userError } from '$lib/utils/user-error';
  import type { ClipItem, PasteMode, RemoteFilesProgress } from '$lib/types';
  import { growButton } from './grow-button';
  import { slidingIndicator } from './sliding-indicator';

  let {
    items,
    mergeAction,
    previewTransfer,
    menuOpen,
    narrow,
    onBack,
    onMenu,
  }: {
    items: ClipItem[];
    mergeAction: Action | undefined;
    previewTransfer?: RemoteFilesProgress;
    menuOpen: boolean;
    narrow: boolean;
    onBack: () => void;
    onMenu: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const zh = $derived(i18n.locale === 'zh-CN');
  const ids = $derived(items.map((item) => item.id));
  const kind = $derived(selectionKind(items));
  const images = $derived(items.every((item) => item.contentType === 'image'));
  let stitchView = $state<StitchPreview>();
  let stitchError = $state('');
  const pendingTake = $derived(selectionStore.pendingSelection);
  const sequential = $derived(
    pendingTake ? pendingTake.intent === 'start_paste_sequence' : kind === 'sequence'
  );
  const busy = $derived(clipboardStore.interactionPending || clipActions.isUsing);
  const pinned = $derived(items.every((item) => item.isPinned));
  const sequenceHint = $derived(
    i18n.format(t.sequenceHint, { key: shortcutLabel('CommandOrControl+V') })
  );
  const pinLabel = $derived(pinned ? t.batchUnpin : t.batchPin);
  const sequence = $derived(sequenceAction());
  const paste = $derived(clipActions.selectionMode() === 'paste');
  const template = $derived(selectionOutput.template);
  const text = $derived(sequential ? '' : selectionOutput.text);
  const options = $derived(
    kind !== 'merge' || sequential || pendingTake?.options?.layout
      ? undefined
      : zh
        ? ['换行', '空行', '逗号', '不分隔']
        : ['New line', 'Blank line', 'Comma', 'None']
  );
  const primary = $derived.by(() => {
    if (sequential) return sequence.label;
    if (!pendingTake && mergeAction) return mergeAction.label;
    return paste ? t.paste : t.copy;
  });
  const error = $derived(
    images
      ? stitchError
      : !menuOpen && selectionOutput.error
        ? userError(selectionOutput.error)
        : ''
  );
  let dragging = $state('');
  let grabOffset = 0;
  let pointerY: number | undefined;
  const cardStep = 44;
  let offset = $state(0);
  let cards = $state<HTMLDivElement>()!;

  function summary(item: ClipItem) {
    if (item.label) return item.label;
    if (item.contentType === 'image')
      return item.imageWidth
        ? t.image + ' · ' + item.imageWidth + ' × ' + item.imageHeight
        : t.image;
    if (item.contentType === 'files')
      return decodeFilePaths(item)
        .map(fileBasename)
        .join(zh ? '、' : ', ');
    return item.content || t.emptyContent;
  }

  export async function take(mode: PasteMode = clipActions.selectionMode()) {
    if (busy || dragging || error) return;
    if (sequential && pendingTake && mode !== 'paste') return;
    if (kind === 'stitch') await stitchView!.take(mode);
    else await clipActions.submitSelection(mode);
  }

  function choose(index: number) {
    selectionStore.beginUse();
    selectionOutput.option = index;
  }

  export function cycle(delta: number) {
    if (images) return stitchView!.cycle(delta);
    if (!options) return false;
    const next = selectionOutput.option + delta;
    if (next >= 0 && next < options.length) choose(next);
    return true;
  }

  function move(id: string, to: number) {
    const order = ids.slice();
    const from = order.indexOf(id);
    if (from < 0 || to === from || to < 0 || to >= order.length || busy) return;
    order.splice(from, 1);
    order.splice(to, 0, id);
    const { scrollTop } = cards;
    selectionStore.reorder(order);
    flushSync();
    cards.scrollTop = scrollTop;
  }

  function begin(event: PointerEvent, id: string, index: number) {
    if (event.button !== 0 || busy) return;
    event.preventDefault();
    cards.setPointerCapture(event.pointerId);
    dragging = id;
    pointerY = undefined;
    grabOffset =
      event.clientY - cards.getBoundingClientRect().top + cards.scrollTop - index * cardStep;
    offset = 0;
  }

  function positionCard(y: number, bounds: DOMRect) {
    const top = Math.max(0, Math.min(bounds.height - 40, y - bounds.top - grabOffset));
    const position = top + cards.scrollTop;
    const to = Math.min(items.length - 1, Math.round(position / cardStep));
    move(dragging, to);
    offset = position - to * cardStep;
  }

  function drag(event: PointerEvent) {
    if (!dragging) return;
    pointerY = event.clientY;
    positionCard(pointerY, cards.getBoundingClientRect());
  }

  $effect(() => {
    if (!dragging) return;
    let last = performance.now();
    const scroll = (now: number) => {
      if (pointerY !== undefined) {
        const bounds = cards.getBoundingClientRect();
        const delta =
          Math.min(0, pointerY - bounds.top - 20) + Math.max(0, pointerY - bounds.bottom + 20);
        const before = cards.scrollTop;
        if (delta)
          cards.scrollTop +=
            Math.max(-1, Math.min(1, delta / 20)) * Math.min(now - last, 32) * 0.65;
        if (cards.scrollTop !== before) positionCard(pointerY, bounds);
      }
      last = now;
      frame = requestAnimationFrame(scroll);
    };
    let frame = requestAnimationFrame(scroll);
    return () => cancelAnimationFrame(frame);
  });
</script>

<div class="qb-fade-enter flex h-full min-h-0 flex-col" data-selection>
  <header class="flex h-[46px] shrink-0 items-center gap-1 pr-2 pl-[22px] text-[13.5px]">
    {#if narrow}<button
        class="qb-action"
        type="button"
        aria-label={quickbarLabels[i18n.locale].backToList}
        onclick={onBack}
      >
        <ChevronLeft size={16} />
      </button>{/if}
    <strong class="font-semibold">{i18n.format(t.selectedCount, { n: items.length })}</strong>
    <button
      class="qb-action"
      type="button"
      aria-label={t.cancel}
      onclick={() => selectionStore.clearSelection()}
    >
      <X size={16} />
    </button>
    <button
      class="qb-action ml-auto"
      type="button"
      aria-label={pinLabel}
      data-tip={pinLabel}
      disabled={busy}
      onclick={() => clipboardStore.batchTogglePin(ids)}
    >
      <Star size={16} class={pinned ? 'qb-pin-text fill-current' : ''} />
    </button>
    <button
      class="qb-action"
      type="button"
      aria-label={t.deleteSelected}
      data-tip={t.deleteSelected}
      disabled={busy}
      onclick={() => clipboardStore.batchDeleteItems(ids)}
    >
      <Trash2 size={16} />
    </button>
  </header>
  {#if images}
    <StitchPreview
      bind:this={stitchView}
      bind:error={stitchError}
      {items}
      options={mergeAction?.options ?? []}
      horizontal={selectionOutput.horizontal}
      active={!menuOpen}
      onDirection={(horizontal) => (selectionOutput.horizontal = horizontal)}
      onReorder={(order) => selectionStore.reorder(order)}
      onRemove={(id) => selectionStore.toggleSelected(id)}
    />
  {:else}
    <div class="flex min-h-0 flex-1 flex-col gap-3.5 px-[22px] pt-0.5 pb-3 [container-type:size]">
      <div {@attach (node) => followHeight(node)} class="shrink-0">
        <div
          role="group"
          aria-label={i18n.format(t.selectedCount, { n: items.length })}
          bind:this={cards}
          class="cards"
          onpointermove={drag}
          onlostpointercapture={() => (dragging = '')}
        >
          {#each items as item, index (item.id)}
            <div
              class="card"
              class:lift={dragging === item.id}
              style:translate={dragging === item.id ? '0 ' + offset + 'px' : undefined}
              animate:flip={{
                duration: dragging === item.id ? 0 : motionDuration('base'),
              }}
            >
              <button
                type="button"
                class="grip"
                aria-label={zh ? '拖动调整顺序' : 'Drag to reorder'}
                disabled={busy}
                onpointerdown={(event) => begin(event, item.id, index)}
                onkeydown={(event) => {
                  if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
                  event.preventDefault();
                  move(item.id, index + (event.key === 'ArrowUp' ? -1 : 1));
                }}
              >
                <GripVertical size={14} /><b>{index + 1}</b>
                <span class="min-w-0 flex-1 truncate text-left">{summary(item)}</span>
              </button>
              {#if clipDetails.fileMissing(item.id)}<small>{t.fileMissing}</small>
              {:else if clipDetails.needsDownload(item)}<small>
                  {zh ? '还没接收' : 'Not received'}
                </small>
              {:else if item.contentType !== 'text' && kind === 'merge'}<small>
                  {zh ? '不参与合并' : 'Skipped in merge'}
                </small>{/if}
              <button
                type="button"
                class="pressable remove"
                disabled={busy}
                aria-label={zh ? '移出' : 'Remove'}
                onclick={() => selectionStore.toggleSelected(item.id)}
              >
                <X size={14} />
              </button>
            </div>
          {/each}
        </div>
      </div>
      {#if options}
        <div transition:expand class="shrink-0">
          <div
            {@attach slidingIndicator}
            class="qb-tabs inline-flex max-w-full rounded-[9px] p-0.5 text-[13px]"
            role="group"
            aria-label={zh ? '分隔方式' : 'Separator'}
          >
            {#each options as label, index (label)}
              <button
                type="button"
                class="truncate rounded-[7px] px-3 py-[5px]"
                aria-pressed={index === selectionOutput.option}
                onmousedown={(event) => event.preventDefault()}
                onclick={() => choose(index)}
              >
                {label}
              </button>
            {/each}
          </div>
        </div>
      {/if}
      <div class="min-h-0 flex-1 [container-type:inline-size]">
        <div
          class="-mr-[22px] h-full overflow-auto text-[14.5px] leading-[1.75] whitespace-pre-wrap [overflow-wrap:anywhere] select-text"
          aria-busy={selectionOutput.pending}
        >
          <div class="h-full w-[100cqw]">
            {#if error}
              <p role="alert">
                {error}
                {#if selectionOutput.canRetry}<button
                    type="button"
                    class="qb-action"
                    onclick={() => selectionOutput.read()}
                  >
                    {zh ? '重试' : 'Retry'}
                  </button>{/if}
              </p>
            {/if}
            {#if selectionOutput.pending && !selectionOutput.hasPreview}<p class="qb-wait">
                {t.loading}
              </p>
            {:else if template}
              <TemplateFields
                missing={pendingTake?.missing}
                onEdit={() => selectionStore.editFields()}
                {template}
                initialValues={selectionOutput.initialValues}
                bind:values={selectionOutput.values}
                onSubmit={(opposite) => take(clipActions.selectionMode(opposite))}
              />
            {:else}{text.slice(0, 1048576)}{#if text.length > 1048576}<p>
                  {t.previewTruncated}
                </p>{/if}{/if}
          </div>
        </div>
      </div>
    </div>
  {/if}
  <footer class="qb-takebar">
    {#if previewTransfer}
      <div class="qb-fade-enter flex min-w-0 flex-1 items-center gap-2 pl-1">
        <TransferProgress progress={previewTransfer} />
        <button
          type="button"
          class="qb-action shrink-0"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => previewTransfer && clipDetails.cancel(previewTransfer.id)}
        >
          {t.cancel}
        </button>
      </div>
    {:else}
      {#if items.length > 1 && !sequential}
        <button
          type="button"
          class="qb-action"
          aria-label={sequence.label}
          disabled={busy}
          onclick={sequence.run}
          data-tip={sequenceHint}
          {...{ 'aria-description': sequenceHint }}
        >
          <ListOrdered size={16} /><span>{sequence.label}</span>
        </button>
      {/if}
      <button
        type="button"
        class="qb-action mr-auto"
        disabled={busy}
        aria-haspopup="menu"
        aria-label={t.moreActions}
        data-tip={t.moreActions}
        data-tip-keys={quickbarLabel('moreActions')}
        onclick={onMenu}
      >
        <Ellipsis size={16} />
      </button>
      {#if !sequential}
        <button
          type="button"
          class="qb-action"
          onmousedown={(event) => event.preventDefault()}
          disabled={busy || !!error}
          data-tip={paste ? t.copy : t.paste}
          data-tip-keys={quickbarLabel('oppositeAction')}
          onclick={() => take(clipActions.selectionMode(true))}
        >
          {paste ? t.copy : t.paste}
        </button>
      {/if}
      <button
        type="button"
        class="qb-go"
        {@attach growButton}
        disabled={busy || !!error}
        data-tip={primary}
        data-tip-keys={shortcutLabel('Enter')}
        onclick={() => take()}
      >
        {#if sequential}<ListOrdered size={16} />{/if}<span>
          {pendingTake ? primary : clipActions.feedback || primary}
        </span><kbd>{shortcutLabel('Enter')}</kbd>
      </button>
    {/if}
  </footer>
</div>

<style>
  footer {
    container-type: inline-size;
  }
  .cards {
    overflow-anchor: none;
    overscroll-behavior: contain;
    max-height: min(220px, 48cqh);
    overflow: auto;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 6px;
    padding: 1px;
    scrollbar-width: none;
  }
  .cards::-webkit-scrollbar {
    display: none;
  }
  .card {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    padding: 0 6px;
    border-radius: 10px;
    background: light-dark(#f6f6f4, #323236);
    font-size: 13px;
  }
  .grip {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 100%;
    min-width: 0;
    flex: 1;
    cursor: grab;
    touch-action: none;
  }
  .grip b {
    color: var(--pin-accent);
    font-variant-numeric: tabular-nums;
  }
  .card small,
  .remove {
    color: var(--muted-foreground);
  }
  .remove {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 6px;
  }
  .remove:hover {
    background: var(--qb-hover);
    color: var(--foreground);
  }
  .lift {
    position: relative;
    z-index: 2;
    box-shadow:
      0 0 0 1px var(--border),
      0 8px 20px rgb(0 0 0/0.18);
  }
  .lift .grip {
    cursor: grabbing;
  }
  @container (width < 380px) {
    footer .qb-action:first-child span {
      display: none;
    }
  }
</style>
