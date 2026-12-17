<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Content } from './model';
  let {
    content,
    numbers,
    render,
  }: { content: Content; numbers?: number[]; render?: Snippet<[number]> } = $props();
</script>

<span role="table" class="cells" style:--columns={content.columns} aria-colcount={content.columns}>
  {#each Array(content.cells.length / content.columns) as _, row}
    <span role="row" class="cells-row">
      {#each Array(content.columns) as _, col}
        {@const index = row * content.columns + col}
        {@const cell = content.cells[index]}
        <span
          role="cell"
          data-start={cell.start}
          data-piece={numbers ? index : undefined}
          class:excluded={numbers && !numbers[index]}
          data-number={numbers?.[index] || undefined}
        >
          {#if render}{@render render(index)}{:else}{content.text.slice(cell.start, cell.end)}{/if}
        </span>
      {/each}
    </span>
  {/each}
</span>

<style>
  .cells {
    display: block;
    min-width: calc(var(--columns) * 8rem);
    border-top: 1px solid var(--qb-divider);
    border-left: 1px solid var(--qb-divider);
  }
  .cells-row {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    content-visibility: auto;
    contain-intrinsic-block-size: auto 3rem;
  }
  [role='cell'] {
    position: relative;
    min-height: 3rem;
    padding: 0.8rem 0.7rem;
    border-right: 1px solid var(--qb-divider);
    border-bottom: 1px solid var(--qb-divider);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .cells-row:only-child [role='cell'] {
    content-visibility: auto;
    contain-intrinsic-block-size: auto 3rem;
  }
  [data-piece] {
    padding-right: 2.5rem;
  }
  [data-number] {
    background: var(--mark-bg);
    color: var(--mark-fg);
  }
  .excluded {
    opacity: 0.4;
  }
</style>
