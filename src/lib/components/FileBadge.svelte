<script lang="ts">
  import { fileBasename } from '$lib/utils/clip-items';
  let { path }: { path: string } = $props();
  const extension = $derived(
    fileBasename(path)
      .match(/\.([^.]*)$/)?.[1]
      .toUpperCase()
      .slice(0, 4) ?? ''
  );
</script>

<span
  aria-hidden="true"
  class="extension"
  class:sheet={['XLSX', 'XLS', 'CSV'].includes(extension)}
  class:pdf={extension === 'PDF'}
>
  {extension}
</span>

<style>
  .extension {
    display: grid;
    flex: none;
    place-items: end center;
    width: 28px;
    height: 36px;
    padding-bottom: 5px;
    border-radius: 4px;
    background: var(--qb-preview-surface);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--foreground) 24%, transparent);
    font-size: 9px;
    line-height: 1;
    font-weight: 600;
  }
  .sheet {
    color: #1c7a45;
  }
  .pdf {
    color: #c0392b;
  }
  :global(.dark) .sheet {
    color: #6fcf97;
  }
  :global(.dark) .pdf {
    color: #ff8a7a;
  }
</style>
