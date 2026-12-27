<script lang="ts">
  import Card from '$lib/components/ui/Card.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import { onDestroy, onMount } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { i18n } from '$lib/i18n';
  import { settingsText } from '$lib/i18n/settings';
  import { isLinux, isMac } from '$lib/utils/platform';
  import { formatShortcut, formatShortcutKey } from '$lib/utils/shortcut';
  import type { Settings } from '$lib/types';

  let {
    settings = $bindable(),
    resetSettings,
    saveShortcut,
  }: {
    settings: Settings;
    resetSettings: () => void;
    saveShortcut: () => Promise<void>;
  } = $props();

  const traySliders = [
    {
      id: 'tray-text-length',
      field: 'trayTextLength',
      labelKey: 'trayTextLength',
      min: 10,
      max: 200,
      step: 5,
    },
    {
      id: 'max-pinned',
      field: 'maxPinnedInTray',
      labelKey: 'maxPinnedInTray',
      min: 0,
      max: 50,
      step: 1,
    },
    {
      id: 'max-recent',
      field: 'maxRecentInTray',
      labelKey: 'maxRecentInTray',
      min: 0,
      max: 100,
      step: 1,
    },
  ] as const;

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);

  const shortcutFields = ['globalShortcut', 'pinnedShortcut'] as const;
  type ShortcutField = (typeof shortcutFields)[number];

  let recording = $state<ShortcutField | null>(null);
  let recordedKeys = $state<string[]>([]);
  let needsModifier = $state(false);
  let shortcutTask = Promise.resolve();
  let recordingRevision = 0;

  export function startRecording(field: ShortcutField) {
    if (recording) return shortcutTask;
    document.getElementById(field + '-record')?.focus();
    const revision = ++recordingRevision;
    recording = field;
    recordedKeys = [];
    needsModifier = false;
    shortcutTask = shortcutTask
      .then(() => invoke<void>('disable_global_shortcut'))
      .catch((error) => {
        if (revision === recordingRevision) {
          recording = null;
        }
        toastStore.add(userError(error), 'error');
      });
    return shortcutTask;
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

    const keys: string[] = [];

    if (event.metaKey) keys.push(isMac ? 'CommandOrControl' : 'Super');
    if (event.ctrlKey) keys.push(isMac ? 'Control' : 'CommandOrControl');
    if (event.shiftKey) {
      keys.push('Shift');
    }
    if (event.altKey) {
      keys.push('Alt');
    }

    if (['Meta', 'Control', 'Shift', 'Alt', 'AltGraph'].includes(event.key)) {
      recordedKeys = keys.map(formatShortcutKey);
      return;
    }
    if (!event.code || event.repeat) return;
    if (
      !event.metaKey &&
      !event.ctrlKey &&
      !event.altKey &&
      !/^F([1-9]|1\d|2[0-4])$/.test(event.code)
    ) {
      recordedKeys = [];
      needsModifier = true;
      return;
    }
    keys.push(event.code.replace(/^(?:Key|Digit)([A-Z0-9])$/, '$1'));
    void stopRecording(keys.join('+'));
  }

  async function resetPosition() {
    try {
      await invoke('reset_quickbar_position');
      toastStore.add(labels.positionReset, 'success');
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  onDestroy(() => {
    void stopRecording();
  });
</script>

<svelte:window
  onkeydown={handleKeyDown}
  onblur={() => {
    void stopRecording();
  }}
/>

<div class="space-y-6">
  <h2 class="text-lg font-semibold">{t.settingsGeneral}</h2>

  <Card class="p-6 space-y-6">
    <div class="flex items-center justify-between gap-3">
      <label for="enable-autostart" class="text-sm font-medium cursor-pointer">
        {t.autostart}
      </label>
      <Switch id="enable-autostart" bind:checked={settings.enableAutostart} />
    </div>

    <div class="flex items-center justify-between gap-4 border-t border-border pt-4">
      <div class="space-y-0.5">
        <span class="text-sm font-medium">{labels.windowPosition}</span>
        <p class="text-xs text-muted-foreground">{labels.windowPositionHint}</p>
      </div>
      <Button variant="outline" onclick={resetPosition}>{labels.resetPosition}</Button>
    </div>

    {#each shortcutFields as field (field)}
      {@const value = settings[field]}
      {@const active = recording === field}
      <div
        class="space-y-2 border-t border-border pt-4"
        role="group"
        aria-labelledby={field + '-label'}
      >
        <div class="flex items-center justify-between gap-3">
          <span id={field + '-label'} class="text-sm font-medium">
            {field === 'globalShortcut' ? t.openClipLeaf : t.pinnedShortcut}
          </span>
          <div class="flex items-center gap-2">
            {#if field === 'pinnedShortcut' && value && !active}
              <Button
                variant="ghost"
                size="sm"
                disabled={!!recording}
                onclick={() => (settings.pinnedShortcut = null)}
              >
                {t.clear}
              </Button>
            {/if}
            <Button
              id={field + '-record'}
              variant="outline"
              size="sm"
              disabled={!!recording && !active}
              onclick={() => (active ? stopRecording() : startRecording(field))}
            >
              {active ? t.cancel : value ? t.changeShortcut : t.setShortcut}
            </Button>
          </div>
        </div>
        <div
          class="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground"
          aria-live="polite"
        >
          {#each active ? recordedKeys : formatShortcut(value ?? '') as key, index (index)}
            <kbd class="kbd-keycap">{key}</kbd>
          {/each}
          {#if active}
            <span>{needsModifier ? t.shortcutModifierRequired : t.recordingHint}</span>
          {:else if !value}
            <span>{t.shortcutUnset}</span>
          {/if}
        </div>
      </div>
    {/each}
  </Card>

  <section class="space-y-3">
    <h3 class="text-sm font-semibold">{t.settingsTray}</h3>
    <Card class="space-y-6 p-6">
      {#if !isLinux}
        <div class="flex items-center justify-between gap-3">
          <div class="space-y-0.5">
            <label for="tray-click-opens-quickbar" class="text-sm font-medium cursor-pointer">
              {t.trayClickOpensQuickbar}
            </label>
            <p class="text-xs text-muted-foreground">{t.trayClickOpensQuickbarDesc}</p>
          </div>
          <Switch id="tray-click-opens-quickbar" bind:checked={settings.trayClickOpensQuickbar} />
        </div>
      {/if}
      <div class="flex items-center justify-between gap-3">
        <label for="tray-labels-only" class="cursor-pointer text-sm font-medium">
          {labels.trayLabelsOnly}
        </label>
        <Switch id="tray-labels-only" bind:checked={settings.trayLabelsOnly} />
      </div>
      <div class="flex items-center justify-between gap-3">
        <label for="hide-tray-recent" class="cursor-pointer text-sm font-medium">
          {labels.hideTrayRecent}
        </label>
        <Switch id="hide-tray-recent" bind:checked={settings.hideTrayRecent} />
      </div>
      {#each traySliders as slider (slider.id)}
        <div
          class="space-y-3"
          hidden={slider.field === 'maxRecentInTray' && settings.hideTrayRecent}
        >
          <div class="flex justify-between">
            <label for={slider.id} class="text-sm font-medium">{t[slider.labelKey]}</label>
            <span class="text-sm font-semibold tabular-nums">{settings[slider.field]}</span>
          </div>
          <input
            id={slider.id}
            type="range"
            min={slider.min}
            max={slider.max}
            step={slider.step}
            bind:value={settings[slider.field]}
            class="h-2 w-full cursor-pointer appearance-none rounded-lg bg-muted accent-primary"
          />
        </div>
      {/each}
    </Card>
  </section>

  <Card class="flex items-center justify-between gap-4 p-6">
    <div class="space-y-0.5">
      <span class="text-sm font-medium">{t.resetSettings}</span>
      <p class="text-xs text-muted-foreground">{t.resetSettingsDesc}</p>
    </div>
    <Button variant="outline" onclick={resetSettings}>{t.reset}</Button>
  </Card>
</div>
