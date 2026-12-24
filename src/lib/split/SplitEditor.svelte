<script lang="ts">
  import { fade } from '$lib/motion';
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { slidingIndicator } from '$lib/components/quickbar/sliding-indicator';
  import { onMount, tick } from 'svelte';
  import { Undo2 } from 'lucide-svelte';
  import EditorShell from '$lib/components/quickbar/EditorShell.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import { i18n } from '$lib/i18n';
  import { wordAt } from '$lib/utils/clip-items';
  import { userError } from '$lib/utils/user-error';
  import type { ClipDetail, PasteMode } from '$lib/types';
  import CellGrid from './CellGrid.svelte';
  import { displayParts, pointOffset, textOffset } from './display';
  import { addSelection, splitModes, trimmed, type Content, type Mode, type Span } from './model';

  let { full, hasHtml, close }: { full: ClipDetail; hasHtml: boolean; close: () => void } =
    $props();
  const t = $derived(i18n.t);
  const labels = $derived(
    i18n.locale === 'zh-CN'
      ? {
          cells: '按单元格',
          lines: '按行',
          comma: '按逗号',
          enumeration: '按顿号',
          semicolon: '按分号',
          pipe: '按竖线',
          space: '按空格',
          manual: '划选',
        }
      : {
          cells: 'Cells',
          lines: 'Lines',
          comma: 'Comma',
          enumeration: '、',
          semicolon: 'Semicolon',
          pipe: 'Pipe',
          space: 'Space',
          manual: 'Select',
        }
  );
  let grid = $state<CellGrid>();
  let body = $state<HTMLDivElement>();
  let content = $state.raw<Content>();
  let modes = $state.raw(new Map<Mode, Span[]>());
  let mode = $state<Mode>('manual');
  let manual = $state.raw<Span[]>([]);
  let error = $state('');
  const excluded = new Map<Mode, Set<number>>();
  let revision = $state(0);
  const history: (() => void)[] = [];
  let historySize = $state(0);
  const choices = $derived([...modes.keys()]);
  const spans = $derived(mode === 'manual' ? manual : (modes.get(mode) ?? []));
  let active = $derived(spans.length ? 0 : -1);
  const readerAttributes = $derived({
    role: mode === 'cells' ? ('grid' as const) : ('listbox' as const),
    tabindex: active >= 0 ? 0 : -1,
    'aria-activedescendant': active >= 0 ? 'split-piece-' + active : undefined,
    'aria-rowcount': mode === 'cells' ? spans.length / content!.columns : undefined,
    'aria-colcount': mode === 'cells' ? content!.columns : undefined,
  });
  const parts = $derived(content && mode !== 'cells' ? displayParts(content, spans) : []);
  const numbers = $derived.by(() => {
    void revision;
    const skip = excluded.get(mode);
    let n = 0;
    return spans.map((_, index) => (skip?.has(index) ? 0 : ++n));
  });
  const count = $derived.by(() => {
    const taken = spans.filter((_, index) => numbers[index]);
    const [only] = taken;
    return taken.length === 1 && !content!.text.slice(only.start, only.end).trim()
      ? 0
      : taken.length;
  });
  const primaryLabel = $derived(
    !count
      ? t.splitEmpty
      : count > 10000
        ? t.splitLimit
        : count === 1
          ? undefined
          : i18n.format(t.splitCount, { n: count })
  );

  onMount(() => {
    void clipDetails
      .forSplit(full, hasHtml)
      .then((result) => {
        const options = splitModes(result);
        content = result;
        modes = options.modes;
        mode = options.initial;
      })
      .catch((reason) => (error = userError(reason, 'loadContentFailed')));
  });

  function pushHistory(revert: () => void) {
    history.push(revert);
    historySize = history.length;
  }

  function undo() {
    history.pop()?.();
    historySize = history.length;
  }

  function changeManual(next: Span[]) {
    const previous = manual;
    pushHistory(() => {
      manual = previous;
      mode = 'manual';
    });
    mode = 'manual';
    manual = next;
  }

  function toggle(index: number) {
    if (mode === 'manual') {
      changeManual(manual.filter((_, i) => i !== index));
      return;
    }
    const current = mode;
    const skip = excluded.get(current) ?? new Set<number>();
    excluded.set(current, skip);
    function flip() {
      if (!skip.delete(index)) skip.add(index);
      revision++;
      mode = current;
    }
    pushHistory(flip);
    flip();
  }

  async function revealActive() {
    if (active < 0) return;
    if (grid) {
      const index =
        mode === 'cells'
          ? active
          : parts.findIndex((chunk) => chunk.some((part) => part.index === active));
      if (index >= 0) grid.reveal(index);
    }
    await tick();
    document
      .getElementById('split-piece-' + active)
      ?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }

  function key(event: KeyboardEvent) {
    if (quickbarAction(event) === 'undo') {
      event.preventDefault();
      undo();
    } else if (event.target === body && active >= 0) {
      const columns = mode === 'cells' ? content!.columns : 0;
      let next = active;
      switch (event.key) {
        case ' ':
          if (!event.repeat) toggle(active);
          break;
        case 'ArrowLeft':
          if (!columns || active % columns !== 0) next--;
          break;
        case 'ArrowRight':
          if (!columns || active % columns !== columns - 1) next++;
          break;
        case 'ArrowUp':
          next -= columns || 1;
          break;
        case 'ArrowDown':
          next += columns || 1;
          break;
        default:
          return;
      }
      event.preventDefault();
      if (next >= 0 && next < spans.length) active = next;
      void revealActive();
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault();
      mode =
        choices[
          (choices.indexOf(mode) + (event.key === 'ArrowLeft' ? -1 : 1) + choices.length) %
            choices.length
        ];
    }
  }

  let down: MouseEvent | undefined;
  let firstClick: (() => void) | undefined;
  function begin(event: MouseEvent) {
    if (event.button !== 0 || !body?.contains(event.target as Node)) return;
    down = event;
    if (event.detail === 1) firstClick = undefined;
  }

  function finish(event: MouseEvent) {
    const start = down;
    down = undefined;
    if (!start || !body || !content || clipActions.isUsing) return;
    const selection = window.getSelection();
    const range = selection?.rangeCount ? selection.getRangeAt(0) : null;
    const drag = Math.hypot(event.clientX - start.clientX, event.clientY - start.clientY) >= 3;
    let span: Span | null = null;
    if (drag && range && !range.collapsed) {
      const a = textOffset(body, range.startContainer, range.startOffset);
      const b = textOffset(body, range.endContainer, range.endOffset);
      if (a !== null && b !== null) span = trimmed(content.text, a, b);
    } else if (event.detail === 2) {
      const offset = pointOffset(body, event.clientX, event.clientY);
      if (offset !== null) {
        const word = wordAt(content.text, offset);
        if (word?.isWordLike) span = { start: word.index, end: word.index + word.segment.length };
      }
      if (firstClick && history.at(-1) === firstClick) undo();
    } else if (!drag && start.target instanceof Element) {
      const piece = start.target.closest<HTMLElement>('[data-piece]');
      if (piece) {
        active = Number(piece.dataset.piece);
        toggle(active);
        firstClick = history.at(-1);
      }
    }
    selection?.removeAllRanges();
    if (span) changeManual(addSelection(mode === 'manual' ? manual : [], span));
  }

  function use(pasteMode: PasteMode) {
    if (!content || !count || count > 10000) return;
    const { text } = content;
    const fragments = spans
      .filter((_, i) => numbers[i])
      .map(({ start, end }) => text.slice(start, end));
    if (fragments.length === 1) void clipActions.useDraft(fragments[0], pasteMode);
    else void clipActions.startFragments(fragments);
  }
