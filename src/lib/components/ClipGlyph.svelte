<script lang="ts">
  import { CodeXml, File, Files, Folder, Image, Link2 } from 'lucide-svelte';
  import type { describeClip } from '$lib/utils/clip-items';

  let { clip, size = 15 }: { clip: ReturnType<typeof describeClip>; size?: number } = $props();
  const glyphs = {
    image: Image,
    files: Files,
    folder: Folder,
    file: File,
    link: Link2,
    code: CodeXml,
  };
</script>

{#if clip.color}
  <span
    class="block h-3.5 w-3.5 rounded-[4px] border border-black/15 dark:border-white/20"
    style:background-color={clip.color.css}
    aria-hidden="true"
  ></span>
{:else if clip.kind === 'text'}
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
    <path
      d="M3 4.5h10M3 8h10M3 11.5h6"
      stroke="currentColor"
      stroke-width="1.35"
      stroke-linecap="round"
    />
  </svg>
{:else}
  {@const Glyph = glyphs[clip.kind]}
  <Glyph {size} strokeWidth={1.5} />
{/if}
