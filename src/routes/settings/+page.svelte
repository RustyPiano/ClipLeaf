<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { onMount, tick } from 'svelte';
  import { i18n } from '$lib/i18n';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import Checkbox from '$lib/components/ui/Checkbox.svelte';
  import { Loader2 } from 'lucide-svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import type { Settings, SettingsTab, SettingsUpdateResult } from '$lib/types';

  import Sidebar from '$lib/components/settings/Sidebar.svelte';
  import GeneralSettings from '$lib/components/settings/GeneralSettings.svelte';
  import ClipboardSettings from '$lib/components/settings/ClipboardSettings.svelte';
  import DeviceSettings from '$lib/components/settings/DeviceSettings.svelte';
  import StorageSettings from '$lib/components/settings/StorageSettings.svelte';
  import AboutSection from '$lib/components/settings/AboutSection.svelte';
  import AppearanceSettings from '$lib/components/settings/AppearanceSettings.svelte';

  const SETTINGS_TABS: SettingsTab[] = [
    'general',
    'appearance',
    'clipboard',
    'devices',
    'storage',
    'about',
  ];
  const SAVE_DELAY_MS = 300;

  const t = $derived(i18n.t);

  let settings = $state<Settings | null>(null);
  let savedSnapshot = '';
  let loading = $state(true);
  let saving = $state<Promise<void> | null>(null);
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let saveAgain = false;
  let resetQueued = false;
  let refreshQueued = false;

  let currentDataPath = $state('');
  let loadingDataPath = $state(true);
  let dataPathError = $state('');
  let changingDataPath = $state(false);
  let newDataPath = $state('');
  let deleteOldData = $state(false);
  let migrationDialog: HTMLDialogElement;

  const MIGRATION_DIALOG_TITLE_ID = 'migration-dialog-title';
  const MIGRATION_DIALOG_DESCRIPTION_ID = 'migration-dialog-description';
  const MIGRATION_CANCEL_ID = 'migration-dialog-cancel';

  let activeTab = $state<SettingsTab>('general');
  let content: HTMLElement;
  let general = $state<ReturnType<typeof GeneralSettings>>();
  let devices = $state<ReturnType<typeof DeviceSettings>>();
  let shortcutRequest: 'globalShortcut' | 'pinnedShortcut' | 'previousShortcut' | null = null;
  const scrollPositions: Partial<Record<SettingsTab, number>> = {};

  async function switchTab(tab: SettingsTab) {
    scrollPositions[activeTab] = content.scrollTop;
    activeTab = tab;
    await tick();
    content.scrollTop = scrollPositions[tab] ?? 0;
    if (shortcutRequest && general) {
      void general.startRecording(shortcutRequest);
      shortcutRequest = null;
    }
  }

  onMount(() => {
    void loadSettings();
    void loadDataPath();
    const unlisteners: (() => void)[] = [];
    let disposed = false;
    for (const subscription of [
      listen<string>('settings-open-tab', (event) => {
        if (
          event.payload === 'globalShortcut' ||
          event.payload === 'pinnedShortcut' ||
          event.payload === 'previousShortcut'
        ) {
          shortcutRequest = event.payload;
          void switchTab('general');
          return;
        }
        const tab = SETTINGS_TABS.find((candidate) => candidate === event.payload);
        if (tab) void switchTab(tab);
      }),
      listen('settings-changed', () => void syncQuickbarSettings()),
      listen('settings-hidden', () => {
        shortcutRequest = null;
        devices?.hideDialogs();
        void flushSave();
      }),
    ])
      void subscription.then((stop) => (disposed ? stop() : unlisteners.push(stop)));
    return () => {
      disposed = true;
      unlisteners.forEach((stop) => stop());
    };
  });

  $effect(() => {
    if (!settings) return;
    const snapshot = JSON.stringify(settings);
    if (snapshot === savedSnapshot) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => void flushSave(), SAVE_DELAY_MS);
  });

  async function loadSettings() {
    try {
      loading = true;
      const loaded = await invoke<Settings>('get_settings');
      savedSnapshot = JSON.stringify(loaded);
      settings = loaded;
      i18n.setLocale(loaded.locale);
    } catch (err) {
      toastStore.add(userError(err, 'loadSettingsFailed'), 'error');
    } finally {
      loading = false;
      if (settings && shortcutRequest) void switchTab('general');
    }
  }

  function mergeQuickbarChanges(before: Settings, latest: Settings) {
    if (!settings) return;
    if (settings.autoPaste === before.autoPaste) settings.autoPaste = latest.autoPaste;
    const ignored = settings.ignoredApps;
    const added = latest.ignoredApps.filter(
      (app) =>
        !before.ignoredApps.includes(app) &&
        !ignored.some((value) => value.toLowerCase() === app.toLowerCase())
    );
    if (added.length) ignored.push(...added);
  }

  async function syncQuickbarSettings() {
    if (!settings) return;
    if (saving) {
      refreshQueued = true;
      return;
    }
    const snapshot = savedSnapshot;
    try {
      const latest = await invoke<Settings>('get_settings');
      if (snapshot !== savedSnapshot) return;
      const saved: Settings = JSON.parse(snapshot);
      mergeQuickbarChanges(saved, latest);
      saved.autoPaste = latest.autoPaste;
      saved.ignoredApps = latest.ignoredApps;
      savedSnapshot = JSON.stringify(saved);
    } catch (error) {
      toastStore.add(userError(error, 'loadSettingsFailed'), 'error');
    }
  }

  async function loadDataPath() {
    loadingDataPath = true;
    dataPathError = '';
    try {
      currentDataPath = await invoke<string>('get_current_data_path');
    } catch (err) {
      dataPathError = userError(err, 'dataPathFailed');
    } finally {
      loadingDataPath = false;
    }
  }

  async function flushSave(reset = false): Promise<void> {
    clearTimeout(saveTimer);
    if (!settings) return;
    if (saving) {
      saveAgain = true;
      resetQueued ||= reset;
      return saving;
    }
    const request = reset ? null : $state.snapshot(settings);
    const requestSnapshot = JSON.stringify(request);
    if (!reset && requestSnapshot === savedSnapshot) return;
    saving = saveSettings(request, requestSnapshot);
    return saving;
  }

  async function saveSettings(request: Settings | null, requestSnapshot: string) {
    try {
      const previous: Settings = JSON.parse(savedSnapshot);
      const result = await invoke<SettingsUpdateResult>('update_settings', {
        settings: request,
        ...(request && {
          previousIgnoredApps: previous.ignoredApps,
          previousAutoPaste: previous.autoPaste,
        }),
      });
      savedSnapshot = JSON.stringify(result.settings);
      if (!request || JSON.stringify(settings) === requestSnapshot) settings = result.settings;
      else mergeQuickbarChanges(request, result.settings);
      i18n.setLocale(result.settings.locale);
      if (result.warning) toastStore.add(t.historyCleanupFailed, 'info');
      if (!request) toastStore.add(t.saved, 'success');
    } catch (err) {
      toastStore.add(userError(err, 'saveSettingsFailed'), 'error');
      settings = JSON.parse(savedSnapshot);
    } finally {
      saving = null;
      if (refreshQueued) {
        refreshQueued = false;
        void syncQuickbarSettings();
      }
      if (saveAgain) {
        const queuedReset = resetQueued;
        saveAgain = false;
        resetQueued = false;
        await flushSave(queuedReset);
      }
    }
  }

  async function resetSettings() {
    const confirmed = await confirmStore.ask({
      title: t.resetSettings,
      message: t.confirmResetSettings,
      confirmLabel: t.reset,
      destructive: true,
    });
    if (!confirmed) return;

    await flushSave(true);
  }

  async function changeDataLocation() {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: t.selectDataLocation,
      });

      if (selected && typeof selected === 'string') {
        newDataPath = selected;
        deleteOldData = false;
        migrationDialog.showModal();
        document.getElementById(MIGRATION_CANCEL_ID)!.focus();
      }
    } catch (err) {
      toastStore.add(userError(err, 'selectDirectoryFailed'), 'error');
    }
  }

  async function confirmMigration() {
    try {
      changingDataPath = true;
      migrationDialog.close();

      const warning = await invoke<string | null>('migrate_data_location', {
        newPath: newDataPath,
        deleteOld: deleteOldData,
      });

      toastStore.add(t.migrationSuccess, 'success');
      if (warning) {
        toastStore.add(i18n.format(t.migrationCleanupFailed, { path: currentDataPath }), 'info');
      }
    } catch (err) {
      toastStore.add(userError(err, 'migrationFailed'), 'error');
    } finally {
      await loadDataPath();
      changingDataPath = false;
    }
  }
