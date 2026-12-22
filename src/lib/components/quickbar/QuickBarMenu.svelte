<script module lang="ts">
  export type FooterMenu = {
    kind: 'gear' | 'phone';
    button: HTMLButtonElement;
    keyboard: boolean;
  };
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import { quickbarLabel, quickbarShortcuts } from '$lib/utils/quickbar-shortcuts';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { i18n } from '$lib/i18n';
  import { isLinux } from '$lib/utils/platform';
  import { phoneLink } from '$lib/stores/phone.svelte';
  import { phoneText } from '$lib/i18n/phone';
  import type { MenuEntry } from '$lib/actions';
  import ClipMenu from '../ClipMenu.svelte';

  let {
    close,
    trigger,
    openSettings,
    openNewPinned,
    changeRecording,
    clearHistory,
    recordingBusy,
  }: {
    close: () => void;
    trigger: FooterMenu;
    openSettings: () => void;
    openNewPinned: () => void;
    changeRecording: (paused: boolean) => void;
    clearHistory: () => void;
    recordingBusy: boolean;
  } = $props();

  const { kind, button, keyboard } = untrack(() => trigger);
  const t = $derived(i18n.t);
  const labels = $derived(quickbarLabels[i18n.locale]);
  const groups = $derived.by((): MenuEntry[][] => {
    const paused = clipboardStore.capturePaused;
    const phone = phoneText[i18n.locale];
    const disconnect = {
      id: 'disconnectPhone',
      label: i18n.format(phone.disconnectPhone, { phone: phoneLink.status.phone ?? '' }),
      run: () => phoneLink.disconnect(),
    };
    if (kind === 'phone') return [[disconnect]];
    const main: MenuEntry[] = [
      { id: 'newPinned', label: t.newPinnedTitle, run: openNewPinned },
      phoneLink.connected
        ? disconnect
        : { id: 'phone', label: phone.connect, run: () => phoneLink.connect() },
    ];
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
      shortcut: quickbarShortcuts.pause[0],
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
          shortcut: quickbarShortcuts.settings[0],
          run: openSettings,
        },
      ],
    ];
  });
  function anchor() {
    const rect = button.getBoundingClientRect();
    return { x: rect.right, y: rect.top - 4, anchor: kind, above: true, keyboard };
  }
  let position = $state(anchor());
</script>

<svelte:window onresize={() => (position = anchor())} />
<ClipMenu
  {groups}
  {position}
  {close}
  label={kind === 'phone' ? phoneText[i18n.locale].section : labels.more}
  execute={(action) => action.run('default', '')}
>
  {#snippet shortcuts()}
    <div class="p-2 text-[11px] leading-relaxed text-muted-foreground">
      <div class="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5">
        <span class="font-mono text-foreground/80">
          {quickbarLabel('moreActions')}
        </span><span>
          {t.moreActions}
        </span>
        <span class="font-mono text-foreground/80">
          {quickbarLabel('pin')}
        </span><span>
          {t.pin} / {t.unpin}
        </span>
        <span class="font-mono text-foreground/80">
          {quickbarLabel('slot')}
        </span><span>{t.slot}</span>
        <span class="font-mono text-foreground/80">
          {quickbarLabel('previewShortcut')}
        </span><span>{labels.previewShortcut}</span>
        <span class="font-mono text-foreground/80">{quickbarLabel('pasteFormat')}</span><span>
          {clipActions.alternateFormatLabel}
        </span>
        <span class="font-mono text-foreground/80">
          {quickbarLabel('switchPanel')}
        </span><span>
          {t.switchPanel}
        </span>
        {#if !clipboardStore.copyHistory}
          <span class="font-mono text-foreground/80">{quickbarLabel('multiSelectHint')}</span><span>
            {t.multiSelectHint}
          </span>
          <span class="font-mono text-foreground/80">
            {quickbarLabel('reorder')}
          </span><span>
            {t.reorder}
          </span>
        {/if}
        <span class="font-mono text-foreground/80">
          {quickbarLabel('delete')}
        </span><span>{t.delete}</span>
      </div>
    </div>
  {/snippet}
</ClipMenu>
