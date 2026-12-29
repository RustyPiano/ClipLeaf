<script lang="ts">
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { slidingIndicator } from '$lib/components/quickbar/sliding-indicator';
  import CellGrid from '$lib/split/CellGrid.svelte';
  import { tableContent, type Content } from '$lib/split/model';
  import { getAbortSignal, onDestroy, untrack } from 'svelte';
  import { ChevronLeft, FileText } from 'lucide-svelte';
  import { fade } from '$lib/motion';
  import { decodeResult, showResult, type ResultImage } from './result-image';
  import { growButton } from './grow-button';
  import { matchingOption, actionMode, type Action } from '$lib/actions';
  import { CODE_PREVIEW_CLASS } from '$lib/constants';
  import { i18n } from '$lib/i18n';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { clipboardStore as store } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { selectionOutput } from '$lib/stores/selection-output.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import type { ImagePreview } from '$lib/types';
  import { looksLikeCode } from '$lib/utils/clip-items';
  import { formatBytes } from '$lib/utils/format-bytes';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { userError } from '$lib/utils/user-error';
  import QrCodePreview from '../preview/QrCodePreview.svelte';
  import StitchPreview from './StitchPreview.svelte';

  let {
    current,
    original,
    narrow,
    query,
    waitForDetail,
    close,
  }: {
    current: Action;
    original: string;
    narrow: boolean;
    query?: string;
    waitForDetail?: () => Promise<boolean>;
    close: () => void;
  } = $props();
  const t = $derived(i18n.t);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const compress = $derived(current.id === 'compress');
  let ready = $state(false);
  let choices = $state.raw<ImagePreview[]>([]);
  const options = $derived(
    compress
      ? ready
        ? choices.map((choice) => current.options![choice.tier!])
        : []
      : current.stitch
        ? undefined
        : current.options
  );
  const available = $derived(options?.length ?? 0);
  const tabs = $derived(available > 1 && available <= 3 ? options : undefined);
  let preferred = $derived.by(() => {
    const action = untrack(() => current);
    if (action.id === 'compress') return 0;
    const match = matchingOption(action, query ?? '');
    if (match >= 0) return action.optionIds?.[match] ?? match;
    if (action.stitch) return Number(selectionOutput.horizontal);
    return action.options ? Number(localStorage.getItem('action-option-' + action.id)) : 0;
  });
  const option = $derived.by(() => {
    if (compress) return preferred;
    const index = current.optionIds?.indexOf(preferred) ?? preferred;
    return current.options?.[index] ? index : 0;
  });
  const optionId = $derived(current.optionIds?.[option] ?? option);
  let table = $state.raw<Content>();
  let image = $state.raw<ResultImage>();
  const decoded = new Map<ImagePreview, ResultImage>();

  function fileSize(bytes: number) {
    return formatBytes(bytes).replace('.0 ', ' ');
  }

  const imageInfo = $derived.by(() => {
    if (!image) return '';
    const size = image.width + ' × ' + image.height;
    const changed = image.width !== image.originalWidth || image.height !== image.originalHeight;
    const saved = Math.round(100 * (1 - image.bytes / image.originalBytes)) + '%';
    const zh = i18n.locale === 'zh-CN';
    return (
      fileSize(image.originalBytes) +
      ' → ' +
      fileSize(image.bytes) +
      (zh ? '，小了 ' + saved : ', ' + saved + ' smaller') +
      (changed ? (zh ? ' · 尺寸改为 ' : ' · Resized to ') + size : '') +
      (image.hasTransparency ? ' · ' + t.filledWhite : '')
    );
  });
  const source = untrack(() => current.stitch ?? []);
  let stitchItems = $state.raw(source);
  let stitchView = $state<StitchPreview>();
  let stitchError = $state('');
  onDestroy(() => {
    const selected = [...selectionStore.selectedIds];
    if (
      stitchItems !== source &&
      selected.length === source.length &&
      selected.every((id, index) => id === source[index].id)
    )
      selectionStore.reorder(stitchItems.map((item) => item.id));
  });
  let result = $state('');
  let errorMessage = $state('');
  let pending = $state(false);
  const empty = $derived(compress && ready && !image && !errorMessage);
  const disabled = $derived(!ready || !!errorMessage || !!stitchError || clipActions.isUsing);
  let request: Promise<void>;
  let previewSignal: AbortSignal;
  const previewLimit = $derived(current.id === 'imageText' ? result.length : 1048576);
  const code = $derived(looksLikeCode(result));
  const paste = $derived(actionMode(current) === 'paste');
  const primary = $derived(paste ? t.paste : t.copy);
  const alternate = $derived(paste ? t.copy : t.paste);

  async function loadChoices(first: ImagePreview, signal: AbortSignal) {
    if (first.tier === 2) return;
    try {
      const rest = await clipActions.finishCompression(first.token);
      if (!signal.aborted) choices = [first, ...rest];
    } catch (error) {
      if (!signal.aborted) toastStore.add(userError(error), 'error');
    }
  }

  async function display(preview: ImagePreview, signal: AbortSignal, index: number) {
    const next = decoded.get(preview) ?? (await decodeResult(preview, current.label));
    if (signal.aborted || index !== option) return;
    decoded.set(preview, next);
    image = next;
  }

  function waitFor(load: Promise<void>, signal: AbortSignal) {
    errorMessage = '';
    pending = true;
    const next = load
      .catch((error) => {
        if (!signal.aborted && request === next) errorMessage = userError(error);
      })
      .finally(() => {
        if (!signal.aborted && request === next) {
          pending = false;
          ready = true;
        }
      });
    request = next;
  }

  $effect.pre(() => {
    const action = compress ? untrack(() => current) : current;
    const signal = getAbortSignal();
    previewSignal = signal;
    const selectedOption = compress ? 0 : optionId;
    if (compress) {
      image = undefined;
      ready = false;
    }
    async function loadPreview() {
      if (action.stitch) return;
      if (action.tablePreview) {
        const cells = await action.tablePreview();
        if (!signal.aborted) table = tableContent(cells, selectedOption === 1 ? cells.length : 1);
        return;
      }
      if (action.imagePreview) {
        const preview = await action.imagePreview(signal);
        if (!preview || signal.aborted) return;
        void loadChoices(preview, signal);
        await display(preview, signal, selectedOption);
        return;
      }
      const text = await action.preview!(selectedOption);
      if (signal.aborted) return;
      if (!text && action.id === 'scan') errorMessage = labels.noQr;
      else result = text;
    }
    waitFor(loadPreview(), signal);
    return () => {
      if (action.id === 'compress') {
        decoded.clear();
        choices = [];
      }
    };
  });

  export async function take(opposite = false) {
    if (clipActions.isUsing || store.interactionPending || (opposite && !current.take)) return;
    const mode = actionMode(current, opposite);
    const revision = selectionStore.beginUse();
    const chosen = optionId;
    if (waitForDetail && (!(await waitForDetail()) || !selectionStore.isCurrentUse(revision)))
      return;
    let selected;
    do {
      if (chosen !== optionId) return;
      selected = request;
      await selected;
      if (!selectionStore.isCurrentUse(revision) || previewSignal.aborted || errorMessage) return;
    } while (selected !== request);
    if (chosen !== optionId) return;
    const action = current;
    const signal = previewSignal;
    try {
      if (action.imagePreview && !image) return;
      if (compress && choices.length && image?.tier !== choices[option].tier) return;
      const before = clipActions.useCount;
      if (action.stitch) {
        if (!(await stitchView!.take(mode))) return;
      } else await action.run(mode, result, image ?? undefined, chosen);
      if (signal.aborted) return;
      if (
        !action.take ||
        (query !== undefined && store.keepOpen && clipActions.useCount !== before)
      )
        return close();
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  function selectOption(index: number) {
    if (index === option) return;
    selectionStore.cancelUse();
    preferred = current.optionIds?.[index] ?? index;
    if (compress) {
      waitFor(display(choices[index], previewSignal, index), previewSignal);
      return;
    }
    localStorage.setItem('action-option-' + current.id, String(preferred));
  }

  function changeOption(delta: number) {
    if (option + delta >= 0 && option + delta < available) selectOption(option + delta);
  }

  export function handleKey(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229 || event.defaultPrevented) return;
    const sideways = event.key === 'ArrowLeft' || event.key === 'ArrowRight';
    if (sideways && (event.target as HTMLElement).closest('[data-image]')) return;
    if (quickbarAction(event) === 'copy' && current.take && !window.getSelection()?.toString()) {
      event.preventDefault();
      if (!event.repeat) void take(paste);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      close();
    } else if (sideways && (stitchView || available > 1)) {
      event.preventDefault();
      const delta = event.key === 'ArrowLeft' ? -1 : 1;
      if (stitchView) stitchView.cycle(delta);
      else changeOption(delta);
    } else if (event.key === 'Enter' && !(event.target as HTMLElement).closest('button')) {
      event.preventDefault();
      if (!event.repeat) void take(quickbarAction(event) === 'oppositeAction');
    }
  }
</script>

<div
  class="qb-fade-enter relative flex h-full min-w-0 flex-col bg-[var(--qb-preview-surface)] text-foreground"
  data-result={current.id}
  class:compression={compress}
>
  <header
    class="flex min-h-[46px] items-center justify-between text-[13px] text-muted-foreground {compress
      ? 'h-[46px] shrink-0 px-3'
      : tabs
        ? 'shrink-0 flex-wrap gap-y-1 px-3 py-1'
        : 'px-[22px]'}"
  >
    {#if narrow}<button
        type="button"
        class="pressable mr-1 p-1"
        aria-label={labels.backToList}
        onclick={close}
      >
        <ChevronLeft class="h-4 w-4" />
      </button>{/if}
    <span class="mr-auto truncate font-medium">{current.label}</span>
    {#if tabs}
      <div
        in:fade={{ speed: 'fast' }}
        {@attach slidingIndicator}
        class="qb-tabs flex shrink-0 gap-0.5 rounded-lg p-0.5"
        role="group"
        aria-label={current.label}
      >
        {#each tabs as label, index (label)}
          <button
            type="button"
            class="rounded-md px-2 py-1.5 font-medium"
            aria-pressed={index === option}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => selectOption(index)}
          >
            {label}
            {#if compress}<span class="text-xs font-normal tabular-nums text-muted-foreground">
                {fileSize(choices[index].bytes)}
              </span>{/if}
          </button>
        {/each}
      </div>
    {:else if options && available > 1}
      <span class="inline-flex shrink-0 items-center gap-0.5">
        <button
          type="button"
          class="pressable rounded px-1 text-muted-foreground hover:bg-[var(--qb-hover)] hover:text-foreground"
          aria-label={labels.previousOption}
          data-tip={labels.previousOption}
          data-tip-keys="←"
          onmousedown={(e) => e.preventDefault()}
          onclick={() => changeOption(-1)}
        >
          ←
        </button>
        <span>
          {options[option]}
        </span>
        <button
          type="button"
          class="pressable rounded px-1 text-muted-foreground hover:bg-[var(--qb-hover)] hover:text-foreground"
          aria-label={labels.nextOption}
          data-tip={labels.nextOption}
          data-tip-keys="→"
          onmousedown={(e) => e.preventDefault()}
          onclick={() => changeOption(1)}
        >
          →
        </button>
      </span>
    {/if}
  </header>
  {#if current.stitch}
    <StitchPreview
      bind:this={stitchView}
      bind:error={stitchError}
      items={stitchItems}
      options={current.options!}
      horizontal={option === 1}
      minimum={2}
      onDirection={(horizontal) => {
        preferred = Number(horizontal);
        selectionOutput.horizontal = horizontal;
      }}
      onReorder={(ids) =>
        (stitchItems = ids.map((id) => stitchItems.find((item) => item.id === id)!))}
      onRemove={(id) => (stitchItems = stitchItems.filter((item) => item.id !== id))}
    />
  {:else}
    <div
      class="min-h-0 flex-1 overflow-auto overscroll-contain px-[22px] pt-1 pb-5 text-[14px] leading-relaxed [overflow-wrap:anywhere] select-text"
      aria-busy={pending}
    >
      {#if errorMessage}<p role="status">{errorMessage}</p>
      {:else if empty}<p role="status">{t.alreadySmall}</p>
      {:else if !ready}<p class="qb-wait">{t.loading}</p>
      {:else if table}<CellGrid content={table} />
      {:else if image}
        <figure class="flex h-full flex-col items-center justify-center gap-3">
          <div
            class="flex min-h-0 w-full flex-1 items-center justify-center"
            {@attach showResult(image)}
          ></div>
          <figcaption class="shrink-0 text-center text-xs tabular-nums text-muted-foreground">
            {imageInfo}
          </figcaption>
        </figure>
      {:else if current.outputFile}
        <div class="flex h-full flex-col items-center justify-center gap-3">
          <FileText size={54} /><b>{current.outputFile}</b><span
            class="text-sm text-muted-foreground"
          >
            {formatBytes(new TextEncoder().encode(result).length)}
          </span>
        </div>
      {:else if current.id === 'qr'}<QrCodePreview text={result} />
      {:else}
        <pre
          class="m-0 whitespace-pre-wrap {code
            ? CODE_PREVIEW_CLASS
            : 'font-sans text-[15px] leading-[1.7]'}">{result.slice(0, previewLimit)}</pre>
        {#if result.length > previewLimit}<p class="mt-2 text-xs text-muted-foreground">
            {t.previewTruncated}
          </p>{/if}
        {#if current.compareOriginal && original && result && original !== result}
          <p class="mt-6 mb-1 text-[11px] text-muted-foreground">{t.original}</p>
          <pre
            class="m-0 whitespace-pre-wrap text-muted-foreground {looksLikeCode(original)
              ? CODE_PREVIEW_CLASS
              : 'font-sans'}">{original.slice(0, 1048576)}</pre>
        {/if}
      {/if}
    </div>
  {/if}
  <footer class="qb-takebar">
    {#if current.take}
      <button
        type="button"
        class="qb-action mr-auto"
        onmousedown={(event) => event.preventDefault()}
        onclick={close}
      >
        {t.cancel}
      </button>
    {/if}
    {#if !empty}
      {#if current.take}<button
          type="button"
          class="qb-action"
          data-tip={alternate}
          data-tip-keys={quickbarLabel('oppositeAction')}
          {disabled}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => take(true)}
        >
          {alternate}
        </button>{/if}
      <button
        type="button"
        class="qb-go"
        {@attach growButton}
        class:ml-auto={!current.take}
        {disabled}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => take()}
      >
        <span class="truncate">
          {current.take ? clipActions.feedback || primary : labels.done}
        </span><kbd>
          {shortcutLabel('Enter')}
        </kbd>
      </button>{/if}
  </footer>
</div>

<style>
  .compression {
    container-type: inline-size;
  }
  .compression button[aria-pressed] {
    display: flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
  }
  .compression figcaption {
    min-height: 3lh;
  }
  @container (width < 510px) {
    .compression button[aria-pressed] {
      flex-direction: column;
      gap: 0;
      padding: 2px 7px;
      line-height: 16px;
    }
    .compression button[aria-pressed] span {
      font-size: 11px;
      line-height: 14px;
    }
  }
  @container (width < 370px) {
    .compression header {
      height: 74px;
      align-content: start;
      flex-wrap: wrap;
      padding-top: 6px;
    }
    .compression header > span {
      flex: 1 0 80%;
    }
    .compression .qb-tabs {
      margin-inline: auto;
    }
  }
</style>
