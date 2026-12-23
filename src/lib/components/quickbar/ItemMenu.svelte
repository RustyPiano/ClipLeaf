<script lang="ts">
  import { getAbortSignal, onMount, tick } from 'svelte';
  import { selectionActions, actionGroups, runQuickAction, type ActionHost } from '$lib/actions';
  import { ArrowLeft, ChevronRight } from 'lucide-svelte';
  import { actionIcons } from './action-icons';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { matchesAction, type MenuEntry } from '$lib/actions';
  import ActionResult from './ActionResult.svelte';
  import { quickbarAction } from '$lib/utils/quickbar-shortcuts';
  import { prefersReducedMotion } from 'svelte/motion';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { selectionOutput } from '$lib/stores/selection-output.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { growButton } from './grow-button';
  import { userError } from '$lib/utils/user-error';
  import { i18n } from '$lib/i18n';
  import { clipDetails, trackSplitTable } from '$lib/stores/clip-details.svelte';
  import type { ClipItem, ClipDetail, ImageTextLine } from '$lib/types';
  let {
    item,
    selected,
    narrow,
    close: dismiss,
    host,
  }: {
    item: ClipItem;
    selected: ClipItem[];
    narrow: boolean;
    close: () => void;
    host: ActionHost;
  } = $props();
  const t = $derived(i18n.t);
  const target = $derived(selected[0] ?? item);
  const multi = $derived(selected.length > 1);
  let full = $state.raw<ClipDetail | null>(null);
  let imageText = $state.raw<ImageTextLine[]>([]);
  let status = $state('');
  $effect(() => {
    const id = target.id;
    void target.timestamp;
    full = null;
    status = '';
    if (multi) return;
    if (clipDetails.needsDownload(target)) return;
    const signal = getAbortSignal();
    status = t.loading;
    function failed(error: unknown) {
      if (!signal.aborted) status = userError(error, 'loadContentFailed');
    }
    if (target.contentType === 'image') {
      imageText = [];
      return clipDetails.watchImageText(
        id,
        true,
        (lines) => {
          imageText = lines;
          status = '';
        },
        failed
      );
    }
    void clipDetails
      .forActions(id, signal)
      .then((detail) => {
        if (signal.aborted) return;
        full = detail;
        status = detail ? '' : t.loadContentFailed;
      })
      .catch(failed);
  });
  const isTable = trackSplitTable(
    () => (multi ? null : full),
    () => target.hasHtml
  );
  const table = $derived(isTable());
  const groups = $derived(
    multi
      ? selectionActions(selected)
      : actionGroups(target, table == null ? null : full, host, { table: !!table, imageText })
  );
  let input: HTMLInputElement;
  let query = $state('');
  let composing = false;
  let selectedId = $state('');
  let parentId = $state('');
  let preview = $state<ActionResult>();
  const labels = $derived(quickbarLabels[i18n.locale]);
  const parent = $derived(groups.flat().find((entry) => entry.id === parentId));
  const visible = $derived.by((): MenuEntry[][] => {
    if (parent && 'children' in parent) return [parent.children];
    if (!query.trim()) return groups;
    const filtered = groups.flat().flatMap((entry) => {
      if (!('children' in entry)) return matchesAction(entry, query) ? [entry] : [];
      return matchesAction(entry, query)
        ? entry.children
        : entry.children.filter((child) => matchesAction(child, query));
    });
    return filtered.length ? [filtered] : [];
  });
  const options = $derived(visible.flat().filter((entry) => !entry.disabled));
  const active = $derived(options.find((entry) => entry.id === selectedId) ?? options[0]);
  const result = $derived(
    active &&
      !('children' in active) &&
      (active.preview || active.tablePreview || active.imagePreview) &&
      !(
        (active.id === 'paths' || active.tablePreview) &&
        selected.some((clip) => clipDetails.needsDownload(clip))
      )
      ? active
      : null
  );
  const message = $derived(
    table === null ? t.loadContentFailed : table === undefined ? t.loading : status
  );
  const subject = $derived(
    multi
      ? i18n.format(t.selectedCount, { n: selected.length })
      : target.label ||
          (target.contentType === 'text'
            ? target.content
            : target.contentType === 'image'
              ? t.image
              : i18n.format(t.fileCount, { n: target.fileCount }))
  );
  let menu: HTMLDivElement;
  let layer: HTMLDivElement;
  function close() {
    layer.setAttribute('aria-hidden', 'true');
    clearTimeout(hoverTimer);
    dismiss();
  }
  function restore() {
    if (layer.inert || !layer.hasAttribute('aria-hidden')) return;
    layer.removeAttribute('aria-hidden');
    input.value = '';
    composing = false;
    filter();
    input.focus({ preventScroll: true });
  }
  let sliding = $state(false);
  let hoverTimer: ReturnType<typeof setTimeout>;
  let lastX = 0;
  let lastY = 0;
  const position = $derived.by(() => {
    let offset = 0;
    for (const group of visible) {
      for (const entry of group) {
        if (entry === active) return offset;
        offset += 40;
      }
      offset += 13;
    }
    return 0;
  });

  onMount(() => {
    input.focus({ preventScroll: true });
    if (multi) selectionOutput.beforeWarning = close;
    return () => {
      clearTimeout(hoverTimer);
      if (selectionOutput.beforeWarning === close) selectionOutput.beforeWarning = undefined;
    };
  });

  function side(_node: HTMLElement) {
    return {
      duration: prefersReducedMotion.current ? 0 : 180,
      css: (t: number) =>
        `opacity:${Math.min((t * 180) / 130, 1)};translate:${22 * (1 - t) ** 3}px 0`,
    };
  }

  function filter() {
    clearTimeout(hoverTimer);
    query = input.value;
    parentId = selectedId = '';
    sliding = false;
    reveal();
  }

  function reveal() {
    void tick().then(() => {
      menu?.querySelector('[data-active=true]')?.scrollIntoView({ block: 'nearest' });
    });
  }

  function back() {
    selectionStore.cancelUse();
    if (!parentId) return close();
    sliding = false;
    selectedId = parentId;
    parentId = '';
    reveal();
    input.focus();
  }

  function openChildren(entry: MenuEntry) {
    sliding = false;
    parentId = entry.id;
    selectedId = '';
    reveal();
    input.focus();
  }

  function pointer(event: PointerEvent) {
    clearTimeout(hoverTimer);
    const dx = event.clientX - lastX;
    const dy = event.clientY - lastY;
    lastX = event.clientX;
    lastY = event.clientY;
    if (layer.inert || event.buttons || event.pointerType !== 'mouse') return;
    const row = (event.target as Element).closest<HTMLButtonElement>('[role=menuitem]');
    if (!row || !menu.contains(row)) return;
    const entry = options.find((candidate) => 'action-' + candidate.id === row.id);
    if (!entry) return;
    const choose = () => {
      if (!row.matches(':hover') || layer.inert) return;
      sliding = true;
      selectedId = entry.id;
      if ('children' in entry)
        hoverTimer = setTimeout(() => {
          if (row.matches(':hover') && !layer.inert) openChildren(entry);
        }, 320);
    };
    if (dx > 0 && dx >= Math.abs(dy) * 0.3) hoverTimer = setTimeout(choose, 140);
    else choose();
  }

  function activate(entry: MenuEntry, event?: KeyboardEvent) {
    clearTimeout(hoverTimer);
    if ('children' in entry) return openChildren(entry);
    if (entry.disabled || clipActions.isUsing) return;
    if (
      !narrow &&
      (entry.preview || entry.imagePreview || entry.tablePreview) &&
      !(
        selected.some((clip) => clipDetails.needsDownload(clip)) &&
        (entry.id === 'paths' || entry.tablePreview)
      )
    ) {
      selectedId = entry.id;
      sliding = true;
      if (event) preview?.handleKey(event);
      else input.focus();
      return;
    }
    close();
    void runQuickAction(
      entry,
      host,
      full?.text,
      event && quickbarAction(event) === 'oppositeAction' ? 'opposite' : 'default'
    );
  }

  function keydown(event: KeyboardEvent) {
    if (!layer.inert) restore();
    if (
      layer.inert ||
      composing ||
      event.isComposing ||
      event.keyCode === 229 ||
      event.defaultPrevented
    )
      return;
    clearTimeout(hoverTimer);
    const key = event.key;
    const action = quickbarAction(event);
    if (
      action === 'copy' &&
      (input.selectionStart !== input.selectionEnd || window.getSelection()?.toString())
    )
      return;
    if (action === 'copy' && preview && result?.take) return preview.handleKey(event);
    if (action === 'undo' && !query && toastStore.undo()) {
      event.preventDefault();
      return;
    }
    if (
      action === 'copy' ||
      action === 'pin' ||
      action === 'editContent' ||
      action === 'pasteFormat' ||
      (action === 'delete' && !query)
    ) {
      const wanted =
        action === 'editContent'
          ? ['edit', 'annotate']
          : action === 'pasteFormat'
            ? ['literal', 'format']
            : [action];
      const match = groups.flat().find((entry) => !entry.disabled && wanted.includes(entry.id));
      if (match && !('children' in match)) {
        event.preventDefault();
        if (!event.repeat) activate(match);
      } else if (action === 'copy' && multi) {
        event.preventDefault();
        if (!event.repeat) {
          close();
          void clipActions.useSelectedClips(clipboardStore.autoPaste ? 'opposite' : 'default');
        }
      }
      return;
    }
    if (key === 'Escape' || (key === 'Backspace' && !query)) back();
    else if (action === 'moreActions' || (key === 'Tab' && event.target === input)) {
      selectionStore.cancelUse();
      close();
    } else if (key === 'Enter' && event.target === input) {
      if (!event.repeat && active) activate(active, event);
    } else if (
      (key === 'ArrowLeft' || key === 'ArrowRight') &&
      preview &&
      result?.options &&
      (!query || input.selectionStart === input.value.length)
    )
      return preview.handleKey(event);
    else if (!query && key === 'ArrowLeft' && parentId) back();
    else if (!query && key === 'ArrowRight' && active && 'children' in active) openChildren(active);
    else if (
      ['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(key) &&
      options.length &&
      (!query || key.startsWith('Arrow'))
    ) {
      const index = options.indexOf(active);
      const next =
        key === 'Home'
          ? 0
          : key === 'End'
            ? options.length - 1
            : (index + (key === 'ArrowUp' ? -1 : 1) + options.length) % options.length;
      selectedId = options[next].id;
      sliding = !event.repeat;
      reveal();
    } else return;
    event.preventDefault();
  }
</script>

<svelte:window onkeydown={keydown} onpointermove={pointer} />

<div
  bind:this={layer}
  data-actions-menu
  class="qb-body absolute inset-0 z-40 grid"
  class:split={!narrow}
  onoutrostart={() => {
    if (!layer.inert) return;
    layer.setAttribute('aria-hidden', 'true');
    clearTimeout(hoverTimer);
  }}
  onintrostart={restore}
  transition:side
>
  <div class="flex min-h-0 flex-col bg-[var(--qb-surface)]">
    <div class="flex h-[54px] shrink-0 items-center gap-2 px-3 pt-1">
      <button
        type="button"
        class="qb-action"
        aria-label={labels.backToList}
        title={labels.backToList + ' Esc'}
        onclick={back}
      >
        <ArrowLeft size={16} />
      </button>
      <input
        bind:this={input}
        class="qb-search h-full min-w-0 flex-1 text-base"
        autocomplete="off"
        spellcheck="false"
        placeholder={labels.searchActions}
        aria-label={labels.searchActions}
        role="combobox"
        aria-expanded="true"
        aria-haspopup="menu"
        aria-controls="menu-entries"
        aria-activedescendant={active ? 'action-' + active.id : undefined}
        oninput={() => {
          if (!composing) filter();
        }}
        oncompositionstart={() => (composing = true)}
        oncompositionend={() => {
          composing = false;
          filter();
        }}
      />
    </div>
    <div
      class="h-[34px] shrink-0 truncate px-[18px] text-[13px] leading-[34px] text-muted-foreground"
    >
      {parent?.label ?? subject}
    </div>
    <div
      bind:this={menu}
      id="menu-entries"
      class="relative min-h-0 flex-1 overflow-y-auto overscroll-contain px-2 pt-1 pb-2 [scrollbar-width:none]"
      role="menu"
      tabindex="-1"
      aria-label={selected.length ? t.moreActions : t.actions}
      aria-activedescendant={active ? 'action-' + active.id : undefined}
    >
      {#if active}
        <div
          class="indicator"
          class:sliding
          style:transform={`translateY(${position}px)`}
          aria-hidden="true"
        ></div>
      {/if}
      {#each visible as group, i (group[0].id)}
        {#if i}<hr class="mx-3 my-1.5" />{/if}
        {#each group as entry (entry.id)}
          {@const Icon = actionIcons[entry.id]}
          <button
            type="button"
            role="menuitem"
            id={'action-' + entry.id}
            tabindex="-1"
            disabled={entry.disabled}
            title={entry.label}
            aria-label={entry.label}
            data-active={entry === active}
            aria-haspopup={'children' in entry ? 'menu' : undefined}
            class="op"
            class:danger={entry.id === 'delete'}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => activate(entry)}
          >
            {#if Icon}<Icon size={16} class="shrink-0" />{:else}<span
                class="size-4 shrink-0"
                aria-hidden="true"
              ></span>{/if}
            <span class="min-w-0 flex-1 truncate text-left">{entry.label}</span>
            {#if 'children' in entry}<ChevronRight size={16} />{:else if entry.shortcut}<kbd>
                {shortcutLabel(entry.shortcut)}
              </kbd>{/if}
          </button>
        {/each}
      {/each}
      {#if message || !visible.length}<p
          role="status"
          class="p-3 text-center text-sm text-muted-foreground"
        >
          {message || t.noSearchResults}
        </p>{/if}
    </div>
  </div>
  {#if !narrow}
    <aside class="qb-preview flex min-w-0 flex-col overflow-hidden">
      {#if result}
        {#key result.id}
          <ActionResult
            bind:this={preview}
            current={result}
            {query}
            original={full?.text ?? ''}
            {narrow}
            {close}
          />
        {/key}
      {:else if active}
        {@const Icon = actionIcons[active.id]}
        <div
          class="qb-fade-enter flex min-h-0 flex-1 flex-col items-center justify-center gap-3 px-8 text-center"
        >
          {#if Icon}<Icon size={36} class="text-muted-foreground" />{/if}
          <strong class="max-w-full truncate text-base font-semibold">{active.label}</strong>
          <p class="line-clamp-4 text-sm text-muted-foreground [overflow-wrap:anywhere]">
            {subject}
          </p>
        </div>
        <footer class="qb-takebar">
          <button
            type="button"
            class="qb-go ml-auto"
            {@attach growButton}
            onclick={() => activate(active)}
          >
            <span>{active.label}</span><kbd>{shortcutLabel('Enter')}</kbd>
          </button>
        </footer>
      {/if}
    </aside>
  {/if}
</div>

<style>
  .op {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    font-size: 14px;
  }
  .op kbd {
    color: var(--muted-foreground);
    font: 500 12px var(--font-sans);
  }
  .op:disabled {
    opacity: 0.45;
  }
  .indicator {
    position: absolute;
    inset: 4px 8px auto;
    height: 40px;
    border-radius: 10px;
    background: var(--qb-preview-surface);
    box-shadow:
      0 1px 3px rgb(0 0 0 / 0.1),
      0 0 0 1px color-mix(in srgb, var(--foreground) 14%, transparent);
    pointer-events: none;
  }
  :global(.dark) .indicator {
    background: #303034;
  }
  .sliding {
    transition: transform 120ms var(--qb-ease);
  }
  @media (forced-colors: active) {
    .indicator {
      outline: 2px solid Highlight;
    }
  }
  .op.danger {
    color: var(--destructive);
  }
  :global([data-os='win']) :is(.op, .indicator) {
    border-radius: 6px;
  }
</style>
