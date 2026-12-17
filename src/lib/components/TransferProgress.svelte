<script lang="ts">
  import type { RemoteFilesProgress } from '$lib/types';
  import { i18n } from '$lib/i18n';
  import { previewLabels } from '$lib/i18n/preview';
  import { formatBytes } from '$lib/utils/format-bytes';

  let { progress }: { progress: RemoteFilesProgress } = $props();
</script>

<span class="flex min-w-0 flex-1 items-center gap-2 text-xs tabular-nums text-muted-foreground">
  <span class="whitespace-nowrap">
    {formatBytes(progress.received)} / {formatBytes(progress.total)}
  </span>
  <progress
    class="h-1.5 min-w-0 flex-1 accent-primary"
    aria-label={previewLabels[i18n.locale].transfer}
    max={progress.total || 1}
    value={progress.total ? progress.received : undefined}
  ></progress>
</span>
