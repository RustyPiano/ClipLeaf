<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { prefersReducedMotion } from 'svelte/motion';
  import { onMount, tick } from 'svelte';
  import { i18n } from '$lib/i18n';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import Checkbox from '$lib/components/ui/Checkbox.svelte';
  import { Loader2 } from 'lucide-svelte';
  import { phoneText } from '$lib/i18n/phone';
  import { settingsText } from '$lib/i18n/settings';
  import type { Settings, SettingsTab, SettingsUpdateResult } from '$lib/types';

  import Sidebar from '$lib/components/settings/Sidebar.svelte';
  import ShortcutSettings from '$lib/components/settings/ShortcutSettings.svelte';
  import GeneralSettings from '$lib/components/settings/GeneralSettings.svelte';
  import ClipboardSettings from '$lib/components/settings/ClipboardSettings.svelte';
  import DeviceSettings from '$lib/components/settings/DeviceSettings.svelte';
  import StorageSettings from '$lib/components/settings/StorageSettings.svelte';
  import AboutSection from '$lib/components/settings/AboutSection.svelte';
  import PhoneSettings from '$lib/components/settings/PhoneSettings.svelte';

  let { initialTab, onBack }: { initialTab?: string; onBack?: () => void } = $props();
  let sidebar: ReturnType<typeof Sidebar>;
  let storage = $state<ReturnType<typeof StorageSettings>>();
  let shell: HTMLDivElement;
  let leaving = $state(false);

  async function leave() {
    if (!onBack || leaving || changingDataPath) return;
    if (!prefersReducedMotion.current) {
      leaving = true;
      for (const element of shell.querySelectorAll('nav,.subject,h2')) {
        element.animate([{ translate: '0 0' }, { translate: '22px 0' }], {
          duration: 180,
          easing: 'cubic-bezier(.2,.8,.2,1)',
          fill: 'forwards',
        });
      }
      const animation = shell.animate([{ opacity: 1 }, { opacity: 0 }], {
        duration: 130,
        fill: 'forwards',
      });
      const finished = await animation.finished.then(
        () => true,
        () => false
      );
      if (!finished || !shell?.isConnected) return;
    }
    onBack();
  }
  let query = $state('');
  let empty = $state(false);
  const labels = $derived(settingsText[i18n.locale]);
  const SAVE_DELAY_MS = 300;

  const t = $derived(i18n.t);
  const tabLabels = $derived({
    general: t.settingsGeneral,
    shortcuts: t.shortcutsTitle,
    clipboard: labels.record,
    storage: t.settingsStorage,
    devices: labels.computers,
    phone: phoneText[i18n.locale].connect,
    about: t.settingsAbout,
  } satisfies Record<SettingsTab, string>);

  let settings = $state<Settings | null>(null);
  let savedSnapshot = '';
  let loading = $state(true);
  let saving = $state<Promise<void> | null>(null);
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let saveAgain = false;
  let resetQueued = false;
  let refreshQueued = false;

  let recentApps = $state.raw<string[]>([]);
  let currentDataPath = $state('');
  let migrationSource = $state('');
  let pathRequest = 0;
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
  let shortcuts = $state<ReturnType<typeof ShortcutSettings>>();
  let devices = $state<ReturnType<typeof DeviceSettings>>();
  let shortcutRequest: 'globalShortcut' | 'pinnedShortcut' | 'previousShortcut' | null = null;
  const scrollPositions: Partial<Record<SettingsTab, number>> = {};

  function openTab(value: string) {
    sidebar.clearQuery();
    if (value === 'globalShortcut' || value === 'pinnedShortcut' || value === 'previousShortcut') {
      shortcutRequest = value;
      void switchTab('shortcuts');
      return;
    }
    if (Object.hasOwn(tabLabels, value)) void switchTab(value as SettingsTab);
  }

  function handleKey(event: KeyboardEvent) {
    if (
      leaving ||
      event.defaultPrevented ||
      event.isComposing ||
      event.keyCode === 229 ||
      document.querySelector('dialog[open]') ||
      shortcuts?.isRecording()
    )
      return;
    const editable =
      event.target instanceof HTMLElement &&
      event.target.matches(
        'input:not([type=radio],[type=checkbox]),textarea,[contenteditable=true]'
      );
    if (
      (event.ctrlKey || event.metaKey) &&
      !event.shiftKey &&
      event.key.toLowerCase() === 'z' &&
      (!editable || (sidebar.isSearching() && !query))
    ) {
      if (toastStore.undo()) event.preventDefault();
      return;
    }
    if (
      event.key === 'Escape' ||
      (event.key === 'Backspace' && !query && !event.repeat && (sidebar.isSearching() || !editable))
    ) {
      event.preventDefault();
      if (storage?.cancelCleanup()) return;
      if (onBack) void leave();
      else if (query) {
        sidebar.clearQuery();
        sidebar.focusSearch();
      } else if (activeTab === 'phone') {
        void switchTab('general');
        sidebar.focusSearch();
      }
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      sidebar.focusSearch();
    }
  }

  async function switchTab(tab: SettingsTab) {
    scrollPositions[activeTab] = content.scrollTop;
    activeTab = tab;
    await tick();
    if (!content || activeTab !== tab) return;
    content.scrollTop = scrollPositions[tab] ?? 0;
    if (query.trim()) {
      const search = query.trim().toLowerCase();
      const matches = (node: HTMLElement) => node.textContent?.toLowerCase().includes(search);
      const target =
        Array.from(content.querySelectorAll<HTMLElement>('label, summary')).find(matches) ??
        Array.from(content.querySelectorAll<HTMLElement>('h3,button,span,p')).find(matches);
      if (target) {
        const group = target.closest('details');
        if (group) group.open = true;
        target.scrollIntoView({ block: 'nearest' });
        if (!prefersReducedMotion.current)
          (target.closest('.settings-rows > *, .setting,li') ?? target).animate(
            [{ background: 'var(--qb-pick)' }, { background: 'transparent' }],
            {
              duration: 1600,
              easing: 'ease-out',
            }
          );
      }
    }
    if (shortcutRequest && shortcuts) {
      void shortcuts.startRecording(shortcutRequest);
      shortcutRequest = null;
    }
  }

  onMount(() => {
    void loadSettings();
    void loadDataPath();
    if (initialTab) openTab(initialTab);
    sidebar.focusSearch();
    const unlisteners: (() => void)[] = [];
    let disposed = false;
    for (const subscription of [
      listen<string>('settings-open-tab', (event) => {
        if (!onBack) openTab(event.payload);
      }),
      listen('settings-changed', () => void refreshSettings()),
      listen('received-moved', () => {
        if (migrationDialog.open) migrationDialog.close();
        void loadDataPath();
        void storage?.refresh();
      }),
      listen('settings-hidden', () => {
        if (onBack) return;
        if (activeTab === 'phone') void switchTab('general');
        shortcutRequest = null;
        devices?.hideDialogs();
        void flushSave();
      }),
    ])
      void subscription.then((stop) => (disposed ? stop() : unlisteners.push(stop)));
    return () => {
      disposed = true;
      void flushSave();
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
      if (settings && shortcutRequest) void switchTab('shortcuts');
    }
  }

  function mergeChanges(before: Settings, latest: Settings) {
    if (!settings) return;
    for (const key of Object.keys(latest) as (keyof Settings)[]) {
      if (JSON.stringify(settings[key]) === JSON.stringify(before[key])) {
        Object.assign(settings, { [key]: latest[key] });
      }
    }
    const ignored = settings.ignoredApps;
    const added = latest.ignoredApps.filter(
      (app) =>
        !before.ignoredApps.includes(app) &&
        !ignored.some((value) => value.toLowerCase() === app.toLowerCase())
    );
    if (added.length) ignored.push(...added);
  }

  async function refreshSettings() {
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
      mergeChanges(saved, latest);
      savedSnapshot = JSON.stringify(latest);
      i18n.setLocale(latest.locale);
    } catch (error) {
      toastStore.add(userError(error, 'loadSettingsFailed'), 'error');
    }
  }

  async function loadDataPath() {
    const request = ++pathRequest;
    loadingDataPath = true;
    dataPathError = '';
    try {
      const path = await invoke<string>('get_current_data_path');
      if (request === pathRequest) currentDataPath = path;
    } catch (err) {
      if (request !== pathRequest) return;
      dataPathError = userError(err, 'dataPathFailed');
    } finally {
      if (request === pathRequest) loadingDataPath = false;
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
        ...(request && { previous }),
      });
      savedSnapshot = JSON.stringify(result.settings);
      if (!request || JSON.stringify(settings) === requestSnapshot) settings = result.settings;
      else mergeChanges(request, result.settings);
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
        void refreshSettings();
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
      const selected = await invoke<string | null>('choose_settings_path', {
        purpose: 'location',
        title: t.selectDataLocation,
      });

      if (selected && typeof selected === 'string') {
        migrationSource = currentDataPath;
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
        sourcePath: migrationSource,
        newPath: newDataPath,
        deleteOld: deleteOldData,
      });

      toastStore.add(t.migrationSuccess, 'success');
      if (warning) {
        toastStore.add(i18n.format(t.migrationCleanupFailed, { path: migrationSource }), 'info');
      }
    } catch (err) {
      toastStore.add(userError(err, 'migrationFailed'), 'error');
      await loadDataPath();
    } finally {
      changingDataPath = false;
    }
  }
