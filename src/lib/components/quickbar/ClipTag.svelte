<script module lang="ts">
  import type { ClipItem } from '$lib/types';
  import { describeClip, fileBasename } from '$lib/utils/clip-items';
  import { i18n } from '$lib/i18n';

  export function clipTag(item: ClipItem, count = 0) {
    const t = i18n.t;
    const clip = describeClip(item, t.emptyContent);
    const summary = count
      ? i18n.format(t.selectedCount, { n: count })
      : item.label ||
        (item.contentType === 'image'
          ? t.image
          : item.contentType === 'files'
            ? fileBasename(clip.paths[0] ?? '')
            : clip.text);
    return { clip, summary };
  }
</script>

<script lang="ts">
  import ClipGlyph from '../ClipGlyph.svelte';
  let {
    tag,
    backLabel,
    close,
  }: { tag: ReturnType<typeof clipTag>; backLabel?: string; close?: () => void } = $props();
  const tagClass =
    'flex h-6 max-w-[45%] items-center gap-1.5 rounded-md bg-[var(--qb-selection)] px-2 text-xs';
</script>

{#snippet content()}
  <span class="shrink-0"><ClipGlyph clip={tag.clip} /></span>
  <span class="truncate">{tag.summary}</span>
{/snippet}

{#if close}
  <button type="button" class={tagClass} aria-label={backLabel} onclick={close}>
    {@render content()}
  </button>
{:else}
  <span class={tagClass}>{@render content()}</span>
{/if}
