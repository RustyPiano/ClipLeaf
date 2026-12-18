<script lang="ts">
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { i18n } from '$lib/i18n';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { isLinux } from '$lib/utils/platform';
  import type { MenuEntry } from '$lib/actions';
  import ClipMenu from '../ClipMenu.svelte';

  let {
    close,
    button,
    keyboard,
    openSettings,
    openNewPinned,
    changeRecording,
    clearHistory,
    recordingBusy,
  }: {
    close: () => void;
    button: HTMLButtonElement;
    keyboard: boolean;
    openSettings: () => void;
    openNewPinned: () => void;
    changeRecording: (paused: boolean) => void;
    clearHistory: () => void;
    recordingBusy: boolean;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const groups = $derived.by((): MenuEntry[][] => {
    const paused = clipboardStore.capturePaused;
    const main: MenuEntry[] = [{ id: 'newPinned', label: t.newPinnedTitle, run: openNewPinned }];
    if (!isLinux)
      main.push({
        id: 'keepOpen',
        label: labels.keepOpen,
        checked: clipboardStore.keepOpen,
        run: () => clipboardStore.setKeepOpen(!clipboardStore.keepOpen),
      });
    main.push({
      id: paused ? 'resume' : 'pause',
      label: paused ? labels.resume : labels.pause,
      shortcut: 'CommandOrControl+Shift+P',
      disabled: recordingBusy,
      run: () => changeRecording(!paused),
    });
    return [
      main,
      [
        {
          id: 'delete',
          label: t.clearNonPinned,
          disabled: clipActions.isUsing || clipboardStore.isSearchPending,
          run: clearHistory,
        },
      ],
      [{ id: 'shortcuts', label: labels.shortcuts, children: [] }],
      [
        {
          id: 'settings',
          label: t.settings + '…',
          shortcut: 'CommandOrControl+,',
          run: openSettings,
        },
      ],
    ];
  });
  function anchor() {
    const rect = button.getBoundingClientRect();
    return { x: rect.right, y: rect.top - 4, anchor: 'gear', above: true, keyboard };
  }
  let position = $state(anchor());
</script>

<svelte:window onresize={() => (position = anchor())} />
<ClipMenu
  {groups}
  {position}
  {close}
  label={labels.more}
  execute={(action) => action.run('default', '')}
>
  {#snippet shortcuts()}
    <div class="p-2 text-[11px] leading-relaxed text-muted-foreground">
      <div class="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5">
        <span class="font-mono text-foreground/80">
          {shortcutLabel('CommandOrControl+K')}
        </span><span>
          {t.moreActions}
        </span>
        <span class="font-mono text-foreground/80">
          {shortcutLabel('CommandOrControl+P')}
        </span><span>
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
  {/snippet}
</ClipMenu>
