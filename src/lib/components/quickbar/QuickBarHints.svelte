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
  const modEnterKey = shortcutLabel('CommandOrControl+Enter');
  const altEnterKey = shortcutLabel('Alt+Enter');
  const moreKey = shortcutLabel('CommandOrControl+K');
  const labels = $derived(quickbarLabels[i18n.locale]);
  const paste = $derived(pasteTarget ? i18n.format(labels.pasteTo, { app: pasteTarget }) : t.paste);
  const guideText = $derived(guide[i18n.locale]);
  const tipText = $derived.by(() => {
    if (activeTip === 'firstUse')
      return clipboardStore.autoPaste ? labels.firstPaste : labels.firstCopy;
    if (activeTip === 'format') return altEnterKey + ' ' + clipActions.alternateFormatLabel;
    if (activeTip === 'qr') return i18n.format(labels.qr, { key: moreKey });
    if (activeTip === 'sequence')
      return i18n.format(labels.sequence, { key: shortcutLabel('CommandOrControl+V') });
    return activeTip ? labels[activeTip] : '';
  });
</script>

<div class="qb-hints min-w-0" class:truncate={!activeTip} aria-live="polite">
  {#if clipActions.isUsing}
    {t.loading}
  {:else if clipboardStore.keepOpen && clipActions.useNotice}
    {clipActions.useNotice}
  {:else if clipActions.form}
    <span class="inline-flex items-center gap-1">
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">{altEnterKey}</kbd>
        {(clipActions.form.mode === 'default') === clipboardStore.autoPaste
          ? t.pasteLiteral
          : t.copyLiteral}
      </span>
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">Esc</kbd>
        {labels.backToList}
      </span>
    </span>
  {:else if inActions}
    <span class="inline-flex items-center gap-1">
      <span class="qb-hint-text"><kbd class="kbd-keycap">↑↓</kbd> {labels.select}</span>
      {#if action}
        <span class="qb-hint-text">
          <kbd class="kbd-keycap">{enterKey}</kbd>
          {action.take ? (takesPaste(action) ? paste : t.copy) : action.label}
        </span>
        {#if action.take}
          <span class="qb-hint-text">
            <kbd class="kbd-keycap">{modEnterKey}</kbd>
            {takesPaste(action) ? t.copy : t.paste}
          </span>
        {/if}
      {/if}
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">Esc</kbd>
        {labels.backToList}
      </span>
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
    <span class="inline-flex items-center gap-1">
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">{labelEditorVisible ? enterKey : modEnterKey}</kbd>
        {t.save}
      </span>
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">Esc</kbd>
        {t.cancel}
      </span>
    </span>
  {:else if clipboardStore.copyHistory}
    <span class="inline-flex items-center gap-1">
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">Esc</kbd>
        {backToList ? labels.backToList : clipboardStore.historyBackLabel}
      </span>
      {#if selectedItem}
        <span class="qb-hint-text">
          <kbd class="kbd-keycap">{enterKey}</kbd>
          {clipboardStore.autoPaste ? paste : t.copy}
        </span>
        <span class="qb-hint-text">
          <kbd class="kbd-keycap">{moreKey}</kbd>
          {t.moreActions}
        </span>
      {/if}
    </span>
  {:else if counts.selected === 1}
    <span class="inline-flex items-center gap-1">
      <span class="qb-hint-text">{i18n.format(t.selectedCount, { n: 1 })}</span>
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">{enterKey}</kbd>
        {clipboardStore.autoPaste ? paste : t.copy}
      </span>
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">{moreKey}</kbd>
        {t.moreActions}
      </span>
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">Esc</kbd>
        {backToList ? labels.backToList : t.cancel}
      </span>
    </span>
  {:else if counts.selected >= 2}
    <span class="inline-flex items-center gap-1">
      <span class="qb-hint-text">{i18n.format(t.selectedCount, { n: counts.selected })}</span>
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">{enterKey}</kbd>
        {stitchLabel ?? (clipboardStore.autoPaste ? t.mergePasteHint : t.mergeCopyHint)}
      </span>
      {#if counts.skippedImages}
        <span class="qb-hint-text">
          · {i18n.format(t.mergeImagesSkipped, { n: counts.skippedImages })}
        </span>
      {/if}
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">{moreKey}</kbd>
        {t.moreActions}
      </span>
      <span class="qb-hint-text">
        <kbd class="kbd-keycap">Esc</kbd>
        {backToList ? labels.backToList : t.cancel}
      </span>
    </span>
  {:else}
    <span class="inline-flex items-center gap-1" class:targeted={!!pasteTarget}>
      {#if clipboardStore.searchQuery || clipboardStore.hasFilter}
        <span class="qb-hint-text"><kbd class="kbd-keycap">↑↓</kbd> {labels.select}</span>
      {/if}
      {#if selectedItem}
        <span class="qb-hint-text" class:targeted-primary={!!pasteTarget}>
          <kbd class="kbd-keycap shrink-0">{enterKey}</kbd>
          <span class:truncate={!!pasteTarget} title={pasteTarget ? paste : undefined}>
            {clipboardStore.autoPaste ? paste : t.copy}
          </span>
        </span>
        {#if template || selectedItem.hasHtml}
          <span class="qb-hint-text">
            <kbd class="kbd-keycap">{altEnterKey}</kbd>
            {template
              ? clipboardStore.autoPaste
                ? t.pasteLiteral
                : t.copyLiteral
              : clipActions.alternateFormatLabel}
          </span>
        {:else}
          <span class="qb-hint-text">
            <kbd class="kbd-keycap">{modEnterKey}</kbd>
            {clipboardStore.autoPaste ? t.copy : t.paste}
          </span>
        {/if}
        <span class="qb-hint-text">
          <kbd class="kbd-keycap">{moreKey}</kbd>
          {t.moreActions}
        </span>
      {/if}
      <span class="qb-hint-text">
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
  .qb-hints > span {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    max-height: 1.375rem;
    overflow: hidden;
  }

  .qb-hint-text {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.125rem 0.25rem;
    color: var(--muted-foreground);
  }

  .targeted {
    max-width: 100%;
  }

  .targeted-primary {
    min-width: 0;
    max-width: 100%;
  }

  .targeted > :not(.targeted-primary) {
    flex: none;
  }

  @media (max-width: 719px) {
    .targeted > :not(.targeted-primary) {
      display: none;
    }
  }
</style>