</script>

<div class="settings-shell flex h-screen overflow-hidden bg-background text-foreground">
  <Sidebar bind:activeTab={() => activeTab, switchTab} saving={!!saving} />

  <main
    bind:this={content}
    inert={changingDataPath}
    class="flex-1 overflow-y-auto overscroll-contain px-4 py-6 sm:px-6 sm:py-7 md:px-8 [overflow-anchor:none]"
  >
    {#if loading}
      <div class="flex h-full items-center justify-center">
        <Loader2 class="h-5 w-5 animate-spin text-muted-foreground" />
      </div>
    {:else if settings}
      <div class="mx-auto max-w-[38rem]">
        {#if activeTab === 'general'}
          <GeneralSettings
            bind:this={general}
            bind:settings
            {resetSettings}
            saveShortcut={flushSave}
          />
        {:else if activeTab === 'clipboard'}
          <ClipboardSettings bind:settings />
        {:else if activeTab === 'devices'}
          <DeviceSettings bind:this={devices} />
        {:else if activeTab === 'appearance'}
          <AppearanceSettings bind:settings />
        {:else if activeTab === 'storage'}
          <StorageSettings
            {currentDataPath}
            {loadingDataPath}
            {dataPathError}
            {loadDataPath}
            {changingDataPath}
            {changeDataLocation}
          />
        {:else if activeTab === 'about'}
          <AboutSection bind:settings />
        {/if}
      </div>
    {:else}
      <div class="flex h-full flex-col items-center justify-center gap-3">
        <p>{t.loadSettingsFailed}</p>
        <Button onclick={loadSettings}>{t.recheck}</Button>
      </div>
    {/if}
  </main>
</div>

<dialog
  bind:this={migrationDialog}
  aria-labelledby={MIGRATION_DIALOG_TITLE_ID}
  aria-describedby={MIGRATION_DIALOG_DESCRIPTION_ID}
  class="settings-dialog w-[calc(100%-2rem)] max-w-md space-y-4 p-5 sm:p-6"
>
  <div class="space-y-1.5">
    <h3 id={MIGRATION_DIALOG_TITLE_ID} class="text-base font-semibold leading-snug">
      {t.confirmMigration}
    </h3>
    <p id={MIGRATION_DIALOG_DESCRIPTION_ID} class="text-xs leading-relaxed text-muted-foreground">
      {t.migratingTo}
    </p>
    <p
      class="cursor-text break-all rounded-lg border border-border bg-muted/50 px-3 py-2 font-mono text-xs text-foreground select-text"
    >
      {newDataPath}
    </p>
  </div>

  <label for="delete-old" class="flex cursor-pointer items-center gap-2.5">
    <Checkbox id="delete-old" bind:checked={deleteOldData} />
    <span class="text-sm text-foreground">{t.deleteOldData}</span>
  </label>

  <div class="flex flex-wrap justify-end gap-2 pt-1">
    <Button
      id={MIGRATION_CANCEL_ID}
      variant="outline"
      size="sm"
      class="rounded-lg"
      onclick={() => migrationDialog.close()}
    >
      {t.cancel}
    </Button>
    <Button size="sm" class="rounded-lg" onclick={confirmMigration} disabled={changingDataPath}>
      {t.startMigration}
    </Button>
  </div>
</dialog>
