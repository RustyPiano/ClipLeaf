<script lang="ts">
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { slidingIndicator } from '$lib/components/quickbar/sliding-indicator';
  import CellGrid from '$lib/split/CellGrid.svelte';
  import { tableContent, type Content } from '$lib/split/model';
  import { getAbortSignal } from 'svelte';
  import { ChevronLeft } from 'lucide-svelte';
  import { takesPaste, type Action } from '$lib/actions';
  import { CODE_PREVIEW_CLASS } from '$lib/constants';
  import { i18n } from '$lib/i18n';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { clipboardStore as store } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import type { ImagePreview, PasteMode } from '$lib/types';
  import { looksLikeCode } from '$lib/utils/clip-items';
  import { formatBytes } from '$lib/utils/format-bytes';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { userError } from '$lib/utils/user-error';
  import QrCodePreview from '../preview/QrCodePreview.svelte';

  let {
    current,
    original,
    narrow,
    close,
  }: { current: Action; original: string; narrow: boolean; close: () => void } = $props();
  const t = $derived(i18n.t);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const tabs = $derived(
    current.options?.length && current.options.length <= 3 ? current.options : undefined
  );
  const available = $derived(current.availableOptions ?? current.options?.length ?? 0);
  let option = $derived.by(() => {
    const saved = current.options ? Number(localStorage.getItem('action-option-' + current.id)) : 0;
    return current.options?.[saved] ? Math.min(saved, available - 1) : 0;
  });
  let table = $state.raw<Content>();
  let image = $state.raw<ImagePreview | null>(null);
  let retry = $state(0);
  const imageInfo = $derived.by(() => {
    if (!image) return '';
    const size = image.width + ' × ' + image.height;
    if (!image.bytes) return size;
    const changed = image.width !== image.originalWidth || image.height !== image.originalHeight;
    const before = formatBytes(image.originalBytes).replace('.0 ', ' ');
    const after = formatBytes(image.bytes).replace('.0 ', ' ');
    return (
      t.originalImage +
      ' ' +
      before +
      (changed ? ' · ' + image.originalWidth + ' × ' + image.originalHeight : '') +
      ' → ' +
      after +
      (changed ? ' · ' + size : '') +
      (image.jpeg && image.hasTransparency ? ' · ' + t.filledWhite : '')
    );
  });
  let result = $state('');
  let errorMessage = $state('');
  let pending = $state(false);
  let request: Promise<void>;
  let previewSignal: AbortSignal;
  const previewLimit = $derived(current.id === 'imageText' ? result.length : 1048576);
  const code = $derived(looksLikeCode(result));
  const primary = $derived(takesPaste(current) ? t.paste : t.copy);
  const alternate = $derived(takesPaste(current) ? t.copy : t.paste);

  $effect.pre(() => {
    const action = current;
    const signal = getAbortSignal();
    image = null;
    table = undefined;
    result = '';
    errorMessage = '';
    previewSignal = signal;
    pending = true;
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

  async function execute(action: Action, mode: PasteMode = 'default') {
    if (clipActions.isUsing || store.interactionPending || (mode === 'opposite' && !action.take))
      return;
    const revision = selectionStore.beginUse();
    const signal = previewSignal;
    await request;
    if (
      signal.aborted ||
      !selectionStore.isCurrentUse(revision) ||
      action !== current ||
      errorMessage
    )
      return;
    try {
      if (action.imagePreview && !image) return;
      const used = await action.run(mode, result, image ?? undefined);
      if (!action.take) return close();
      if (!signal.aborted && action.imagePreview && used === false) retry++;
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  function selectOption(index: number) {
    if (index === option) return;
    selectionStore.cancelUse();
    option = index;
    localStorage.setItem('action-option-' + current.id, String(option));
  }

  function changeOption(delta: number) {
    selectOption((option + delta + available) % available);
  }

  export function handleKey(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      close();
    } else if (
      (current.options?.length ?? 0) > 1 &&
      (event.key === 'ArrowLeft' || event.key === 'ArrowRight')
    ) {
      event.preventDefault();
      changeOption(event.key === 'ArrowLeft' ? -1 : 1);
    } else if (event.key === 'Enter' && !(event.target as HTMLElement).closest('button')) {
      event.preventDefault();
      if (!event.repeat)
        void execute(current, quickbarAction(event) === 'oppositeAction' ? 'opposite' : 'default');
    }
  }
</script>

<div class="qb-fade-enter flex h-full min-w-0 flex-col text-foreground" data-result={current.id}>
  <header
    class="flex min-h-11 items-center justify-between border-b text-xs text-muted-foreground {tabs
      ? 'shrink-0 flex-wrap gap-y-1 px-3 py-1'
      : 'px-4'}"
  >
    {#if narrow}<button
        type="button"
        class="mr-1 p-1"
        aria-label={labels.backToList}
        onclick={close}
      >
        <ChevronLeft class="h-4 w-4" />
      </button>{/if}
    <span class="mr-auto truncate font-medium">{current.label}</span>
    {#if tabs}
      <div
        {@attach slidingIndicator}
        class="qb-tabs flex shrink-0 gap-0.5 rounded-lg p-0.5"
        role="group"
        aria-label={current.label}
      >
        {#each tabs as label, index}
          <button
            type="button"
            class="rounded-md px-2 py-1.5 font-medium disabled:pointer-events-none disabled:opacity-40"
            aria-pressed={index === option}
            disabled={index >= available}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => selectOption(index)}
          >
            {label}
          </button>
        {/each}
      </div>
    {:else if current.options && current.options.length > 1}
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
          {current.options[option]}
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
  <div
    class="min-h-0 flex-1 overflow-auto overscroll-contain p-4 text-[13px] leading-relaxed [overflow-wrap:anywhere] select-text"
    aria-busy={pending}
  >
    {#if errorMessage}<p role="status">{errorMessage}</p>
    {:else if pending}<p class="qb-wait">{t.loading}</p>
    {:else if table}<CellGrid content={table} />
    {:else if image}
      <figure class="flex h-full flex-col items-center justify-center gap-3">
        <img src={image.url} alt={current.label} class="min-h-0 max-w-full object-contain" />
        <figcaption class="shrink-0 text-center text-xs tabular-nums text-muted-foreground">
          {imageInfo}
        </figcaption>
      </figure>
    {:else if current.id === 'qr'}<QrCodePreview text={result} />
    {:else}
      <pre
        class="m-0 whitespace-pre-wrap {code
          ? CODE_PREVIEW_CLASS
          : 'font-sans text-[15px] font-medium'}">{result.slice(0, previewLimit)}</pre>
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
  <footer class="flex flex-none items-center justify-end gap-3 border-t px-3 py-2 text-xs">
    {#if current.take}
      <button
        type="button"
        class="mr-auto text-muted-foreground hover:text-foreground"
        onmousedown={(event) => event.preventDefault()}
        onclick={close}
      >
        {t.cancel}
      </button>
      <button
        type="button"
        class="text-muted-foreground hover:text-foreground"
        title={alternate + ' · ' + quickbarLabel('oppositeAction')}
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
      <span class="truncate">{current.take ? primary : labels.done}</span><span
        class="text-[10px] opacity-65"
      >
        {shortcutLabel('Enter')}
      </span>
    </button>
  </footer>
</div>
