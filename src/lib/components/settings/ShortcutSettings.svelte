<script module lang="ts">
  import { i18n } from '$lib/i18n';
  import { settingsText } from '$lib/i18n/settings';
  import { quickbarAction, quickbarLabel, quickbarShortcuts } from '$lib/utils/quickbar-shortcuts';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  let shortcutTask = Promise.resolve();
  export const windowKeys = Object.keys(quickbarShortcuts) as (keyof typeof quickbarShortcuts)[];
  export function actionLabel(action: keyof typeof quickbarShortcuts) {
    if (action === 'pause' || action === 'previewShortcut')
      return quickbarLabels[i18n.locale][action];
    if (action === 'switchPanel') return settingsText[i18n.locale].switchPanel;
    return i18n.t[action];
  }
</script>

<script lang="ts">
  import { expand, fade } from '$lib/motion';
  import SwapLabel from '$lib/components/ui/SwapLabel.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import { onDestroy } from 'svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { isMac, isWindows } from '$lib/utils/platform';
  import { X } from 'lucide-svelte';
  import { formatShortcut, formatShortcutKey } from '$lib/utils/shortcut';
  import type { SettingsControls } from '$lib/types';

  let { settings, save, highlight }: SettingsControls = $props();

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);

  const shortcutFields = ['globalShortcut', 'pinnedShortcut', 'previousShortcut'] as const;
  type ShortcutField = (typeof shortcutFields)[number];

  type Recording = { field: ShortcutField; ready: boolean; finish: (key?: string) => void };
  let recording = $state.raw<Recording | null>(null);
  let recordedKeys = $state<string[]>([]);
  let needsModifier = $state(false);

  const holdKeys = $derived(
    settings.globalShortcut
      .split('+')
      .slice(0, -1)
      .filter((key) => key !== 'Shift')
      .map(formatShortcutKey)
  );
  export function isRecording() {
    return !!recording;
  }

  export function startRecording(field: ShortcutField) {
    if (recording) return;
    document.getElementById(field + '-record')?.focus();
    let finish!: Recording['finish'];
    const result = new Promise<string | undefined>((resolve) => {
      finish = resolve;
    });
    const session = { field, ready: false, finish };
    recording = session;
    recordedKeys = [];
    needsModifier = false;
    shortcutTask = shortcutTask
      .then(async () => {
        if (recording !== session) return;
        try {
          await invoke('disable_global_shortcut');
          if (recording === session) recording = { ...session, ready: true };
          const value = await result;
          if (value) await save({ [field]: value });
        } finally {
          await invoke('enable_global_shortcut');
        }
      })
      .catch((error) => {
        toastStore.add(userError(error), 'error');
        if (recording === session) stopRecording();
      });
  }

  function modifierKeys(event: KeyboardEvent) {
    const keys: string[] = [];
    if (event.metaKey) keys.push(isMac ? 'CommandOrControl' : 'Super');
    if (event.ctrlKey) keys.push(isMac ? 'Control' : 'CommandOrControl');
    if (event.shiftKey) keys.push('Shift');
    if (event.altKey) keys.push('Alt');
    return keys;
  }

  function stopRecording(value?: string) {
    if (!recording) return;
    recording.finish(value);
    recording = null;
    recordedKeys = [];
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (!recording || event.isComposing || event.keyCode === 229) return;

    event.preventDefault();
    event.stopPropagation();

    if (event.key === 'Escape') {
      stopRecording();
      return;
    }
    if (!recording.ready) return;

    if (['Meta', 'Control', 'Shift', 'Alt', 'AltGraph'].includes(event.key)) {
      needsModifier = false;
      recordedKeys = modifierKeys(event).map(formatShortcutKey);
      return;
    }
    if (!event.code || event.repeat) return;
    if (
      !event.metaKey &&
      !event.ctrlKey &&
      !event.altKey &&
      !/^F([1-9]|1\d|2[0-4])$/.test(event.code)
    ) {
      needsModifier = true;
      return;
    }
    const conflict = quickbarAction(event);
    if (conflict) {
      const action = actionLabel(conflict);
      toastStore.add(i18n.format(t.quickbarConflict, { action }), 'error');
      stopRecording();
      return;
    }
    const keys = modifierKeys(event);
    keys.push(event.code.replace(/^(?:Key|Digit)([A-Z0-9])$/, '$1'));
    stopRecording(keys.join('+'));
  }

  onDestroy(stopRecording);
</script>

<svelte:window
  onkeydown={handleKeyDown}
  onkeyup={(event) => {
    if (recording?.ready) recordedKeys = modifierKeys(event).map(formatShortcutKey);
  }}
  onblur={() => {
    stopRecording();
  }}
/>

