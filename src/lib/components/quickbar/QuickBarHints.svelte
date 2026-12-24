<script lang="ts">
  import { quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { guide } from '$lib/i18n/guide';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { i18n } from '$lib/i18n';
  import Swap from '$lib/components/ui/Swap.svelte';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { Lightbulb } from 'lucide-svelte';
  import type { ClipItem } from '$lib/types';
  import type { Tip } from '$lib/utils/quickbar-tips.svelte';

  let {
    holding,
    cyclingLabel,
    pasteTarget,
    activeTip,
    onLearn,
    editing,
    labelEditorVisible,
    selectedItem,
    counts,
    primaryLabel,
    backToList,
  }: {
    holding: boolean;
    cyclingLabel: string | null;
    pasteTarget: string | null;
    activeTip: Tip | null;
    onLearn: (tip: Tip) => void;
    editing: boolean;
    labelEditorVisible: boolean;
    selectedItem: ClipItem | undefined;
    counts: { selected: number; skippedImages: number; skippedFiles: number };
    primaryLabel: string;
    backToList: boolean;
  } = $props();

  const t = $derived(i18n.t);
  const skipped = $derived.by(() => {
    const images = counts.skippedImages;
    const files = counts.skippedFiles;
    if (!files) return images ? i18n.format(t.mergeImagesSkipped, { n: images }) : '';
    if (i18n.locale === 'zh-CN')
      return '合并时跳过 ' + (images ? images + ' 张图片和 ' : '') + files + ' 个文件';
    const pictures = images === 1 ? '1 image' : images + ' images';
    const documents = files === 1 ? '1 file' : files + ' files';
    return 'Merge skips ' + (images ? pictures + ' and ' : '') + documents;
  });
  const enterKey = shortcutLabel('Enter');
  const modEnterKey = quickbarLabel('oppositeAction');
  const altEnterKey = quickbarLabel('pasteFormat');
  const moreKey = quickbarLabel('moreActions');
  const labels = $derived(quickbarLabels[i18n.locale]);
  const paste = $derived(pasteTarget ? i18n.format(labels.pasteTo, { app: pasteTarget }) : t.paste);
  const guideText = $derived(guide[i18n.locale]);
  const tipText = $derived.by(() => {
    if (activeTip === 'firstUse')
      return clipboardStore.autoPaste ? labels.firstPaste : labels.firstCopy;
    return activeTip ? labels[activeTip] : '';
  });
</script>

<div class="qb-hints min-w-0" aria-live="polite">
  <Swap value={activeTip}>
    <div class={['min-w-0', !activeTip && 'truncate']}>
      {#if clipActions.isUsing}
        {t.loading}
      {:else if clipboardStore.keepOpen && clipActions.useNotice}
        {clipActions.useNotice}
      {:else if clipboardStore.keepOpen && clipActions.feedback}
        {clipActions.feedback}
      {:else if holding}
        {cyclingLabel ?? (i18n.locale === 'zh-CN' ? '↑↓ 切换记录' : '↑↓ Select an item')}
      {:else if activeTip}
        {@const tip = activeTip}
        <div class="flex items-center gap-2 text-xs text-foreground">
          <Lightbulb class="h-4 w-4 shrink-0 text-[var(--pin-accent)]" />
          <span>
            {tipText}
            {#if tip === 'sequence' && skipped}
              · {skipped}
            {/if}
          </span>
          <button
            type="button"
            class="pressable shrink-0 rounded px-1.5 py-1 font-medium text-primary hover:bg-accent"
            onmousedown={(event) => event.preventDefault()}
            onclick={() => onLearn(tip)}
          >
            {guideText.gotIt}
          </button>
        </div>
      {:else if editing}
        <span class="inline-flex items-center gap-1">
          <span class="qb-hint-text">
            <kbd class="kbd-keycap">{labelEditorVisible ? enterKey : quickbarLabel('save')}</kbd>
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
          {#if !skipped}
            <span class="qb-hint-text">{i18n.format(t.selectedCount, { n: counts.selected })}</span>
          {/if}
          <span class="qb-hint-text">
            <kbd class="kbd-keycap">{enterKey}</kbd>
            {primaryLabel}
          </span>
          {#if skipped}
            <span class="qb-hint-text">
              · {skipped}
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
              <span
                class:truncate={!!pasteTarget}
                data-tip={pasteTarget ? paste : undefined}
                data-tip-clipped
              >
                {clipboardStore.autoPaste ? paste : t.copy}
              </span>
            </span>
            {#if selectedItem.hasHtml}
              <span class="qb-hint-text">
                <kbd class="kbd-keycap">{altEnterKey}</kbd>
                {clipActions.alternateFormatLabel}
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
  </Swap>
</div>

<style>
  .qb-hints .inline-flex {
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
