<script lang="ts">
  import type { Snippet } from 'svelte';
  import { CELL_ROW_HEIGHT_REM, columnWidths, numberGutterPx } from './display';
  import type { Content } from './model';

  const OVERSCAN_ROWS = 10;
  const OVERSCAN_COLS = 6;
  const VIRTUAL_ROW_THRESHOLD = 80;
  const VIRTUAL_COL_THRESHOLD = 60;

  let {
    content,
    numbers,
    render,
    scroller,
    active,
  }: {
    content: Content;
    numbers?: number[];
    render?: Snippet<[number]>;
    scroller?: HTMLElement;
    active?: number;
  } = $props();

  let tableEl: HTMLSpanElement | undefined = $state();
  let scrollTop = $state(0);
  let scrollLeft = $state(0);
  let viewportHeight = $state(520);
  let viewportWidth = $state(800);
  let offsetTop = $state(0);
  let offsetLeft = $state(0);
  let rowHeight = $state(CELL_ROW_HEIGHT_REM * 16);

  const colCount = $derived(content.columns);
  const rowCount = $derived(colCount ? content.cells.length / colCount : 0);
  const numbered = $derived(!!numbers);
  const widths = $derived(columnWidths(content, numbered));
  const colOffsets = $derived.by(() => {
    const offsets = new Array<number>(widths.length + 1);
    offsets[0] = 0;
    for (let i = 0; i < widths.length; i++) offsets[i + 1] = offsets[i] + widths[i];
    return offsets;
  });
  const totalWidth = $derived(colOffsets[colCount] ?? 0);
  const gutterPx = $derived(numberGutterPx(content.cells.length));
  const virtualRows = $derived(rowCount > VIRTUAL_ROW_THRESHOLD);
  const virtualCols = $derived(colCount > VIRTUAL_COL_THRESHOLD);

  function colAt(target: number) {
    let lo = 0;
    let hi = colCount;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (colOffsets[mid + 1] <= target) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  }

  const startRow = $derived(
    virtualRows
      ? Math.max(
          0,
          Math.min(
            rowCount - 1,
            Math.floor(Math.max(0, scrollTop - offsetTop) / rowHeight) - OVERSCAN_ROWS
          )
        )
      : 0
  );
  const endRow = $derived(
    virtualRows
      ? Math.min(
          rowCount,
          Math.ceil((Math.max(0, scrollTop - offsetTop) + viewportHeight) / rowHeight) +
            OVERSCAN_ROWS
        )
      : rowCount
  );
  const startCol = $derived(
    virtualCols
      ? Math.max(
          0,
          Math.min(colCount - 1, colAt(Math.max(0, scrollLeft - offsetLeft)) - OVERSCAN_COLS)
        )
      : 0
  );
  const endCol = $derived(
    virtualCols
      ? Math.min(
          colCount,
          colAt(Math.max(0, scrollLeft - offsetLeft) + viewportWidth) + 1 + OVERSCAN_COLS
        )
      : colCount
  );

  const visibleRowCount = $derived(Math.max(0, endRow - startRow));
  const visibleColCount = $derived(Math.max(0, endCol - startCol));
  const templateColumns = $derived(
    colCount === 1
      ? 'minmax(0, 1fr)'
      : widths
          .slice(startCol, endCol)
          .map((w) => w + 'px')
          .join(' ')
  );

  export function reveal(index: number) {
    if (!scroller) return;
    const row = Math.floor(index / colCount);
    const col = index % colCount;
    if (virtualRows && (row < startRow || row >= endRow)) {
      scroller.scrollTop = offsetTop + row * rowHeight;
      scrollTop = scroller.scrollTop;
    }
    if (virtualCols && (col < startCol || col >= endCol)) {
      scroller.scrollLeft = offsetLeft + colOffsets[col];
      scrollLeft = scroller.scrollLeft;
    }
  }

  function findScrollHost(element: HTMLElement) {
    for (let node = element.parentElement; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (/(auto|scroll)/.test(style.overflowY + ' ' + style.overflowX)) return node;
    }
    return null;
  }

  $effect(() => {
    const table = tableEl;
    if (!table || (!virtualRows && !virtualCols)) return;
    const host = scroller ?? findScrollHost(table);
    if (!host) return;
    const syncMetrics = () => {
      const rootSize = parseFloat(getComputedStyle(document.documentElement).fontSize);
      if (rootSize > 0) rowHeight = rootSize * CELL_ROW_HEIGHT_REM;
      if (host.clientHeight) viewportHeight = host.clientHeight;
      if (host.clientWidth) viewportWidth = host.clientWidth;
      const hostRect = host.getBoundingClientRect();
      const tableRect = table.getBoundingClientRect();
      offsetTop = Math.max(0, tableRect.top - hostRect.top + host.scrollTop);
      offsetLeft = Math.max(0, tableRect.left - hostRect.left + host.scrollLeft);
      scrollTop = host.scrollTop;
      scrollLeft = host.scrollLeft;
    };
    const onScroll = () => {
      scrollTop = host.scrollTop;
      scrollLeft = host.scrollLeft;
    };
    syncMetrics();
    const observer = new ResizeObserver(syncMetrics);
    observer.observe(host);
    observer.observe(document.documentElement);
    host.addEventListener('scroll', onScroll, { passive: true });
    return () => {
      observer.disconnect();
      host.removeEventListener('scroll', onScroll);
    };
  });
