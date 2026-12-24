<script lang="ts">
  import {
    AlignLeft,
    AppWindow,
    Archive,
    BookOpen,
    CodeXml,
    Image,
    Music2,
    PenTool,
    Play,
    Presentation,
    Table2,
  } from 'lucide-svelte';
  import { fileBasename } from '$lib/utils/clip-items';
  import { fileType } from '$lib/utils/file-type';

  let { path, directory, next }: { path: string; directory?: boolean; next?: string } = $props();

  const glyphs = {
    pdf: BookOpen,
    video: Play,
    audio: Music2,
    image: Image,
    archive: Archive,
    document: AlignLeft,
    text: AlignLeft,
    sheet: Table2,
    slides: Presentation,
    design: PenTool,
    package: AppWindow,
    code: CodeXml,
    other: undefined,
  };

  const extensionOf = (path: string) => fileBasename(path).match(/\.([^.]*)$/)?.[1] ?? '';
  const extension = $derived(extensionOf(path));
  const type = $derived(fileType(extension));
  const folder = $derived(type === 'other' && (directory ?? !extension));
  const Glyph = $derived(glyphs[type]);
</script>

<svg class="file-badge" viewBox="0 0 34 40" aria-hidden="true">
  {#if folder}
    <path
      class="folder-back"
      d="M1 10a4 4 0 0 1 4-4h7.2a4 4 0 0 1 2.9 1.2l1.7 1.8H29a4 4 0 0 1 4 4v16H1Z"
    />
    <path class="folder" d="M1 14h32v16a4 4 0 0 1-4 4H5a4 4 0 0 1-4-4Z" />
  {:else}
    {#if next !== undefined}
      <path
        class="sheet behind"
        data-type={fileType(extensionOf(next))}
        d="M6 1h15l9 9v25a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4V5a4 4 0 0 1 4-4Z"
      />
    {/if}
    <g data-type={type}>
      <path class="sheet" d="M6 1h15l9 9v25a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4V5a4 4 0 0 1 4-4Z" />
      <path class="fold" d="M21 1v6a3 3 0 0 0 3 3h6Z" />
      {#if Glyph}
        <Glyph size={13} x={9.5} y={extension ? 12.5 : 15} strokeWidth={2.4} />
      {/if}
      {#if extension}
        <text x="16" y={Glyph ? 34.5 : 27} text-anchor="middle">
          {extension.slice(0, 4).toUpperCase()}
        </text>
      {/if}
    </g>
  {/if}
</svg>

<style>
  .file-badge {
    flex: none;
    width: 32px;
    height: 38px;
    overflow: visible;
    color: white;
  }
  .sheet {
    fill: var(--file);
  }
  .behind {
    transform: rotate(9deg);
    transform-origin: 16px 36px;
    opacity: 0.55;
  }
  .fold {
    fill: white;
    opacity: 0.42;
  }
  text {
    fill: white;
    font-size: 8px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .folder-back {
    fill: #4b93cf;
  }
  .folder {
    fill: #6db3e8;
  }
  [data-type] {
    --file: #8a919e;
  }
  [data-type='pdf'] {
    --file: #dc4f47;
  }
  [data-type='video'] {
    --file: #7a62d9;
  }
  [data-type='audio'] {
    --file: #d9548f;
  }
  [data-type='image'] {
    --file: #1f9a98;
  }
  [data-type='archive'] {
    --file: #c08424;
  }
  [data-type='document'] {
    --file: #3d7bd9;
  }
  [data-type='sheet'] {
    --file: #2b955c;
  }
  [data-type='slides'] {
    --file: #dd6f38;
  }
  [data-type='design'] {
    --file: #a94fc4;
  }
  [data-type='code'] {
    --file: #47566c;
  }
  :global(.dark) [data-type='code'] {
    --file: #61728b;
  }
</style>
