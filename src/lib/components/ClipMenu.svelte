<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { clipboardStore as store } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { userError } from '$lib/utils/user-error';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { isMac } from '$lib/utils/platform';
  import { i18n } from '$lib/i18n';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import type { ClipItem, ClipDetail } from '$lib/types';
  let {
    item,
    x,
    y,
    close,
    preview,
    onEditLabel,
    learn,
  }: {
    item: ClipItem;
    x: number;
    y: number;
    close: () => void;
    preview: (action: 'edit' | 'qr' | 'view') => void;
    onEditLabel: () => void;
    learn: (key: 'clean' | 'join') => void;
  } = $props();
  const t = $derived(i18n.t);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const missing = $derived(clipDetails.fileMissing(item.id));
  let full = $state.raw<ClipDetail | null>(null);
  let menu: HTMLDivElement;
  let height = $state(0);
  let viewportHeight = $state(window.innerHeight);
  const top = $derived(Math.max(6, Math.min(y, viewportHeight - height - 6)));
  onMount(() => {
    menu.querySelector<HTMLButtonElement>('button:enabled')?.focus({ preventScroll: true });
    let active = true;
    if (item.contentType !== 'image')
      void clipDetails.fetchFullClip(item.id).then((value) => {
        if (active) full = value;
      });
    return () => {
      active = false;
    };
  });
  async function copy(text: string) {
    if (await clipActions.copyPlainText(text)) toastStore.add(t.copied, 'success');
  }
  async function copyTransformed(action: 'joinLines' | 'cleanLinks') {
    if (await clipActions.copyToClipboard(item, action))
      learn(action === 'joinLines' ? 'join' : 'clean');
  }
  async function exclude(sourceApp: string) {
    try {
      await invoke('exclude_source', { sourceApp });
      toastStore.add(labels.excluded, 'success');
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }
  function choose(action: () => unknown) {
    if (store.interactionPending || clipActions.isUsing) return;
    close();
    action();
  }
</script>

<svelte:window onresize={() => (viewportHeight = window.innerHeight)} />
{#snippet option(
  label: string,
  action: () => unknown,
  shortcut = '',
  disabled = false,
  danger = false
)}
  <button
    type="button"
    role="menuitem"
    {disabled}
    class="flex items-center w-full gap-4 rounded-md px-2.5 py-1.5 text-xs text-left hover:bg-accent focus-visible:bg-accent disabled:opacity-45"
    class:text-destructive={danger}
    onclick={() => choose(action)}
  >
    <span class="min-w-0 flex-1 truncate">{label}</span>
    {#if shortcut}<span class="text-muted-foreground">{shortcutLabel(shortcut)}</span>{/if}
  </button>
{/snippet}
<div
  role="menu"
  aria-label={t.actions}
  bind:this={menu}
  bind:offsetHeight={height}
  class="qb-popover-panel fixed z-50 w-64 max-w-[95vw] max-h-[94vh] overflow-y-auto rounded-xl border bg-card p-1.5 text-card-foreground shadow-lg"
  style:left={`min(${x}px,100vw - min(16rem,95vw) - 5px)`}
  style:top={`${top}px`}
>
  {@render option(
    store.autoPaste ? t.paste : t.copy,
    () => clipActions.useClip(item),
    'Enter',
    missing
  )}
  {@render option(
    store.autoPaste ? t.copy : t.paste,
    () => clipActions.useClip(item, 'opposite'),
    'CommandOrControl+Enter',
    missing
  )}
  {#if item.hasHtml}
    {@render option(
      clipActions.alternateFormatLabel,
      () => clipActions.useClip(item, 'default', { plain: !clipActions.takesPlainText }),
      'Alt+Enter'
    )}
  {/if}
  {#if item.isLink}
    {@render option(t.openLink, () => clipActions.openClipUrl(item.id))}
    {#if item.contentBytes <= 2000}{@render option(t.showQrCode, () => preview('qr'))}{/if}
  {/if}
  {#if full?.cleanedText}
    {@render option(item.isLink ? t.copyCleanedLinks : t.copyCleanedText, () =>
      copyTransformed('cleanLinks')
    )}
  {/if}
  {#if full?.originalText}
    {@render option(item.isLink ? t.copyOriginalLink : t.copyOriginalText, () =>
      clipActions.copyToClipboard(item, 'original')
    )}
  {/if}
  {#if full?.contentType === 'text' && /\S[ \t]*(?:\r\n|[\r\n\u2028])[ \t]*\S/.test(full.text)}
    {@render option(t.copyJoinedLines, () => copyTransformed('joinLines'))}
  {/if}
  {#if item.contentType === 'image'}
    {@render option(labels.scan, () => clipActions.copyQrContent(item.id))}
  {:else if full?.filePaths.length}
    {@const paths = full.filePaths}
    {#if !full.truncated}
      {@render option(paths.length > 1 ? labels.paths : t.copyPath, () => copy(paths.join('\n')))}
    {/if}
    {#if paths.length === 1}{@render option(
        isMac ? t.revealInFinder : t.revealInFolder,
        () => clipActions.revealInFolder(paths[0]),
        '',
        missing
      )}{/if}
    {#if full.hasPhotos}{@render option(
        t.copyWithoutLocation,
        () => clipActions.copyToClipboard(item, 'withoutLocation'),
        '',
        missing
      )}{/if}
  {/if}
  <hr class="my-1" />
  {@render option(t.fullPreview, () => preview('view'))}
  {#if item.contentType === 'text'}{@render option(
      t.editContent,
      () => preview('edit'),
      '',
      item.contentBytes > 1048576
    )}{/if}
  {@render option(t.editLabel, onEditLabel)}
  {@render option(
    item.isPinned ? t.unpin : t.pin,
    () => store.togglePin(item.id),
    'CommandOrControl+P'
  )}
  {#if item.sourceApp}
    {@const app = item.sourceApp}
    <hr class="my-1" />
    {@render option(i18n.format(t.filterSource, { app }), () => store.setFilter(store.filter, app))}
    {#if isMac && !store.ignoredApps.some((name) => name.toLowerCase() === app.toLowerCase())}
      {@render option(i18n.format(labels.exclude, { app }), () => exclude(app))}
    {/if}
  {/if}
  <hr class="my-1" />
  {@render option(
    t.delete,
    () => store.deleteItem(item.id),
    'CommandOrControl+Backspace',
    false,
    true
  )}
</div>
