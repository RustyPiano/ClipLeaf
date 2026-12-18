<script lang="ts">
  import CellGrid from '$lib/split/CellGrid.svelte';
  import { tableContent, type Content } from '$lib/split/model';
  import { getAbortSignal, onDestroy, tick } from 'svelte';
  import {
    Pin,
    Scissors,
    Columns2,
    Rows2,
    FileDown,
    Files,
    Shrink,
    GalleryVerticalEnd,
    CalendarClock,
    History,
    EyeOff,
    Flag,
    ListFilter,
    ArrowDownAZ,
    Palette,
    PanelRight,
    Undo2,
    CaseSensitive,
    Copy,
    Eraser,
    FileText,
    FolderOpen,
    Link2,
    ListOrdered,
    MapPinOff,
    Pencil,
    QrCode,
    Star,
    Tag,
    Trash2,
    WrapText,
    Braces,
    ClipboardPaste,
    Search,
    TextCursorInput,
  } from 'lucide-svelte';
  import {
    keepOpenAction,
    listActions,
    matchesAction,
    takesPaste,
    selectionActions,
    type Action,
    type ActionHost,
  } from '$lib/actions';
  import { CODE_PREVIEW_CLASS, SEARCH_INPUT_ID } from '$lib/constants';
  import { i18n } from '$lib/i18n';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { clipboardStore as store } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { canBeTemplate } from '$lib/utils/template';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import type { ClipDetail, ClipItem, ImagePreview, ImageTextLine, PasteMode } from '$lib/types';
  import { highlightSegments, looksLikeCode } from '$lib/utils/clip-items';
  import { formatBytes } from '$lib/utils/format-bytes';
  import { createQuickbarHover } from '$lib/utils/quickbar-hover';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { userError } from '$lib/utils/user-error';
  import ClipTag, { clipTag } from './ClipTag.svelte';
  import QrCodePreview from '../preview/QrCodePreview.svelte';

  let {
    item,
    selected,
    split,
    host,
    close,
  }: {
    item: ClipItem;
    selected: ClipItem[];
    split: boolean;
    host: ActionHost;
    close: () => void;
  } = $props();
  const icons: Record<string, typeof Copy> = {
    keepOpen: Pin,
    split: Scissors,
    row: Columns2,
    column: Rows2,
    compress: Shrink,
    stitch: GalleryVerticalEnd,
    copyFile: Files,
    saveFile: FileDown,
    date: CalendarClock,
    report: Flag,
    unique: ListFilter,
    sort: ArrowDownAZ,
    hex: Palette,
    rgb: Palette,
    hsl: Palette,
    history: History,
    view: PanelRight,
    original: Undo2,
    filename: TextCursorInput,
    joinLines: WrapText,
    cleanLinks: Eraser,
    sourceUrl: Link2,
    open: Link2,
    qr: QrCode,
    scan: QrCode,
    upper: CaseSensitive,
    lower: CaseSensitive,
    capitalize: CaseSensitive,
    formatJson: Braces,
    compactJson: Braces,
    reveal: FolderOpen,
    paths: FileText,
    withoutLocation: MapPinOff,
    copy: Copy,
    paste: ClipboardPaste,
    edit: Pencil,
    annotate: Pencil,
    restoreImage: Undo2,
    pin: Star,
    label: Tag,
    delete: Trash2,
    sequence: ListOrdered,
    filter: Search,
    exclude: EyeOff,
  };
  const t = $derived(i18n.t);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const tag = $derived(clipTag(item, selected.length));
  let full = $state.raw<ClipDetail | null>(null);
  let imageText = $state.raw<ImageTextLine[]>([]);
  let loading = $state(true);
  let failure = $state('');
  let input: HTMLInputElement;
  let results: HTMLDivElement;
  let query = $state('');
  let index = $state(0);
  let composing = false;

  $effect(() => {
    const singleFavorite = selected.length === 1 && canBeTemplate(selected[0]);
    const target = singleFavorite ? selected[0] : item;
    const id = target.id;
    void target.timestamp;
    const signal = getAbortSignal();
    full = null;
    failure = '';
    if ((selected.length && !singleFavorite) || clipDetails.needsDownload(target)) {
      loading = false;
      return;
    }
    loading = true;
    if (target.contentType === 'image') {
      imageText = [];
      return clipDetails.watchImageText(
        id,
        true,
        (lines) => {
          const active = current?.id;
          imageText = lines;
          failure = '';
          loading = false;
          if (active) index = matches.findIndex((action) => action.id === active);
        },
        (error) => {
          failure = userError(error, 'loadContentFailed');
          loading = false;
        }
      );
    }
    async function load() {
      const result = singleFavorite
        ? await clipDetails.fetchFullClip(id)
        : await clipDetails.forActions(id, signal);
      if (signal.aborted) return;
      if (result) full = result;
      else failure = t.loadContentFailed;
    }
    void load()
      .catch((error) => {
        if (!signal.aborted) failure = userError(error, 'loadContentFailed');
      })
      .finally(() => {
        if (!signal.aborted) loading = false;
      });
  });

  const actions = $derived.by(() => {
    if (loading || failure) return [];
    const available = selected.length
      ? selectionActions(selected, full)
      : listActions(item, full, host, imageText);
    const keepOpen = keepOpenAction();
    if (keepOpen) available.splice(available.length - 1, 0, keepOpen);
    return available;
  });
  const matches = $derived(actions.filter((action) => matchesAction(action, query)));
  const current = $derived(matches[index]);
  $effect(() => {
    if (matches.length && index >= matches.length) select(matches.length - 1);
  });
  const hover = createQuickbarHover(
    () => ({
      displayItems: matches,
      selectedIndex: index,
      showPreview: split,
      menuOpen: false,
      blocked: clipActions.isUsing,
    }),
    select
  );
  onDestroy(hover.cancel);
  let option = $derived.by(() => {
    const saved = current?.options
      ? Number(localStorage.getItem('action-option-' + current.id))
      : 0;
    return current?.options?.[saved] ? saved : 0;
  });
  let table = $state.raw<Content>();
  let image = $state.raw<ImagePreview | null>(null);
  let retry = $state(0);
  const imageInfo = $derived.by(() => {
    if (!image) return '';
    const size = image.width + ' × ' + image.height;
    if (!image.bytes) return size;
    const changed = image.width !== image.originalWidth || image.height !== image.originalHeight;
    return (
      (image.jpeg ? 'JPEG' : 'PNG') +
      ' · ' +
      formatBytes(image.bytes) +
      (changed ? ' · ' + image.originalWidth + ' × ' + image.originalHeight + ' → ' + size : '')
    );
  });
  let result = $state('');
  let errorMessage = $state('');
  let pending = $state(false);
  let request: Promise<void> | undefined;
  const original = $derived(full?.text ?? '');
  const value = $derived(current?.options?.[option] ?? result);
  const inlineResult = $derived(current?.id === 'imageText' ? value : value.slice(0, 512));
  const previewText = $derived(value || original || tag.summary);
  const previewLimit = $derived(current?.id === 'imageText' ? previewText.length : 1048576);
  const code = $derived(looksLikeCode(previewText));
  const primary = $derived(current && takesPaste(current) ? t.paste : t.copy);
  const alternate = $derived(current && takesPaste(current) ? t.copy : t.paste);

  $effect.pre(() => {
    const action = current;
    const signal = getAbortSignal();
    image = null;
    table = undefined;
    result = '';
    errorMessage = '';
    request = undefined;
    pending = !!(action?.preview || action?.imagePreview || action?.tablePreview);
    if (!action?.preview && !action?.imagePreview && !action?.tablePreview) return;
    const selectedOption = option;
    void retry;
    async function loadPreview(action: Action) {
      if (action.tablePreview) {
        const cells = await action.tablePreview();
        if (!signal.aborted)
          table = tableContent(cells, action.layout === 'row' ? cells.length : 1);
        return;
      }
      if (action.imagePreview) {
        const preview = await action.imagePreview(selectedOption);
        const release = () => clipActions.discardImage(preview.token);
        if (signal.aborted) return release();
        signal.addEventListener('abort', release, { once: true });
        image = preview;
        return;
      }
      const text = await action.preview!();
      if (signal.aborted) return;
      if (text === null) errorMessage = t.operationFailed;
      else if (!text && action.id === 'scan') errorMessage = labels.noQr;
      else result = text;
    }
    request = loadPreview(action)
      .catch((error) => {
        if (!signal.aborted) errorMessage = userError(error);
      })
      .finally(() => {
        if (!signal.aborted) pending = false;
      });
  });

  function select(position: number) {
    selectionStore.cancelUse();
    index = position;
  }

  function filter() {
    query = input.value;
    hover.disarm();
    select(0);
    results.scrollTop = 0;
  }

  async function execute(action: Action, mode: PasteMode = 'default') {
    if (
      !action ||
      clipActions.isUsing ||
      store.interactionPending ||
      (mode === 'opposite' && !action.take)
    )
      return;
    const revision = selectionStore.beginUse();
    if (request) await request;
    if (!selectionStore.isCurrentUse(revision) || action !== current || errorMessage) return;
    const output = value;
    if (
      (!action.take && !action.keepOpen) ||
      (selected.length ? selected : [item]).some((clip) => clipDetails.needsDownload(clip))
    )
      close();
    try {
      if (action.imagePreview && !image) return;
      const used = await action.run(mode, output, image ?? undefined);
      if (action.imagePreview && used === false && current === action) retry++;
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  function changeOption(delta: number) {
    if (!current?.options) return;
    selectionStore.cancelUse();
    const count = current.options.length;
    option = (option + delta + count) % count;
    localStorage.setItem('action-option-' + current.id, String(option));
  }

  export function highlighted() {
    return current;
  }

  export function trigger(mode: PasteMode = 'default') {
    if (current) void execute(current, mode);
  }

  export function handleKey(event: KeyboardEvent) {
    if (composing || event.isComposing || event.keyCode === 229) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      close();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (!matches.length) return;
      input.focus({ preventScroll: true });
      hover.disarm();
      select((index + (event.key === 'ArrowUp' ? -1 : 1) + matches.length) % matches.length);
      void tick().then(() => {
        results?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
      });
    } else if (
      (current?.options?.length ?? 0) > 1 &&
      (event.key === 'ArrowLeft' || event.key === 'ArrowRight')
    ) {
      event.preventDefault();
      changeOption(event.key === 'ArrowLeft' ? -1 : 1);
    } else if (event.key === 'Enter' && event.target === input) {
      event.preventDefault();
      if (!event.repeat)
        void execute(current, event.metaKey || event.ctrlKey ? 'opposite' : 'default');
    }
  }
</script>

<svelte:window onpointermove={hover.pointerMove} onpointerdown={hover.pointerDown} />
<header class="qb-header flex flex-none items-center gap-2.5 px-4 py-1.5">
  <ClipTag {tag} backLabel={labels.backToList} {close} />
  <input
    id={SEARCH_INPUT_ID}
    bind:this={input}
    {@attach (el) => el.focus({ preventScroll: true })}
    type="text"
    role="combobox"
    aria-haspopup="grid"
    aria-label={t.moreActions}
    aria-controls="action-results"
    aria-expanded={!!matches.length}
    aria-autocomplete="list"
    aria-activedescendant={current ? 'action-' + current.id : undefined}
    placeholder={t.moreActions}
    class="qb-search h-10 min-w-0 flex-1 text-[14px]"
    oninput={() => {
      if (!composing) filter();
    }}
    oncompositionstart={() => (composing = true)}
    oncompositionend={() => {
      composing = false;
      filter();
    }}
  />
</header>

<div class="qb-body relative grid min-h-0 flex-1" class:split>
  <main class="flex min-w-0 flex-col py-1.5">
    <div
      id="action-results"
      role="grid"
      aria-label={t.moreActions}
      aria-rowcount={matches.length}
      aria-colcount={1}
      aria-busy={loading}
      bind:this={results}
      class="min-h-0 flex-1 overflow-y-auto px-2"
      onscroll={hover.cancel}
    >
      {#if !matches.length}
        <p role="status" class="flex w-full justify-center p-4 text-xs text-muted-foreground">
          {loading ? t.loading : failure || t.noSearchResults}
        </p>
      {/if}
      {#each matches as action, pos (action.id)}
        {@const active = pos === index}
        {@const Icon = icons[action.id] ?? FileText}
        <div
          class="clip-row rounded-lg {active ? 'bg-[var(--qb-selection)]' : ''}"
          role="row"
          aria-selected={active}
          aria-rowindex={pos + 1}
          id={'action-' + action.id}
          data-active={active}
        >
          <div role="gridcell">
            <button
              type="button"
              class="flex min-h-[2.625rem] w-full items-center gap-2.5 px-2.5 py-[0.6875rem] text-left text-[13px] leading-5"
              class:text-destructive={action.id === 'delete'}
              tabindex={active ? 0 : -1}
              onmousedown={(event) => event.preventDefault()}
              onclick={async () => {
                select(pos);
                await tick();
                await execute(action);
              }}
            >
              <span class="flex w-6 shrink-0 justify-center text-muted-foreground">
                <Icon class="h-4 w-4" strokeWidth={1.6} />
              </span>
              <span class="min-w-0 flex-1">
                <span class="block truncate">
                  {#each highlightSegments(action.label, query) as part}{#if part.match}<mark
                        class="qb-mark"
                      >
                        {part.text}
                      </mark>{:else}{part.text}{/if}{/each}
                </span>
                {#if !split && active && action.imagePreview}
                  <span class="block text-xs text-muted-foreground">← {value} →</span>
                  {#if image}
                    <img src={image.url} alt={action.label} class="my-1 max-h-24 object-contain" />
                    <span class="block text-xs text-muted-foreground">{imageInfo}</span>
                  {:else}
                    <span class="block text-xs text-muted-foreground">
                      {errorMessage || t.loading}
                    </span>
                  {/if}
                {:else if !split && active && table}
                  <span class="block max-h-32 overflow-auto"><CellGrid content={table} /></span>
                {:else if !split && active && (pending || errorMessage || value)}
                  <span
                    class="block text-xs text-muted-foreground {code
                      ? 'font-mono'
                      : ''} {action.id === 'imageText'
                      ? 'max-h-32 overflow-auto whitespace-pre-wrap [overflow-wrap:anywhere]'
                      : 'truncate'}"
                  >
                    {pending ? t.loading : errorMessage || inlineResult}
                  </span>
                {/if}
              </span>
              {#if action.shortcut && !action.take}
                <span class="shrink-0 text-xs text-muted-foreground">
                  {shortcutLabel(action.shortcut)}
                </span>
              {/if}
            </button>
          </div>
        </div>
      {/each}
    </div>
  </main>
  {#if split}
    <aside class="qb-preview flex min-w-0 flex-col overflow-hidden">
      {#if current}
        <header
          class="flex min-h-11 items-center justify-between border-b px-4 text-xs text-muted-foreground"
        >
          <span class="truncate">{current.label}</span>
          {#if current.options && current.options.length > 1}
            <span class="inline-flex shrink-0 items-center gap-0.5">
              <button
                type="button"
                class="rounded px-1 text-muted-foreground hover:bg-[var(--qb-hover)] hover:text-foreground"
                aria-label={labels.previousOption}
                title={labels.previousOption + ' · ←'}
                onmousedown={(e) => e.preventDefault()}
                onclick={() => changeOption(-1)}
              >
                ←
              </button>
              <span>
                {current.imagePreview ? value : option + 1 + ' / ' + current.options.length}
              </span>
              <button
                type="button"
                class="rounded px-1 text-muted-foreground hover:bg-[var(--qb-hover)] hover:text-foreground"
                aria-label={labels.nextOption}
                title={labels.nextOption + ' · →'}
                onmousedown={(e) => e.preventDefault()}
                onclick={() => changeOption(1)}
              >
                →
              </button>
            </span>
          {/if}
        </header>
        {#key current}
          <div
            class="min-h-0 flex-1 overflow-auto p-4 text-[13px] leading-relaxed [overflow-wrap:anywhere] select-text"
            aria-busy={pending}
          >
            {#if errorMessage}<p role="status">{errorMessage}</p>
            {:else if pending}<p class="qb-wait">{t.loading}</p>
            {:else if table}<CellGrid content={table} />
            {:else if image}
              <figure class="flex h-full flex-col items-center justify-center gap-3">
                <img
                  src={image.url}
                  alt={current.label}
                  class="min-h-0 max-w-full object-contain"
                />
                <figcaption class="shrink-0 text-center text-xs tabular-nums text-muted-foreground">
                  {imageInfo}
                </figcaption>
              </figure>
            {:else if current.id === 'qr'}<QrCodePreview text={value} />
            {:else if item.contentType === 'image' && !selected.length && !value}<img
                src={item.content}
                alt={t.image}
                class="max-h-full object-contain"
              />
            {:else}
              <pre
                class="m-0 whitespace-pre-wrap {code
                  ? CODE_PREVIEW_CLASS
                  : 'font-sans text-[15px] font-medium'}">{previewText.slice(0, previewLimit)}</pre>
              {#if previewText.length > previewLimit}<p class="mt-2 text-xs text-muted-foreground">
                  {t.previewTruncated}
                </p>{/if}
              {#if current.compareOriginal && original && value && original !== value}
                <p class="mt-6 mb-1 text-[11px] text-muted-foreground">{t.original}</p>
                <pre
                  class="m-0 whitespace-pre-wrap text-muted-foreground {looksLikeCode(original)
                    ? CODE_PREVIEW_CLASS
                    : 'font-sans'}">{original.slice(0, 1048576)}</pre>
              {/if}
            {/if}
          </div>
        {/key}
        <footer class="flex flex-none items-center justify-end border-t px-3 py-2 text-xs">
          {#if current.take}
            <button
              type="button"
              class="mr-auto text-muted-foreground hover:text-foreground"
              title={alternate + ' · ' + shortcutLabel('CommandOrControl+Enter')}
              disabled={pending || !!errorMessage || clipActions.isUsing}
              onmousedown={(e) => e.preventDefault()}
              onclick={() => execute(current, 'opposite')}
            >
              {alternate}
            </button>
          {/if}
          <button
            type="button"
            class="inline-flex min-w-0 h-7 items-center gap-1.5 rounded-md bg-primary px-2.5 font-medium text-primary-foreground disabled:opacity-45"
            disabled={pending || !!errorMessage || clipActions.isUsing}
            onmousedown={(e) => e.preventDefault()}
            onclick={() => execute(current)}
          >
            <span class="truncate">{current.take ? primary : current.label}</span><span
              class="text-[10px] opacity-65"
            >
              {shortcutLabel('Enter')}
            </span>
          </button>
        </footer>
      {/if}
    </aside>
  {/if}
</div>
