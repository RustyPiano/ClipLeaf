<script lang="ts">
  import Card from '$lib/components/ui/Card.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import Slider from '$lib/components/ui/Slider.svelte';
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

  const shortcutFields = ['globalShortcut', 'pinnedShortcut', 'previousShortcut'] as const;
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
  <h2 class="text-lg font-semibold tracking-[-0.015em]">{t.settingsGeneral}</h2>

  <Card class="divide-y divide-border">
    <label class="flex cursor-pointer items-center justify-between gap-4 px-4 py-3.5 sm:px-5">
      <span class="text-sm font-medium leading-snug text-foreground">{t.autostart}</span>
      <Switch id="enable-autostart" bind:checked={settings.enableAutostart} />
    </label>
  </Card>

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{t.shortcutsTitle}</h3>
    <Card class="divide-y divide-border">
      {#each shortcutFields as field (field)}
        {@const value = settings[field]}
        {@const active = recording === field}
        <div
          class="space-y-2.5 px-4 py-3.5 sm:px-5"
          role="group"
          aria-labelledby={field + '-label'}
        >
          <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
            <div class="min-w-0 space-y-0.5">
              <span id={field + '-label'} class="block text-sm font-medium leading-snug">
                {field === 'globalShortcut' ? t.openClipLeaf : t[field]}
              </span>
              {#if field === 'previousShortcut'}
                <p class="text-xs leading-snug text-muted-foreground">{t.previousShortcutHint}</p>
              {/if}
            </div>
            <div class="flex shrink-0 items-center gap-2">
              {#if !active}
                {#if value}
                  <div class="flex items-center gap-1" aria-live="polite">
                    {#each formatShortcut(value) as key, index (index)}
                      <kbd class="kbd-keycap min-w-5 px-1.5 py-1 text-[11px]">{key}</kbd>
                    {/each}
                  </div>
                {:else}
                  <span class="text-xs text-muted-foreground">{t.shortcutUnset}</span>
                {/if}
                {#if field !== 'globalShortcut' && value}
                  <Button
                    variant="ghost"
                    size="sm"
                    class="h-7 px-2 text-xs text-muted-foreground hover:text-foreground"
                    disabled={!!recording}
                    onclick={() => (settings[field] = null)}
                  >
                    {t.clear}
                  </Button>
                {/if}
              {/if}
              <Button
                id={field + '-record'}
                variant="outline"
                size="sm"
                class="h-7 rounded-lg px-2.5 text-xs"
                disabled={!!recording && !active}
                onclick={() => (active ? stopRecording() : startRecording(field))}
              >
                {active ? t.cancel : value ? t.changeShortcut : t.setShortcut}
              </Button>
            </div>
          </div>
          {#if active}
            <div
              class="flex flex-wrap items-center gap-1.5 rounded-lg border border-foreground/15 bg-muted/50 px-3 py-2 text-xs"
              aria-live="polite"
            >
              <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-primary" aria-hidden="true"></span>
              {#each recordedKeys as key, index (index)}
                <kbd class="kbd-keycap min-w-5 px-1.5 py-0.5 text-[11px]">{key}</kbd>
              {/each}
              <span class={needsModifier ? 'text-destructive' : 'text-muted-foreground'}>
                {needsModifier ? t.shortcutModifierRequired : t.recordingHint}
              </span>
            </div>
          {/if}
        </div>
      {/each}
    </Card>
  </section>

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{t.settingsTray}</h3>
    <Card class="divide-y divide-border">
      {#if !isLinux}
        <label class="flex cursor-pointer items-center justify-between gap-4 px-4 py-3.5 sm:px-5">
          <div class="min-w-0 space-y-0.5">
            <span class="block text-sm font-medium leading-snug text-foreground">
              {t.trayClickOpensQuickbar}
            </span>
            <p class="text-xs leading-snug text-muted-foreground">{t.trayClickOpensQuickbarDesc}</p>
          </div>
          <Switch id="tray-click-opens-quickbar" bind:checked={settings.trayClickOpensQuickbar} />
        </label>
      {/if}
      <label class="flex cursor-pointer items-center justify-between gap-4 px-4 py-3.5 sm:px-5">
        <span class="text-sm font-medium leading-snug text-foreground">
          {labels.trayLabelsOnly}
        </span>
        <Switch id="tray-labels-only" bind:checked={settings.trayLabelsOnly} />
      </label>
      <label class="flex cursor-pointer items-center justify-between gap-4 px-4 py-3.5 sm:px-5">
        <span class="text-sm font-medium leading-snug text-foreground">
          {labels.hideTrayRecent}
        </span>
        <Switch id="hide-tray-recent" bind:checked={settings.hideTrayRecent} />
      </label>
      {#each traySliders as slider (slider.id)}
        {#if !(slider.field === 'maxRecentInTray' && settings.hideTrayRecent)}
          <div class="space-y-2 px-4 py-3.5 sm:px-5">
            <div class="flex items-center justify-between gap-3">
              <label for={slider.id} class="text-sm font-medium leading-snug text-foreground">
                {t[slider.labelKey]}
              </label>
              <span
                class="min-w-9 rounded-md bg-muted px-2 py-0.5 text-center text-xs font-medium tabular-nums text-foreground"
              >
                {settings[slider.field]}
              </span>
            </div>
            <Slider
              id={slider.id}
              min={slider.min}
              max={slider.max}
              step={slider.step}
              bind:value={settings[slider.field]}
            />
          </div>
        {/if}
      {/each}
    </Card>
  </section>

  <Card class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5 sm:px-5">
    <div class="min-w-0 flex-1 space-y-0.5">
      <span class="block text-sm font-medium leading-snug text-foreground">{t.resetSettings}</span>
      <p class="text-xs leading-relaxed text-muted-foreground">{t.resetSettingsDesc}</p>
    </div>
    <Button
      variant="outline"
      size="sm"
      class="shrink-0 rounded-lg hover:border-destructive/40 hover:bg-destructive/8 hover:text-destructive"
      onclick={resetSettings}
    >
      {t.reset}
    </Button>
  </Card>
</div>
