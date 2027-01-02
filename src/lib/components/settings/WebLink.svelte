<script lang="ts">
  import { ExternalLink } from 'lucide-svelte';
  import { openUrl } from '$lib/utils/website';
  import type { HighlightSetting } from '$lib/types';

  let {
    label,
    url,
    highlight,
    icon = false,
  }: { label: string; url: string; highlight: HighlightSetting; icon?: boolean } = $props();
</script>

<button
  type="button"
  {@attach highlight(label)}
  class="inline-flex min-h-6 items-center gap-1 text-xs text-muted-foreground hover:text-foreground hover:underline"
  onclick={() => openUrl(url)}
>
  {label}
  {#if icon}<ExternalLink class="size-3 shrink-0" aria-hidden="true" />{/if}
</button>