</script>

<svelte:window onkeydown={handleKey} />

<div class="settings-shell" class:embedded={!!onBack} bind:this={shell} inert={leaving}>
  <Sidebar
    bind:this={sidebar}
    {tabLabels}
    {activeTab}
    onBack={onBack ? leave : undefined}
    apps={[
      ...recentApps,
      ...(settings?.ignoredApps ?? []),
      ...(settings?.trackingExcludedDomains ?? []),
    ]}
    onSelect={switchTab}
    bind:query
    bind:empty
    saving={!!saving}
  />
  <section class="settings-sheet" inert={changingDataPath}>
    {#if !empty && settings}
      <h2>{tabLabels[activeTab]}</h2>
    {/if}
    <main bind:this={content}>
      {#if empty}
        <p class="mt-8 text-center text-sm text-muted-foreground" role="status">
          {labels.noMatches}
        </p>
      {:else if loading}
        <div class="flex h-full items-center justify-center">
          <Loader2 class="h-5 w-5 animate-spin text-muted-foreground" />
        </div>
      {:else if settings}
        {#key activeTab}<div class="pane">
            {#if activeTab === 'general'}
              <GeneralSettings bind:settings {resetSettings} />
            {:else if activeTab === 'shortcuts'}
              <ShortcutSettings bind:this={shortcuts} bind:settings saveShortcut={flushSave} />
            {:else if activeTab === 'clipboard'}
              <ClipboardSettings bind:settings bind:recentApps />
            {:else if activeTab === 'devices'}
              <DeviceSettings bind:this={devices} />
            {:else if activeTab === 'phone'}
              <PhoneSettings
                focusAction={() => !query && (initialTab === 'phone' || !sidebar.isSearching())}
              />
            {:else if activeTab === 'storage'}
              <StorageSettings
                bind:this={storage}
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
          </div>{/key}
      {:else}
        <div class="flex h-full flex-col items-center justify-center gap-3">
          <p>{t.loadSettingsFailed}</p>
          <Button onclick={loadSettings}>{t.recheck}</Button>
        </div>
      {/if}
    </main>
  </section>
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
    <p class="text-xs text-muted-foreground">{t.currentLocation}</p>
    <p class="break-all font-mono text-xs select-text">{migrationSource}</p>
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

<style>
  .settings-shell {
    --settings-segment-track: var(--qb-hover);
    --settings-card-shadow: none;
    display: grid;
    grid-template-columns: min(43%, 352px) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    height: 100vh;
    overflow: hidden;
    background: var(--qb-surface);
    color: var(--foreground);
    font-size: 14px;
  }
  .embedded {
    position: absolute;
    inset: 0;
    z-index: 40;
    border-radius: 16px;
  }
  .settings-sheet {
    display: flex;
    min-width: 0;
    flex-direction: column;
    margin: 8px 8px 8px 0;
    border-radius: 11px;
    background: var(--qb-preview-surface);
    box-shadow:
      0 1px 2px rgb(0 0 0/0.07),
      0 0 0 0.5px var(--border);
    overflow: hidden;
  }
  h2 {
    display: flex;
    align-items: center;
    flex: none;
    height: 46px;
    padding-inline: 22px;
    font-size: 13.5px;
    font-weight: 600;
  }
  main {
    flex: 1;
    overflow: auto;
    overscroll-behavior: contain;
    overflow-anchor: none;
    padding: 0 22px 20px;
    scrollbar-width: thin;
    scrollbar-color: var(--border) transparent;
  }
  .pane :global(.settings-rows > *) {
    padding: 8px 0;
    min-height: 54px;
  }
  .pane :global(.space-y-6 > *) {
    margin-block-end: 14px;
  }
  .pane :global(.space-y-6 > section > h3) {
    padding-inline: 0;
    font-size: 12.5px;
    font-weight: 500;
    margin-bottom: 4px;
  }
  .pane :global(.advanced > summary) {
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 44px;
    font-size: 14px;
  }
  .pane :global(.advanced > summary::after) {
    content: '›';
    font-size: 20px;
    color: var(--muted-foreground);
    transition: rotate 150ms var(--qb-ease);
  }
  .pane :global(.advanced[open] > summary::after) {
    rotate: 90deg;
  }
  .pane :global([role='radiogroup']) {
    max-width: 100%;
    flex-wrap: wrap;
  }
  .pane :global(button[role='radio']) {
    font-weight: 400;
    font-size: 13px;
    line-height: 1.5;
    padding: 5px 10px;
  }
  .pane :global(button.border:not(.settings-no-press)) {
    border-color: transparent;
    background: var(--qb-hover);
    box-shadow: none;
  }
  .pane :global(button.border:not(.settings-no-press):hover) {
    background: var(--qb-selection);
  }
  @media (prefers-reduced-motion: no-preference) {
    .pane {
      animation: reveal 110ms ease-out;
    }
    @keyframes reveal {
      from {
        opacity: 0.2;
      }
    }
  }
  @media (max-width: 759px) {
    .settings-shell {
      grid-template-columns: min(31%, 200px) minmax(0, 1fr);
    }
    main,
    h2 {
      padding-inline: 12px;
    }
    .pane :global(button[role='radio']) {
      font-size: 12px;
      padding: 5px 7px;
    }
  }
  @media (max-width: 470px) {
    .settings-shell {
      grid-template-columns: 1fr;
      grid-template-rows: auto minmax(0, 1fr);
    }
    .settings-shell :global(aside .subject) {
      display: none;
    }
    .settings-shell :global(aside nav) {
      display: flex;
      max-height: 50px;
      overflow-x: auto;
      gap: 4px;
    }
    .settings-shell :global(aside nav button) {
      width: auto;
      flex: none;
      margin: 0;
    }
    .settings-shell :global(aside p[role='status']:empty) {
      display: none;
    }
    .settings-sheet {
      margin-left: 8px;
    }
  }
</style>
