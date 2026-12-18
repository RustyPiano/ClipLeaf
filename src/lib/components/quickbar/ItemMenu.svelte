<script lang="ts">
  import { getAbortSignal } from 'svelte';
  import { selectionActions, actionGroups, runQuickAction, type ActionHost } from '$lib/actions';
  import ClipMenu from '../ClipMenu.svelte';
  import { canBeTemplate } from '$lib/utils/template';
  import { userError } from '$lib/utils/user-error';
  import { i18n } from '$lib/i18n';
  import { clipDetails, trackSplitTable } from '$lib/stores/clip-details.svelte';
  import type { ClipItem, ClipDetail, ImageTextLine } from '$lib/types';
  let {
    item,
    selected,
    position,
    close,
    host,
  }: {
    item: ClipItem;
    selected: ClipItem[];
    position: { x: number; y: number; anchor?: string; search?: boolean };
    close: () => void;
    host: ActionHost;
  } = $props();
  const t = $derived(i18n.t);
  let full = $state.raw<ClipDetail | null>(null);
  let imageText = $state.raw<ImageTextLine[]>([]);
  let status = $state('');
  $effect(() => {
    const target = selected[0] ?? item;
    const id = target.id;
    void target.timestamp;
    full = null;
    status = '';
    if (selected.length && (selected.length > 1 || !canBeTemplate(target))) return;
    if (clipDetails.needsDownload(target)) return;
    const signal = getAbortSignal();
    status = t.loading;
    function failed(error: unknown) {
      if (!signal.aborted) status = userError(error, 'loadContentFailed');
    }
    if (target.contentType === 'image') {
      imageText = [];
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
    void (selected.length ? clipDetails.fetchFullClip(id) : clipDetails.forActions(id, signal))
      .then((detail) => {
        if (signal.aborted) return;
        full = detail;
        status = detail ? '' : t.loadContentFailed;
      })
      .catch(failed);
  });
  const isTable = trackSplitTable(
    () => (selected.length ? null : full),
    () => item.hasHtml
  );
  const table = $derived(isTable());
  const groups = $derived(
    selected.length
      ? selectionActions(selected, full)
      : actionGroups(item, table == null ? null : full, host, { table: !!table, imageText })
  );
</script>

<ClipMenu
  {position}
  {groups}
  status={table === null ? t.loadContentFailed : table === undefined ? t.loading : status}
  label={selected.length ? t.moreActions : t.actions}
  {close}
  execute={(action) => runQuickAction(action, host, full?.text)}
/>
