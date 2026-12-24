<script lang="ts">
  import Switch from '$lib/components/ui/Switch.svelte';
  import { onDestroy, onMount } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { i18n } from '$lib/i18n';
  import { settingsText } from '$lib/i18n/settings';
  import { isMac, isWindows } from '$lib/utils/platform';
  import { X } from 'lucide-svelte';
  import { quickbarAction, quickbarLabel, quickbarShortcuts } from '$lib/utils/quickbar-shortcuts';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { formatShortcut, formatShortcutKey } from '$lib/utils/shortcut';
  import type { Settings } from '$lib/types';

  let {
    settings = $bindable(),
    saveShortcut,
  }: {
    settings: Settings;
    saveShortcut: () => Promise<void>;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);

  const shortcutFields = ['globalShortcut', 'pinnedShortcut', 'previousShortcut'] as const;
  type ShortcutField = (typeof shortcutFields)[number];

  let recording = $state<ShortcutField | null>(null);
  let recordedKeys = $state<string[]>([]);
  let needsModifier = $state(false);
  let shortcutTask = Promise.resolve();
  let recordingRevision = 0;

  const windowKeys = Object.keys(quickbarShortcuts) as (keyof typeof quickbarShortcuts)[];

  const holdKeys = $derived(
    settings.globalShortcut
      .split('+')
      .slice(0, -1)
      .filter((key) => key !== 'Shift')
      .map(formatShortcutKey)
  );
  function actionLabel(action: keyof typeof quickbarShortcuts) {
    if (action === 'pause' || action === 'previewShortcut')
      return quickbarLabels[i18n.locale][action];
    if (action === 'switchPanel') return labels.switchPanel;
    return t[action];
  }

  export function isRecording() {
    return !!recording;
  }

  export function startRecording(field: ShortcutField) {
    if (recording) return shortcutTask;
    document.getElementById(field + '-record')?.focus();
    const revision = ++recordingRevision;
    recording = field;
    recordedKeys = [];
    needsModifier = false;
    shortcutTask = shortcutTask
      .then(() => invoke<void>('disable_global_shortcut'))
      .catch(async (error) => {
        toastStore.add(userError(error), 'error');
        if (revision === recordingRevision) {
          recording = null;
          await invoke<void>('enable_global_shortcut').catch((restoreError) =>
            toastStore.add(userError(restoreError), 'error')
          );
        }
      });
    return shortcutTask;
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
    if (!recording) return shortcutTask;
    const field = recording;
    recordingRevision++;
    recording = null;
    recordedKeys = [];
    shortcutTask = shortcutTask
      .then(async () => {
        if (value) {
          settings[field] = value;
          await saveShortcut();
        }
      })
      .finally(() => invoke<void>('enable_global_shortcut'))
      .catch((error) => {
        toastStore.add(userError(error), 'error');
      });
    return shortcutTask;
  }

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen('settings-hidden', () => {
      void stopRecording();
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  function handleKeyDown(event: KeyboardEvent) {
    if (!recording || event.isComposing || event.keyCode === 229) return;

    event.preventDefault();
    event.stopPropagation();

    if (event.key === 'Escape') {
      void stopRecording();
      return;
    }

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
      void stopRecording();
      return;
    }
    const keys = modifierKeys(event);
    keys.push(event.code.replace(/^(?:Key|Digit)([A-Z0-9])$/, '$1'));
    void stopRecording(keys.join('+'));
  }

  onDestroy(() => {
    void stopRecording();
  });
</script>

<svelte:window
  onkeydown={handleKeyDown}
  onkeyup={(event) => {
    if (recording) recordedKeys = modifierKeys(event).map(formatShortcutKey);
  }}
  onblur={() => {
    void stopRecording();
  }}
/>

<section class="space-y-2">
  <div class="settings-rows divide-y divide-border">
    {#each shortcutFields as field (field)}
      {@const value = settings[field]}
      {@const active = recording === field}
      {@const clearable = !active && field !== 'globalShortcut' && !!value}
      <div class="space-y-2.5" role="group" aria-labelledby={field + '-label'}>
        <div class="flex items-center justify-between gap-2">
          <div class="min-w-0 flex-1 space-y-0.5">
            <span id={field + '-label'} class="block truncate text-sm font-medium leading-snug">
              {field === 'globalShortcut' ? t.openClipLeaf : t[field]}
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
              aria-pressed={active}
              class={[
                'settings-no-press h-full min-w-0 flex-1 rounded-lg disabled:opacity-50',
                clearable ? 'px-6' : 'px-1.5',
              ]}
              disabled={!!recording && !active}
              onblur={() => {
                if (recording === field) void stopRecording();
              }}
              onclick={() => (active ? stopRecording() : startRecording(field))}
            >
              <span
                id={field + '-value'}
                class="flex items-center justify-center gap-0.5 whitespace-nowrap"
                aria-live="polite"
              >
                {#if active && recordedKeys.length}
                  {#each recordedKeys as key, index (index)}
                    <kbd class="kbd-keycap">{key}</kbd>
                  {/each}
                {:else if active}
                  {t.recordingHint}
                {:else if value}
                  {#each formatShortcut(value) as key, index (index)}
                    <kbd class="kbd-keycap" title={key}>
                      <span class="truncate">{key}</span>
                    </kbd>
                  {/each}
                {:else}
                  <span class="text-muted-foreground">{t.shortcutUnset}</span>
                {/if}
              </span>
            </button>
            {#if clearable}
              <button
                type="button"
                title={t.clear}
                aria-label={t.clear}
                class="absolute right-1 grid size-5 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-50"
                disabled={!!recording}
                onclick={() => (settings[field] = null)}
              >
                <X class="size-3.5" aria-hidden="true" />
              </button>
            {/if}
          </div>
        </div>
        {#if active && needsModifier}
          <p class="text-xs text-destructive" role="alert">{t.shortcutModifierRequired}</p>
        {/if}
      </div>
      {#if field === 'globalShortcut' && isWindows}
        <label class="flex cursor-pointer items-center justify-between gap-4">
          <div class="min-w-0 space-y-0.5">
            <span class="block text-sm font-medium leading-snug text-foreground">
              {t.winVOpensQuickbar}
            </span>
            <p class="text-xs leading-snug text-muted-foreground">{t.winVOpensQuickbarDesc}</p>
          </div>
          <Switch id="win-v-opens-quickbar" bind:checked={settings.winVOpensQuickbar} />
        </label>
      {/if}
    {/each}
  </div>
</section>

<h3 class="mb-1 mt-5 text-xs text-muted-foreground">{labels.inWindow}</h3>
<div class="divide-y divide-border">
  {#each windowKeys as action (action)}
    <div class="flex items-center justify-between gap-3 py-1.5">
      <span>
        {actionLabel(action)}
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
