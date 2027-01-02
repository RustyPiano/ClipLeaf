<script lang="ts">
  import { getAbortSignal, onMount, tick } from 'svelte';
  import {
    actionMode,
    selectionActions,
    actionGroups,
    runQuickAction,
    type ActionHost,
  } from '$lib/actions';
  import { ArrowLeft, ChevronRight } from 'lucide-svelte';
  import { actionIcons } from './action-icons';
  import { createHighlight } from './highlight';
  import { createPointerAim } from '$lib/utils/pointer-aim';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { matchesAction, type MenuEntry } from '$lib/actions';
  import ActionResult from './ActionResult.svelte';
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { fade, motionDuration } from '$lib/motion';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { selectionOutput } from '$lib/stores/selection-output.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { growButton } from './grow-button';
  import { userError } from '$lib/utils/user-error';
  import { i18n } from '$lib/i18n';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import type { ClipItem, ClipDetail, ImageTextLine } from '$lib/types';
  let {
    item,
    selected,
    narrow,
    showPreview,
    pasteTarget,
    close: dismiss,
    copySelection,
    host,
  }: {
    item: ClipItem;
    selected: ClipItem[];
    narrow: boolean;
    showPreview: boolean;
    pasteTarget: string | null;
    close: () => void;
    copySelection: () => void;
    host: ActionHost;
  } = $props();
  const t = $derived(i18n.t);
  const target = $derived(selected[0] ?? item);
  const multi = $derived(selected.length > 1);
  const subjectKey = $derived(
    JSON.stringify((multi ? selected : [target]).map(({ id, imageVersion }) => [id, imageVersion]))
  );
  let full = $state.raw<ClipDetail | null>(null);
  let imageText = $state.raw<ImageTextLine[]>([]);
  let status = $state('');
  let reading: Promise<void> | undefined;
  let table = $state(false);
  const targetId = $derived(target.id);
  const type = $derived(target.contentType);
  const hasHtml = $derived(target.hasHtml);
  const download = $derived(clipDetails.needsDownload(target));
  $effect.pre(() => {
    void subjectKey;
    full = null;
    imageText = [];
    table = false;
  });
  $effect.pre(() => {
    const id = targetId;
    void clipDetails.revision;
    void subjectKey;
    reading = undefined;
    status = '';
    if (multi || download) return;
    const signal = getAbortSignal();
    status = t.loading;
    function failed(error: unknown) {
      if (!signal.aborted) status = userError(error, 'loadContentFailed');
    }
    if (type === 'image') {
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
    const html = hasHtml;
    const request = clipDetails
      .forActions(id, signal)
      .then(async (detail) => {
        if (signal.aborted) return;
        const split =
          detail?.contentType === 'text' && (html || detail.text.includes('\t'))
            ? await clipDetails.forSplit(detail, html)
            : null;
        if (signal.aborted) return;
        table = !!split?.columns;
        full = detail;
        status = detail ? '' : t.loadContentFailed;
      })
      .catch(failed)
      .finally(() => {
        if (reading === request) reading = undefined;
      });
    reading = request;
  });
  const groups = $derived(
    multi ? selectionActions(selected) : actionGroups(target, full, host, { table, imageText })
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
  const active = $derived(
    selectedId ? options.find((entry) => entry.id === selectedId) : options[0]
  );
  function shortcut(entry: MenuEntry) {
    if (entry.id === 'copy' || entry.id === 'paste') {
      if (active?.id !== 'copy' && active?.id !== 'paste') return;
      return entry === active ? shortcutLabel('Enter') : quickbarLabel('oppositeAction');
    }
    return entry.shortcut && shortcutLabel(entry.shortcut);
  }
  $effect.pre(() => {
    if (!selectedId && active && !status) selectedId = active.id;
  });
  const result = $derived(
    active &&
      !('children' in active) &&
      (active.preview || active.tablePreview || active.imagePreview || active.stitch) &&
      !(
        (active.id === 'paths' || active.tablePreview) &&
        selected.some((clip) => clipDetails.needsDownload(clip))
      )
      ? active
      : null
  );
  const message = $derived(
    selectedId && !active && !status
      ? i18n.locale === 'zh-CN'
        ? '操作已失效，请重新选择'
        : 'Action unavailable. Choose another action.'
      : full && status === t.loading
        ? ''
        : status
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
  let closing = false;

  let hoverTimer: ReturnType<typeof setTimeout>;
  const aim = createPointerAim();

  function hide() {
    closing = true;
    layer.setAttribute('aria-hidden', 'true');
    clearTimeout(hoverTimer);
  }
  function close() {
    hide();
    dismiss();
  }
  function restore() {
    if (layer.inert || !closing) return;
    closing = false;
    layer.removeAttribute('aria-hidden');
    input.value = '';
    composing = false;
    filter();
    input.focus({ preventScroll: true });
  }
  let indicator = $state<HTMLDivElement>()!;
  const highlight = $derived.by(() => {
    void parentId;
    void query;
    return createHighlight();
  });
  $effect(() => {
    void visible;
    if (!active) return;
    const row = menu.querySelector<HTMLElement>('[data-active=true]')!;
    highlight(indicator, active.id, row.offsetTop);
    indicator.style.height = row.offsetHeight + 'px';
  });

  onMount(() => {
    input.focus({ preventScroll: true });
    return () => clearTimeout(hoverTimer);
  });

  const appName = $derived(!multi && active?.id === 'paste' ? pasteTarget : null);
  const appIcon = $derived(appName && appIconStore.get(appName));

  function stay(node: HTMLElement) {
    return { duration: motionDuration(node.inert ? 'fast' : 'base') };
  }

  function side(node: HTMLElement) {
    return {
      ...stay(node),
      css: (t: number) => {
        const x = 22 * (1 - t) ** 3;
        const opacity = node.inert ? Math.max(t * 1.5 - 0.5, 0) : Math.min(t * 1.5, 1);
        return `opacity:${opacity};translate:${x}px 0;clip-path:inset(0 ${x}px 0 0)`;
      },
    };
  }

  function pane(node: HTMLElement) {
    return showPreview ? { duration: 0 } : fade(node, { speed: 'fast' });
  }

  function filter() {
    query = input.value;
    parentId = selectedId = '';
    reveal();
  }

  function reveal() {
    void tick().then(() => {
      const row = menu?.querySelector<HTMLElement>('[data-active=true]');
      if (!row) return;
      const top = row.offsetTop - 4;
      const bottom = row.offsetTop + row.offsetHeight + 4 - menu.clientHeight;
      menu.scrollTop = Math.min(top, Math.max(bottom, menu.scrollTop));
    });
  }

  function back() {
    selectionStore.cancelUse();
    if (!parentId) return close();
    selectedId = parentId;
    parentId = '';
    reveal();
    input.focus();
  }

  function openChildren(entry: MenuEntry) {
    parentId = entry.id;
    selectedId = options[0]?.id ?? '';
    reveal();
    input.focus();
  }

  function hover(entry: MenuEntry, event: PointerEvent & { currentTarget: HTMLElement }) {
    clearTimeout(hoverTimer);
    const { right } = menu.getBoundingClientRect();
    const aiming = aim.reaches(event, event.movementX, event.movementY, right);
    if (layer.inert || entry.disabled || event.buttons || event.pointerType !== 'mouse') return;
    const row = event.currentTarget;
    const choose = () => {
      if (layer.inert || !row.matches(':hover')) return;
      selectedId = entry.id;
    };
    if (aiming && !narrow) hoverTimer = setTimeout(choose, 140);
    else choose();
  }

  async function waitForDetail() {
    while (reading) await reading;
    if (multi && active?.id === 'sort') {
      while (selectionOutput.pending) await selectionOutput.read();
      if (selectionOutput.error) return false;
    }
    await tick();
    return !closing && layer?.isConnected && !layer.inert && !status;
  }

  async function activate(entry: MenuEntry, event?: KeyboardEvent) {
    if ('children' in entry) return openChildren(entry);
    if (entry.disabled || clipActions.isUsing) return;
    if (
      !narrow &&
      (entry.preview || entry.imagePreview || entry.tablePreview || entry.stitch) &&
      !(
        selected.some((clip) => clipDetails.needsDownload(clip)) &&
        (entry.id === 'paths' || entry.tablePreview)
      )
    ) {
      selectedId = entry.id;
      if (event) preview?.handleKey(event);
      else input.focus();
      return;
    }
    const mode = actionMode(entry, !!event && quickbarAction(event) === 'oppositeAction');
    if (full && (reading || status)) {
      const revision = selectionStore.beginUse();
      if (!(await waitForDetail()) || !selectionStore.isCurrentUse(revision)) return;
      const latest = options.find((option) => option.id === entry.id);
      if (!latest || 'children' in latest || (event && active !== latest)) return;
      entry = latest;
    }
    close();
    void runQuickAction(entry, host, full?.text, mode, query);
  }

  function keydown(event: KeyboardEvent) {
    restore();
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
    if (action === 'undo' && !query && clipboardStore.undo()) {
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
          void tick().then(copySelection);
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
      (result?.options?.length ?? 0) > 1 &&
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
      const index = active ? options.indexOf(active) : -1;
      const next =
        key === 'Home' || (index === -1 && key === 'ArrowDown')
          ? 0
          : key === 'End' || index === -1
            ? options.length - 1
            : (index + (key === 'ArrowUp' ? -1 : 1) + options.length) % options.length;
      selectedId = options[next].id;
      reveal();
    } else return;
    event.preventDefault();
  }
</script>

<svelte:window onkeydown={keydown} />

<div
  bind:this={layer}
  data-actions-menu
  class="qb-body pointer-events-auto absolute inset-0 z-40 grid"
  class:split={!narrow}
  onoutrostart={() => layer.inert && hide()}
  onintrostart={restore}
  transition:stay
>
  <div transition:side class="flex min-h-0 flex-col bg-[var(--qb-surface)]">
    <div class="flex h-[54px] shrink-0 items-center gap-2 px-3 pt-1">
      <button
        type="button"
        class="qb-action"
        aria-label={labels.backToList}
        data-tip={labels.backToList}
        data-tip-keys="Esc"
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
      class="relative min-h-0 flex-1 scroll-py-1 overflow-y-auto overscroll-contain px-2 pt-1 pb-2 [scrollbar-width:none]"
      role="menu"
      tabindex="-1"
      aria-label={selected.length ? t.moreActions : t.actions}
      aria-activedescendant={active ? 'action-' + active.id : undefined}
    >
      {#if active}
        <div class="indicator" bind:this={indicator} aria-hidden="true"></div>
      {/if}
      {#each visible as group, i (group[0].id)}
        {#if i}<hr class="mx-3 my-1.5" />{/if}
        {#each group as entry (entry.id)}
          {@const Icon = actionIcons[entry.id]}
          {@const keys = shortcut(entry)}
          <button
            type="button"
            role="menuitem"
            id={'action-' + entry.id}
            tabindex="-1"
            disabled={entry.disabled}
            data-tip={entry.label}
            data-tip-clipped
            aria-label={entry.label}
            data-active={entry === active}
            aria-haspopup={'children' in entry ? 'menu' : undefined}
            class="op"
            class:danger={entry.id === 'delete'}
            onpointermove={(event) => hover(entry, event)}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => activate(entry)}
          >
            {#if Icon}<Icon size={16} class="shrink-0" />{:else}<span
                class="size-4 shrink-0"
                aria-hidden="true"
              ></span>{/if}
            <span class="min-w-0 flex-1 truncate text-left">{entry.label}</span>
            {#if 'children' in entry}<ChevronRight size={16} />{:else if keys}<kbd>
                {keys}
              </kbd>{/if}
          </button>
        {/each}
      {/each}
      {#if message || !visible.length}<p
          role="status"
          class:qb-wait={message === t.loading}
          class="p-3 text-center text-sm text-muted-foreground"
        >
          {message || t.noSearchResults}
        </p>{/if}
    </div>
  </div>
  {#if !narrow}
    <aside
      transition:pane|global
      class="qb-preview flex min-w-0 flex-col overflow-hidden"
      class:through={!result}
      class:in-place={showPreview}
    >
      {#if result}
        {#key result.id + subjectKey}
          <ActionResult
            bind:this={preview}
            current={result}
            {waitForDetail}
            {query}
            original={full?.text ?? ''}
            {narrow}
            {close}
          />
        {/key}
      {:else if active}
        <footer class="qb-takebar mt-auto">
          <button
            type="button"
            class="qb-go ml-auto"
            class:single={!multi}
            {@attach growButton}
            onclick={() => activate(active)}
          >
            {#if appIcon}<img src={appIcon} alt="" width="18" height="18" />{/if}
            <span>{appName ? i18n.format(labels.pasteTo, { app: appName }) : active.label}</span>
            <kbd>{shortcutLabel('Enter')}</kbd>
          </button>
        </footer>
      {/if}
    </aside>
  {/if}
</div>

<style>
  .through {
    background: none;
    box-shadow: -0.5px 0 0 var(--border);
  }
  .single {
    gap: 4px;
    padding-inline: 10px;
  }
  .in-place:global([inert]) {
    visibility: hidden;
  }
  .op {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 32px;
    padding: 0 12px;
    border-radius: 8px;
    font-size: 13.5px;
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
    overflow-anchor: none;
    inset: 0 8px auto;
    border-radius: 8px;
    background: var(--qb-preview-surface);
    box-shadow:
      0 1px 3px rgb(0 0 0 / 0.1),
      0 0 0 1px color-mix(in srgb, var(--foreground) 14%, transparent);
    pointer-events: none;
  }
  :global(.dark) .indicator {
    background: #303034;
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