<section class="space-y-2">
  <div class="settings-rows divide-y divide-border">
    {#each shortcutFields as field (field)}
      {@const value = settings[field]}
      {@const active = recording?.field === field}
      {@const clearable = !active && field !== 'globalShortcut' && !!value}
      {@const label = field === 'globalShortcut' ? t.openClipLeaf : t[field]}
      <div
        {@attach highlight(label)}
        class="space-y-2.5"
        role="group"
        aria-labelledby={field + '-label'}
      >
        <div class="flex items-center justify-between gap-2">
          <div class="min-w-0 flex-1 space-y-0.5">
            <span id={field + '-label'} class="block truncate text-sm font-medium leading-snug">
              {label}
            </span>
            {#if field === 'globalShortcut' && holdKeys.length}
              <p class="text-xs leading-snug text-muted-foreground">
                {i18n.format(settings.autoPaste ? labels.holdPaste : labels.holdCopy, {
                  keys: holdKeys.join(isMac ? '' : '+'),
                })}
              </p>
            {:else if field === 'previousShortcut'}
              <p class="text-xs leading-snug text-muted-foreground">{t.previousShortcutHint}</p>
            {/if}
          </div>
          <div
            class={[
              'relative flex h-9 w-36 shrink-0 items-center rounded-lg border bg-[var(--settings-control-bg)] text-xs',
              active
                ? 'border-ring ring-2 ring-ring/20'
                : 'border-input hover:border-foreground/30',
            ]}
          >
            <button
              type="button"
              id={field + '-record'}
              aria-labelledby={field + '-label ' + field + '-value'}
              aria-pressed={active && recording?.ready}
              aria-busy={active && !recording?.ready}
              class={[
                'h-full min-w-0 flex-1 rounded-lg disabled:opacity-50',
                clearable ? 'px-6' : 'px-1.5',
              ]}
              disabled={!!recording && !active}
              onblur={() => {
                if (active) stopRecording();
              }}
              onclick={() => (active ? stopRecording() : startRecording(field))}
            >
              <span
                id={field + '-value'}
                class="flex items-center justify-center gap-0.5 whitespace-nowrap"
                aria-live="polite"
              >
                <SwapLabel
                  value={active ? (recordedKeys.length ? 'recorded' : 'recording') : value}
                  class="gap-0.5"
                >
                  {#if active && recording?.ready && recordedKeys.length}
                    {#each recordedKeys as key, index (index)}
                      <kbd class="kbd-keycap">{key}</kbd>
                    {/each}
                  {:else if active && recording?.ready}
                    {t.recordingHint}
                  {:else if value}
                    {#each formatShortcut(value) as key, index (index)}
                      <kbd class="kbd-keycap" data-tip={key} data-tip-clipped>
                        <span class="truncate">{key}</span>
                      </kbd>
                    {/each}
                  {:else}
                    <span class="text-muted-foreground">{t.shortcutUnset}</span>
                  {/if}
                </SwapLabel>
              </span>
            </button>
            {#if clearable}
              <button
                transition:fade
                type="button"
                data-tip={t.clear}
                aria-label={t.clear}
                class="pressable absolute right-1 grid size-5 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-50"
                disabled={!!recording}
                onclick={() => (shortcutTask = shortcutTask.then(() => save({ [field]: null })))}
              >
                <X class="size-3.5" aria-hidden="true" />
              </button>
            {/if}
          </div>
        </div>
        {#if active && needsModifier}
          <p transition:expand class="text-xs text-destructive" role="alert">
            {t.shortcutModifierRequired}
          </p>
        {/if}
      </div>
      {#if field === 'globalShortcut' && isWindows}
        <label
          {@attach highlight(t.winVOpensQuickbar)}
          class="flex cursor-pointer items-center justify-between gap-4"
        >
          <div class="min-w-0 space-y-0.5">
            <span class="block text-sm font-medium leading-snug text-foreground">
              {t.winVOpensQuickbar}
            </span>
            <p class="text-xs leading-snug text-muted-foreground">{t.winVOpensQuickbarDesc}</p>
          </div>
          <Switch
            id="win-v-opens-quickbar"
            bind:checked={
              () => settings.winVOpensQuickbar, (value) => save({ winVOpensQuickbar: value })
            }
          />
        </label>
      {/if}
    {/each}
  </div>
</section>

<h3 {@attach highlight(labels.inWindow)} class="mb-1 mt-5 text-xs text-muted-foreground">
  {labels.inWindow}
</h3>
<div class="divide-y divide-border">
  {#each windowKeys as action (action)}
    {@const label = actionLabel(action)}
    <div {@attach highlight(label)} class="flex items-center justify-between gap-3 py-1.5">
      <span>
        {label}
      </span>
      <kbd class="kbd-keycap">{quickbarLabel(action)}</kbd>
    </div>
  {/each}
</div>

<style>
  .kbd-keycap {
    min-width: min(1.25rem, 18%);
    padding: 0.25rem 0.2rem;
    font-size: 11px;
  }
</style>
