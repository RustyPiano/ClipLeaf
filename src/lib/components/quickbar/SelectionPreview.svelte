<script lang="ts">
  import { getAbortSignal } from 'svelte';
  import { flip } from 'svelte/animate';
  import { prefersReducedMotion } from 'svelte/motion';
  import { invoke } from '@tauri-apps/api/core';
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
  import type { ClipItem, ImagePreview, PasteMode } from '$lib/types';
  import { slidingIndicator } from './sliding-indicator';

  let {
    items,
    mergeAction,
    narrow,
    onBack,
    onMenu,
  }: {
    items: ClipItem[];
    mergeAction: Action | undefined;
    narrow: boolean;
    onBack: () => void;
    onMenu: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const zh = $derived(i18n.locale === 'zh-CN');
  const ids = $derived(items.map((item) => item.id));
  const stitch = $derived(mergeAction?.id === 'stitch');
  const bundle = $derived(items.length > 1 && items.every((item) => item.contentType === 'files'));
  const count = $derived(items.reduce((total, item) => total + item.fileCount, 0));
  const busy = $derived(clipboardStore.interactionPending || clipActions.isUsing);
  const pinned = $derived(items.every((item) => item.isPinned));
  const pinLabel = $derived(pinned ? t.batchUnpin : t.batchPin);
  const ready = $derived(!items.some((item) => clipDetails.needsDownload(item)));
  const sequence = $derived(sequenceAction());
  const paste = $derived(clipboardStore.autoPaste);
  let horizontal = $state(localStorage.getItem('action-option-stitch') === '1');
  let option = $state(0);
  const separator = $derived([undefined, '\n\n', zh ? '，' : ', ', ''][option]);
  const options = $derived(
    stitch
      ? mergeAction?.options
      : bundle || items.length < 2
        ? undefined
        : zh
          ? ['换行', '空行', '逗号', '不分隔']
          : ['New line', 'Blank line', 'Comma', 'None']
  );
  const primary = $derived.by(() => {
    if (bundle) return (paste ? t.paste : t.copy) + ' ' + i18n.format(t.fileCount, { n: count });
    if (stitch)
      return zh
        ? paste
          ? '拼接粘贴'
          : '拼接复制'
        : paste
          ? 'Stitch and paste'
          : 'Stitch and copy';
    return mergeAction?.label ?? (paste ? t.paste : t.copy);
  });
  let text = $state('');
  let error = $state('');
  let image = $state.raw<ImagePreview>();
  let pending = $state(false);
  let retry = $state(0);
  let dragging = $state('');
  let start = 0;
  let offset = $state(0);
  let cards: HTMLDivElement;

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

  $effect(() => {
    text = error = '';
    image = undefined;
    pending = false;
    if (!ready || clipboardStore.interactionPending || dragging) return;
    if (bundle || (!mergeAction && items[0].contentType !== 'text')) return;
    const signal = getAbortSignal();
    const order = ids;
    const side = horizontal;
    const join = separator;
    const pictures = stitch;
    void retry;
    pending = true;
    const timer = setTimeout(
      async () => {
        try {
          if (pictures) {
            const result = await clipActions.prepareImage(order, side);
            const discard = () => clipActions.discardImage(result.token);
            if (signal.aborted) return discard();
            signal.addEventListener('abort', discard, { once: true });
            image = result;
          } else {
            const result = await invoke<string>('preview_clip_text', {
              ids: order,
              joinLines: false,
              separator: join,
            });
            if (!signal.aborted) text = result;
          }
        } catch (reason) {
          if (!signal.aborted) error = userError(reason);
        } finally {
          if (!signal.aborted) pending = false;
        }
      },
      pictures ? 90 : 20
    );
    return () => clearTimeout(timer);
  });

  export async function take(mode: PasteMode = 'default') {
    if (busy || dragging || error) return;
    if (items.length === 1) return clipActions.useClip(items[0], mode);
    if (stitch && image) {
      const used = await clipActions.useImage(image.token, mode);
      if (!used || clipboardStore.keepOpen) retry++;
    } else if (bundle) await clipActions.useSelectedClips(mode, { bundleFiles: true });
    else if (separator !== undefined && !stitch)
      await clipActions.useSelectedClips(mode, { separator });
    else await clipActions.useSelectedClips(mode);
  }

  function choose(index: number) {
    selectionStore.cancelUse();
    if (stitch) {
      horizontal = index === 1;
      localStorage.setItem('action-option-stitch', String(index));
    } else option = index;
  }

  export function cycle(delta: number) {
    if (!options) return false;
    choose(((stitch ? Number(horizontal) : option) + delta + options.length) % options.length);
    return true;
  }

  function move(id: string, to: number) {
    const order = ids.slice();
    const from = order.indexOf(id);
    if (from < 0 || to === from || to < 0 || to >= order.length || busy) return;
    order.splice(from, 1);
    order.splice(to, 0, id);
    selectionStore.clearSelection();
    for (const key of order) selectionStore.selectedIds.add(key);
  }

  function begin(event: PointerEvent, id: string) {
    if (event.button !== 0 || busy) return;
    event.preventDefault();
    cards.setPointerCapture(event.pointerId);
    dragging = id;
    start = event.clientY;
    offset = 0;
  }

  function drag(event: PointerEvent) {
    if (!dragging) return;
    const bounds = cards.getBoundingClientRect();
    if (event.clientY < bounds.top + 15) cards.scrollTop -= 10;
    if (event.clientY > bounds.bottom - 15) cards.scrollTop += 10;
    const from = ids.indexOf(dragging);
    const to = Math.max(
      0,
      Math.min(items.length - 1, Math.floor((event.clientY - bounds.top + cards.scrollTop) / 44))
    );
    move(dragging, to);
    start += (to - from) * 44;
    offset = event.clientY - start;
  }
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
      title={pinLabel}
      disabled={busy}
      onclick={() => clipboardStore.batchTogglePin(ids)}
    >
      <Star size={16} class={pinned ? 'qb-pin-text fill-current' : ''} />
    </button>
    <button
      class="qb-action"
      type="button"
      aria-label={t.deleteSelected}
      title={t.deleteSelected}
      disabled={busy}
      onclick={() => clipboardStore.batchDeleteItems(ids)}
    >
      <Trash2 size={16} />
    </button>
  </header>
  <div class="flex min-h-0 flex-1 flex-col gap-3.5 px-[22px] pt-0.5 pb-3">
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
            duration: prefersReducedMotion.current || dragging === item.id ? 0 : 150,
          }}
        >
          <button
            type="button"
            class="grip"
            aria-label={zh ? '拖动调整顺序' : 'Drag to reorder'}
            disabled={busy}
            onpointerdown={(event) => begin(event, item.id)}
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
          {:else if item.contentType === 'image' && !stitch && items.length > 1}<small>
              {zh ? '不参与合并' : 'Skipped in merge'}
            </small>{/if}
          <button
            type="button"
            class="remove"
            disabled={busy}
            aria-label={zh ? '移出' : 'Remove'}
            onclick={() => selectionStore.toggleSelected(item.id)}
          >
            <X size={14} />
          </button>
        </div>
      {/each}
    </div>
    {#if options}
      <div
        {@attach slidingIndicator}
        class="qb-tabs flex max-w-full shrink-0 self-start rounded-[9px] p-0.5 text-[13px]"
        role="group"
        aria-label={stitch ? mergeAction?.label : zh ? '分隔方式' : 'Separator'}
      >
        {#each options as label, index (label)}
          <button
            type="button"
            class="truncate rounded-[7px] px-3 py-[5px]"
            aria-pressed={index === (stitch ? Number(horizontal) : option)}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => choose(index)}
          >
            {label}
          </button>
        {/each}
      </div>
    {/if}
    <div
      class="min-h-0 flex-1 overflow-auto text-[14.5px] leading-[1.75] whitespace-pre-wrap [overflow-wrap:anywhere] select-text"
      aria-busy={pending}
    >
      {#if error}<p role="alert">{error}</p>
      {:else if image}<figure class="flex h-full flex-col items-center justify-center gap-1">
          <img
            class="min-h-0 max-w-full rounded-lg object-contain"
            src={image.url}
            alt={mergeAction?.label}
          />
          <figcaption class="text-xs tabular-nums text-muted-foreground">
            {image.width} × {image.height}
          </figcaption>
        </figure>
      {:else if pending}<p class="qb-wait">{t.loading}</p>
      {:else}{text.slice(0, 1048576)}{#if text.length > 1048576}<p>
            {t.previewTruncated}
          </p>{/if}{/if}
    </div>
  </div>
  <footer class="qb-takebar">
    {#if items.length > 1}
      <button
        type="button"
        class="qb-action"
        aria-label={sequence.label}
        disabled={busy}
        onclick={sequence.run}
        title={i18n.format(t.sequenceHint, { key: shortcutLabel('CommandOrControl+V') })}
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
      title={t.moreActions + ' · ' + quickbarLabel('moreActions')}
      onclick={onMenu}
    >
      <Ellipsis size={16} />
    </button>
    <button
      type="button"
      class="qb-action"
      onmousedown={(event) => event.preventDefault()}
      disabled={busy || !!error}
      onclick={() => take('opposite')}
    >
      {paste ? t.copy : t.paste}
    </button>
    <button type="button" class="qb-go" disabled={busy || !!error} onclick={() => take()}>
      <span>{primary}</span><kbd>{shortcutLabel('Enter')}</kbd>
    </button>
  </footer>
</div>

<style>
  footer {
    container-type: inline-size;
  }
  .cards {
    flex: none;
    max-height: min(220px, 48%);
    overflow: auto;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 6px;
    padding: 1px;
    scrollbar-width: none;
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
