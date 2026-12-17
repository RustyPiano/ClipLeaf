<script lang="ts">
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { guide } from '$lib/i18n/guide';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { i18n } from '$lib/i18n';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { Lightbulb } from 'lucide-svelte';
  import { takesPaste, type Action } from '$lib/actions';
  import type { ClipItem } from '$lib/types';
  import type { Tip } from '$lib/utils/quickbar-tips.svelte';

  let {
    pasteTarget,
    template,
    inActions,
    action,
    activeTip,
    onLearn,
    editing,
    labelEditorVisible,
    selectedItem,
    counts,
    stitchLabel,
    backToList,
  }: {
    pasteTarget: string | null;
    template: boolean;
    inActions: boolean;
    action: Action | undefined;
    activeTip: Tip | null;
    onLearn: (tip: Tip) => void;
    editing: boolean;
    labelEditorVisible: boolean;
    selectedItem: ClipItem | undefined;
    counts: { selected: number; skippedImages: number };
    stitchLabel: string | undefined;
    backToList: boolean;
  } = $props();

  const t = $derived(i18n.t);
  const enterKey = shortcutLabel('Enter');
  const labels = $derived(quickbarLabels[i18n.locale]);
  const paste = $derived(pasteTarget ? i18n.format(labels.pasteTo, { app: pasteTarget }) : t.paste);
  const guideText = $derived(guide[i18n.locale]);
  const tipText = $derived.by(() => {
    if (activeTip === 'firstUse')
      return clipboardStore.autoPaste ? labels.firstPaste : labels.firstCopy;
    if (activeTip === 'format')
      return shortcutLabel('Alt+Enter') + ' ' + clipActions.alternateFormatLabel;
    if (activeTip === 'qr')
      return i18n.format(labels.qr, { key: shortcutLabel('CommandOrControl+K') });
    if (activeTip === 'sequence')
      return i18n.format(labels.sequence, { key: shortcutLabel('CommandOrControl+V') });
    return activeTip ? labels[activeTip] : '';
  });
</script>

<div class="min-w-0" class:truncate={!activeTip} aria-live="polite">
  {#if clipActions.isUsing}
    {t.loading}
  {:else if clipboardStore.keepOpen && clipActions.useNotice}
    {clipActions.useNotice}
  {:else if clipActions.form}
    <span class="inline-flex items-center gap-3">
      <span>
        <kbd class="kbd-keycap">{shortcutLabel('Alt+Enter')}</kbd>
        {(clipActions.form.mode === 'default') === clipboardStore.autoPaste
          ? t.pasteLiteral
          : t.copyLiteral}
      </span>
      <span><kbd class="kbd-keycap">Esc</kbd> {labels.backToList}</span>
    </span>
  {:else if inActions}
    <span class="inline-flex items-center gap-3">
      <span><kbd class="kbd-keycap">↑↓</kbd> {labels.select}</span>
      {#if action}
        <span>
          <kbd class="kbd-keycap">{enterKey}</kbd>
          {action.take ? (takesPaste(action) ? paste : t.copy) : action.label}
        </span>
        {#if action.take}
          <span>
            <kbd class="kbd-keycap">{shortcutLabel('CommandOrControl+Enter')}</kbd>
            {takesPaste(action) ? t.copy : t.paste}
          </span>
        {/if}
      {/if}
      <span><kbd class="kbd-keycap">Esc</kbd> {labels.backToList}</span>
    </span>
  {:else if activeTip}
    {@const tip = activeTip}
    <div class="flex items-center gap-2 text-xs text-foreground">
      <Lightbulb class="h-4 w-4 shrink-0 text-[var(--pin-accent)]" />
      <span>
        {tipText}
        {#if tip === 'sequence' && counts.skippedImages}
          · {i18n.format(t.mergeImagesSkipped, { n: counts.skippedImages })}
        {/if}
      </span>
      <button
        type="button"
        class="shrink-0 rounded px-1.5 py-1 font-medium text-primary hover:bg-accent"
        onmousedown={(event) => event.preventDefault()}
        onclick={() => onLearn(tip)}
      >
        {guideText.gotIt}
      </button>
    </div>
  {:else if editing}
    {#if !labelEditorVisible}<kbd class="kbd-keycap">
        {shortcutLabel('CommandOrControl+Enter')}
      </kbd>{:else}<kbd class="kbd-keycap">{enterKey}</kbd>{/if}
    {t.save} <kbd class="kbd-keycap">Esc</kbd>
    {t.cancel}
  {:else if clipboardStore.copyHistory}
    <span class="inline-flex items-center gap-3">
      <span>
        <kbd class="kbd-keycap">Esc</kbd>
        {backToList ? labels.backToList : clipboardStore.historyBackLabel}
      </span>
      {#if selectedItem}
        <span>
          <kbd class="kbd-keycap">{enterKey}</kbd>
          {clipboardStore.autoPaste ? paste : t.copy}
        </span>
        <span>
          <kbd class="kbd-keycap">{shortcutLabel('CommandOrControl+K')}</kbd>
          {t.moreActions}
        </span>
      {/if}
    </span>
  {:else if counts.selected === 1}
    {i18n.format(t.selectedCount, { n: 1 })} · {enterKey}
    {clipboardStore.autoPaste ? paste : t.copy}
  {:else if counts.selected >= 2}
    {i18n.format(t.selectedCount, { n: counts.selected })}
    · {enterKey}
    {stitchLabel ?? (clipboardStore.autoPaste ? t.mergePasteHint : t.mergeCopyHint)}
    {#if counts.skippedImages}
      · {i18n.format(t.mergeImagesSkipped, { n: counts.skippedImages })}
    {/if}
    · Esc {backToList ? labels.backToList : t.cancel}
  {:else}
    <span class="inline-flex items-center gap-3" class:targeted={!!pasteTarget}>
      {#if clipboardStore.searchQuery || clipboardStore.hasFilter}<span>
          ↑↓ {labels.select}
        </span>{/if}
      {#if selectedItem}
        <span class:truncate={!!pasteTarget} title={pasteTarget ? paste : undefined}>
          <kbd class="kbd-keycap">{enterKey}</kbd>
          {clipboardStore.autoPaste ? paste : t.copy}
        </span>
        {#if template || selectedItem.hasHtml}
          <span>
            <kbd class="kbd-keycap">{shortcutLabel('Alt+Enter')}</kbd>
            {template
              ? clipboardStore.autoPaste
                ? t.pasteLiteral
                : t.copyLiteral
              : clipActions.alternateFormatLabel}
          </span>
        {:else}
          <span>
            <kbd class="kbd-keycap">{shortcutLabel('CommandOrControl+Enter')}</kbd>
            {clipboardStore.autoPaste ? t.copy : t.paste}
          </span>
        {/if}
        {#if !clipboardStore.searchQuery && !clipboardStore.hasFilter}<span>
            <kbd class="kbd-keycap">{shortcutLabel('CommandOrControl+K')}</kbd>
            {t.moreActions}
          </span>{/if}
      {/if}
      <span>
        <kbd class="kbd-keycap">Esc</kbd>
        {backToList
          ? labels.backToList
          : clipboardStore.searchQuery || clipboardStore.hasFilter
            ? labels.clearSearch
            : t.close}
      </span>
    </span>
  {/if}
</div>

<style>
  .targeted {
    max-width: 100%;
  }

  .targeted > span:not(.truncate) {
    flex: none;
  }

  @media (max-width: 719px) {
    .targeted > span:not(.truncate) {
      display: none;
    }
  }
</style>