</script>

<span
  bind:this={tableEl}
  role={numbers || render ? 'presentation' : 'table'}
  class="cells"
  class:single-col={colCount === 1}
  style:--row-height={`${CELL_ROW_HEIGHT_REM}rem`}
  style:--num-gutter={`${gutterPx}px`}
  style:width={`${totalWidth}px`}
  aria-rowcount={numbers || render ? undefined : rowCount}
  aria-colcount={numbers || render ? undefined : colCount}
>
  {#if startRow > 0}
    <span class="spacer" style:height={`${startRow * rowHeight}px`} aria-hidden="true"></span>
  {/if}
  {#each Array(visibleRowCount) as _, rowOffset (startRow + rowOffset)}
    {@const row = startRow + rowOffset}
    <span
      role={render ? 'presentation' : 'row'}
      class="cells-row"
      class:last-row={row === rowCount - 1}
      aria-rowindex={render ? undefined : row + 1}
      style:grid-template-columns={templateColumns}
      style:padding-left={startCol > 0 ? `${colOffsets[startCol]}px` : undefined}
    >
      {#each Array(visibleColCount) as _, colOffset (startCol + colOffset)}
        {@const col = startCol + colOffset}
        {@const index = row * colCount + col}
        {@const cell = content.cells[index]}
        {@const raw = content.text.slice(cell.start, cell.end)}
        <span
          class="cell"
          role={numbers ? 'gridcell' : render ? 'presentation' : 'cell'}
          id={numbers ? 'split-piece-' + index : undefined}
          aria-selected={numbers ? !!numbers[index] : undefined}
          class:current={numbers && active === index}
          aria-colindex={render ? undefined : col + 1}
          data-start={cell.start}
          data-piece={numbers ? index : undefined}
          class:excluded={numbers && !numbers[index]}
          class:last-col={col === colCount - 1}
          data-number={numbers?.[index] || undefined}
          data-tip={raw || undefined}
          data-tip-clipped
        >
          {#if render}{@render render(index)}{:else}{raw}{/if}
        </span>
      {/each}
    </span>
  {/each}
  {#if endRow < rowCount}
    <span class="spacer" style:height={`${(rowCount - endRow) * rowHeight}px`} aria-hidden="true"
    ></span>
  {/if}
</span>

<style>
  .cells {
    display: block;
    box-sizing: content-box;
    border: 1px solid var(--qb-divider);
    border-radius: 8px;
    overflow: hidden;
    background: var(--qb-surface);
    color: var(--foreground);
    font-size: 13px;
  }
  .single-col {
    box-sizing: border-box;
    max-width: 100%;
  }
  .spacer {
    display: block;
  }
  .cells-row {
    display: grid;
    box-sizing: border-box;
    height: var(--row-height);
  }
  .cell {
    position: relative;
    display: block;
    box-sizing: border-box;
    height: var(--row-height);
    line-height: calc(var(--row-height) - 1px);
    padding: 0 0.625rem;
    border-right: 1px solid color-mix(in srgb, var(--foreground) 7%, transparent);
    border-bottom: 1px solid color-mix(in srgb, var(--foreground) 7%, transparent);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cell.last-col {
    border-right: 0;
  }
  .cells-row.last-row .cell {
    border-bottom: 0;
    line-height: var(--row-height);
  }
  .cell[data-piece] {
    padding-right: var(--num-gutter);
    cursor: pointer;
  }
  .cell[data-piece]:not(.excluded):hover {
    background: var(--qb-hover);
  }
  .cell[data-piece][data-number]::after,
  .cell[data-piece].excluded:hover::after {
    position: absolute;
    right: 6px;
    top: 50%;
    transform: translateY(-50%);
    pointer-events: none;
    user-select: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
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
  .cell[data-piece][data-number]::after {
    content: attr(data-number);
  }
  .cell[data-piece][data-number]:hover::after {
    content: '×';
    color: var(--foreground);
    background: color-mix(in srgb, var(--foreground) 9%, transparent);
    border-color: color-mix(in srgb, var(--foreground) 15%, transparent);
  }
  .cell[data-piece].excluded {
    background-color: color-mix(in srgb, var(--foreground) 4.5%, var(--qb-surface));
    background-image: repeating-linear-gradient(
      -45deg,
      transparent 0 5px,
      color-mix(in srgb, var(--foreground) 3%, transparent) 5px 6px
    );
    color: color-mix(in srgb, var(--muted-foreground) 62%, transparent);
    text-decoration: line-through;
    text-decoration-color: color-mix(in srgb, var(--muted-foreground) 48%, transparent);
  }
  :global(.dark) .cell[data-piece].excluded {
    background-color: color-mix(in srgb, var(--foreground) 6.5%, var(--qb-surface));
    background-image: repeating-linear-gradient(
      -45deg,
      transparent 0 5px,
      color-mix(in srgb, var(--foreground) 4%, transparent) 5px 6px
    );
  }
  .cell[data-piece].excluded:hover {
    background-color: var(--qb-surface);
    background-image: none;
    color: var(--foreground);
    text-decoration: none;
  }
  .cell[data-piece].excluded:hover::after {
    content: '+';
    color: var(--foreground);
    background: color-mix(in srgb, var(--foreground) 9%, transparent);
    border-color: color-mix(in srgb, var(--foreground) 15%, transparent);
  }
</style>