</script>

<svelte:window onmousedown={begin} onmouseup={finish} />
{#snippet pieces(index: number)}
  {#each parts[index] as part}
    {@const first = part.index !== undefined && part.start === spans[part.index].start}
    <span
      data-start={part.start}
      data-piece={part.index}
      role={first ? 'option' : undefined}
      id={first ? 'split-piece-' + part.index : undefined}
      aria-selected={first ? !!numbers[part.index!] : undefined}
      aria-label={first && content?.columns
        ? content.text.slice(spans[part.index!].start, spans[part.index!].end)
        : undefined}
      class:current={part.index === active}
    >
      <span
        class:marked={part.index !== undefined && !!numbers[part.index]}
        class:excluded={part.index !== undefined && !numbers[part.index]}
      >
        {content!.text.slice(part.start, part.end)}
      </span>{#if part.last && part.index !== undefined && numbers[part.index]}<span
          class="piece-num"
          data-number={numbers[part.index]}
        ></span>{/if}
    </span>
  {/each}
{/snippet}
<EditorShell
  label={t.splitPaste}
  {primaryLabel}
  disabled={!count || count > 10000}
  busy={clipActions.isUsing}
  ready={!!content}
  {error}
  onKey={key}
  onExit={close}
  onUse={use}
>
  {#snippet tools()}
    <div class="flex min-w-0 items-center gap-1.5">
      <div {@attach slidingIndicator} class="qb-tabs flex gap-0.5 rounded-lg p-0.5">
        {#each choices as choice}
          <button
            type="button"
            aria-pressed={mode === choice}
            class="mode-btn rounded-md px-2.5 py-1.5 font-medium"
            onmousedown={(e) => e.preventDefault()}
            onclick={() => (mode = choice)}
          >
            {labels[choice]}
          </button>
        {/each}
      </div>
      {#if historySize > 0}
        <button
          transition:fade
          type="button"
          class="pressable split-undo inline-flex items-center gap-1 rounded-md px-2 py-1.5 text-muted-foreground hover:bg-accent hover:text-foreground"
          data-tip={t.undo}
          data-tip-keys={quickbarLabel('undo')}
          onmousedown={(e) => e.preventDefault()}
          onclick={undo}
        >
          <Undo2 size={14} aria-hidden="true" />
          <span>{t.undo}</span>
        </button>
      {/if}
    </div>
  {/snippet}
  <div
    bind:this={body}
    class="reader h-full cursor-text overflow-auto overscroll-contain select-text"
    {...readerAttributes}
    aria-label={labels[mode]}
    aria-multiselectable="true"
    onfocus={(event) => {
      if (event.currentTarget.matches(':focus-visible')) void revealActive();
    }}
  >
    {#if content?.columns}
      <div class="sheet-wrap" class:single={content.columns === 1}>
        <CellGrid
          bind:this={grid}
          {active}
          {content}
          scroller={body}
          numbers={mode === 'cells' ? numbers : undefined}
          render={mode === 'cells' ? undefined : pieces}
        />
      </div>
    {:else if content}
      <div class="prose" data-start="0">{@render pieces(0)}</div>
    {/if}
  </div>
</EditorShell>

<style>
  .reader {
    background: var(--qb-surface);
    color: var(--foreground);
    overflow-anchor: none;
  }
  .reader:focus-visible {
    outline: none;
  }
  .reader:focus-visible :global(.current) {
    outline: 2px solid var(--primary);
    outline-offset: -2px;
    border-radius: 4px;
  }
  .reader:focus-visible span.current {
    outline-offset: 2px;
  }
  .sheet-wrap {
    min-width: 100%;
    width: max-content;
    box-sizing: border-box;
    padding: 1.25rem 1.5rem;
  }
  .sheet-wrap.single {
    width: 100%;
  }
  .sheet-wrap > :global(.cells) {
    margin-inline: auto;
  }
  .prose {
    margin: auto;
    width: min(82%, 41rem);
    padding: 2.75rem 0;
    font-size: 17px;
    line-height: 2.2;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .prose [data-piece] {
    cursor: pointer;
    transition:
      opacity var(--motion-fast) ease-out,
      background-color var(--motion-fast) ease-out;
  }
  .marked {
    color: var(--mark-fg);
    background: var(--mark-bg);
    box-shadow: 0 0 0 2px var(--mark-bg);
    border-radius: 3px;
  }
  .prose .marked:hover {
    background: color-mix(in srgb, var(--mark-bg) 72%, transparent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--mark-bg) 72%, transparent);
  }
  .excluded {
    opacity: 0.42;
    text-decoration: line-through;
    text-decoration-color: color-mix(in srgb, var(--muted-foreground) 55%, transparent);
  }
  .prose .excluded:hover {
    opacity: 0.85;
    text-decoration: none;
  }
  .piece-num {
    display: inline;
  }
  .piece-num::after {
    content: attr(data-number);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    vertical-align: 1px;
    margin-left: 5px;
    pointer-events: none;
    user-select: none;
    min-width: 17px;
    height: 16px;
    padding-inline: 4px;
    border-radius: 4px;
    font: 500 10px/1 var(--font-sans);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    background: var(--bg-kbd);
    color: var(--muted-foreground);
    border: 0.5px solid var(--border-kbd);
  }
  .prose .piece-num::after {
    min-width: 18px;
    height: 17px;
    font-size: 11px;
  }
  @media (max-width: 620px) {
    .sheet-wrap {
      padding: 0.75rem;
    }
    .prose {
      width: min(88%, 41rem);
      padding: 1.5rem 0;
    }
    .mode-btn {
      padding-inline: 5px;
      font-size: 11px;
    }
    .split-undo {
      padding-inline: 6px;
      font-size: 11px;
    }
  }
</style>
