<script lang="ts">
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { i18n } from '$lib/i18n';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { keepOpenAction } from '$lib/actions';
  import { Pin, Plus, Trash2 } from 'lucide-svelte';

  let {
    close,
    openNewPinned,
    changeRecording,
    clearHistory,
    recordingBusy,
  }: {
    close: () => void;
    openNewPinned: () => void;
    changeRecording: (paused: boolean) => void;
    clearHistory: () => void;
    recordingBusy: boolean;
  } = $props();

  const keepOpen = $derived(keepOpenAction());
  const t = $derived(i18n.t);
  const labels = $derived(quickbarLabels[i18n.locale]);
</script>

<div
  role="menu"
  class="qb-popover-panel absolute max-h-[calc(100vh-4rem)] overflow-auto bottom-9 right-0 z-30 flex w-64 flex-col gap-1 rounded-xl border border-border bg-card p-2 text-card-foreground shadow-xl"
>
  <button
    type="button"
    role="menuitem"
    class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium text-foreground transition-colors hover:bg-accent"
    onclick={openNewPinned}
  >
    <Plus class="h-3.5 w-3.5 text-primary" />
    {t.newPinnedTitle}
  </button>
  {#if keepOpen}
    <button
      type="button"
      role="menuitem"
      class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium hover:bg-accent"
      onclick={() => {
        close();
        void keepOpen?.run();
      }}
    >
      <Pin class="h-3.5 w-3.5 text-primary" />
      {keepOpen.label}
    </button>
  {/if}
  <button
    type="button"
    role="menuitem"
    class="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-xs font-medium hover:bg-accent"
    disabled={recordingBusy}
    onclick={() => changeRecording(!clipboardStore.capturePaused)}
  >
    {clipboardStore.capturePaused ? labels.resume : labels.pause}
    <span class="text-muted-foreground">{shortcutLabel('CommandOrControl+Shift+P')}</span>
  </button>
  <button
    type="button"
    role="menuitem"
    class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium text-destructive transition-colors hover:bg-destructive/10"
    disabled={clipActions.isUsing || clipboardStore.isSearchPending}
    onclick={clearHistory}
  >
    <Trash2 class="h-3.5 w-3.5" />
    {t.clearNonPinned}
  </button>
  <div
    class="mt-1 border-t border-border px-2 pt-2 text-[11px] leading-relaxed text-muted-foreground"
  >
    <div class="mb-1 text-[10px] font-semibold uppercase tracking-wide text-foreground/70">
      {t.shortcutsTitle}
    </div>
    <div class="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5">
      <span class="font-mono text-foreground/80">{shortcutLabel('CommandOrControl+K')}</span><span>
        {t.moreActions}
      </span>
      <span class="font-mono text-foreground/80">{shortcutLabel('CommandOrControl+P')}</span><span>
        {t.pin} / {t.unpin}
      </span>
      <span class="font-mono text-foreground/80">
        {shortcutLabel('CommandOrControl+1–9')}
      </span><span>{t.slot}</span>
      <span class="font-mono text-foreground/80">
        {shortcutLabel('CommandOrControl+Shift+I')}
      </span><span>{labels.previewShortcut}</span>
      <span class="font-mono text-foreground/80">{shortcutLabel('Alt+Enter')}</span><span>
        {clipActions.alternateFormatLabel}
      </span>
      <span class="font-mono text-foreground/80">
        {shortcutLabel('CommandOrControl+[ / ]')}
      </span><span>
        {t.switchPanel}
      </span>
      {#if !clipboardStore.copyHistory}
        <span class="font-mono text-foreground/80">{shortcutLabel('Shift+↑↓')}</span><span>
          {t.multiSelectHint}
        </span>
        <span class="font-mono text-foreground/80">
          {shortcutLabel('CommandOrControl+Shift+↑↓')}
        </span><span>
          {t.reorder}
        </span>
      {/if}
      <span class="font-mono text-foreground/80">
        {shortcutLabel('CommandOrControl+Backspace')}
      </span><span>{t.delete}</span>
    </div>
  </div>
</div>
