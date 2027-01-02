<script lang="ts" module>
  let saving = $state.raw<Promise<void>>();
</script>

<script lang="ts">
  import { RequestSequencer } from '$lib/utils/request-sequencer';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { prefersReducedMotion } from 'svelte/motion';
  import { getAbortSignal, onMount, tick, untrack } from 'svelte';
  import { i18n } from '$lib/i18n';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { themeStore } from '$lib/stores/theme.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import Checkbox from '$lib/components/ui/Checkbox.svelte';
  import Dialog from '$lib/components/ui/Dialog.svelte';
  import { Loader2 } from 'lucide-svelte';
  import { phoneText } from '$lib/i18n/phone';
  import { settingsText } from '$lib/i18n/settings';
  import type { Settings, SettingsTab, SettingsUpdateResult } from '$lib/types';

  import { permissionText } from '../PermissionCheck.svelte';
  import Sidebar from './Sidebar.svelte';
  import { isMac, isWindows, isLinux } from '$lib/utils/platform';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { deviceText } from '$lib/i18n/devices';
  import { guide, type FeatureId } from '$lib/i18n/guide';
  import ShortcutSettings, { actionLabel, windowKeys } from './ShortcutSettings.svelte';
  import GeneralSettings, { themes, traySliders } from './GeneralSettings.svelte';
  import ClipboardSettings from './ClipboardSettings.svelte';
  import DeviceSettings from './DeviceSettings.svelte';
  import StorageSettings from './StorageSettings.svelte';
  import AboutSection from './AboutSection.svelte';
  import PhoneSettings from './PhoneSettings.svelte';

  let {
    initialTab,
    onBack,
    onOpenFeature,
  }: {
    initialTab: string;
    onBack: () => void;
    onOpenFeature: (feature: FeatureId) => void;
  } = $props();
  let sidebar: ReturnType<typeof Sidebar>;
  let storage = $state<ReturnType<typeof StorageSettings>>();

  function leave() {
    if (!changingDataPath) onBack();
  }

  let query = $state('');
  const labels = $derived(settingsText[i18n.locale]);

  const t = $derived(i18n.t);
  const tabLabels = $derived({
    general: t.settingsGeneral,
    shortcuts: t.shortcutsTitle,
    clipboard: labels.record,
    storage: t.settingsStorage,
    phone: phoneText[i18n.locale].connect,
    devices: labels.computers,
    about: t.settingsAbout,
  } satisfies Record<SettingsTab, string>);

  let settings = $state.raw<Settings>();
  const reads = new RequestSequencer();
  let loading = $state(true);

  let recentApps = $state.raw<string[]>([]);
  let currentDataPath = $state('');
  let migrationSource = $state('');
  let pathRequest = 0;
  let loadingDataPath = $state(true);
  let dataPathError = $state('');
  let changingDataPath = $state(false);
  let devicesPage = $state<ReturnType<typeof DeviceSettings>>();
  const held = $derived(changingDataPath || !!devicesPage?.pairingOpen());

  $effect(() => {
    if (!held) return;
    const setHeld = (held: boolean) =>
      void invoke('set_window_held', { held }).catch((error) =>
        toastStore.add(userError(error), 'error')
      );
    setHeld(true);
    return () => setHeld(false);
  });

  let newDataPath = $state('');
  let deleteOldData = $state(false);
  let confirmingMigration = $state(false);

  const MIGRATION_DIALOG_TITLE_ID = 'migration-dialog-title';
  const MIGRATION_DIALOG_DESCRIPTION_ID = 'migration-dialog-description';
  const MIGRATION_CANCEL_ID = 'migration-dialog-cancel';

  let activeTab = $state<SettingsTab>('general');
  const unavailable = $derived(
    (activeTab === 'devices' && clipboardStore.update?.config?.features.deviceSync === false) ||
      (activeTab === 'phone' && clipboardStore.update?.config?.features.phoneLink === false)
  );
  const search = $derived(query.trim().toLowerCase());
  const needsApps = $derived((isMac || isWindows) && (!!search || activeTab === 'clipboard'));
  $effect(() => {
    if (!needsApps) return;
    const signal = getAbortSignal();
    void invoke<string[]>('recent_source_apps')
      .then((names) => {
        if (!signal.aborted) recentApps = names;
      })
      .catch((error) => {
        if (!signal.aborted) toastStore.add(userError(error), 'error');
      });
  });

  const apps = $derived.by(() => {
    const names = new Map<string, string>();
    for (const app of [...recentApps, ...(settings?.ignoredApps ?? [])])
      names.set(app.toLowerCase(), app);
    return Array.from(names.values());
  });
  const phone = $derived(phoneText[i18n.locale]);
  const devices = $derived(deviceText[i18n.locale]);
  const entries = $derived({
    general: [
      [
        labels.onSelect,
        t.paste,
        t.copy,
        t.autoPaste,
        isMac ? permissionText(labels.accessibilityRequired) : '',
        '复制 粘贴 paste copy',
      ],
      [
        labels.richContent,
        labels.preserve,
        labels.plain,
        labels.alwaysPlain,
        t.pasteFormatOriginalDesc,
        t.pasteFormatTakePlainDesc,
        t.pasteFormatGlobalPlainDesc,
        '格式 纯文本 plain text paste format',
      ],
      [
        labels.theme,
        t.settingsAppearance,
        t.themeMode,
        ...themes.map((theme) => t[theme.labelKey]),
        '浅色 深色 粉色 theme dark light pink',
      ],
      [t.language, '简体中文 English language'],
      [
        labels.windowPosition,
        labels.windowPositionHint,
        labels.resetPosition,
        '窗口位置 window position',
      ],
      [t.autostart, '启动 登录 startup'],
      ...(!isLinux ? [[t.pocket, t.pocketDesc, '口袋 拖放 Pocket shake']] : []),
      ...(!isLinux && settings?.pocket
        ? [[t.pocketPhone, t.pocketPhoneDesc, '口袋 手机 Pocket phone']]
        : []),
      [t.settingsTray, '菜单栏图标 托盘菜单 menu bar icon tray menu'],
      ...(!isLinux ? [[t.trayClickOpensQuickbar, t.trayClickOpensQuickbarDesc]] : []),
      [labels.trayLabelsOnly],
      [labels.hideTrayRecent],
      ...traySliders.map(({ field }) =>
        field === 'maxRecentInTray' && settings?.hideTrayRecent
          ? [labels.hideTrayRecent, t[field]]
          : [t[field]]
      ),
      [t.resetSettings, t.resetSettingsDesc],
    ],
    shortcuts: [
      [t.openClipLeaf, '快捷键 键盘 keyboard shortcut'],
      [t.pinnedShortcut],
      [t.previousShortcut, t.previousShortcutHint],
      ...(isWindows ? [[t.winVOpensQuickbar, t.winVOpensQuickbarDesc, 'win+v']] : []),
      [labels.inWindow],
      ...windowKeys.map((key) => [actionLabel(key)]),
    ],
    clipboard: [
      [quickbarLabels[i18n.locale].pause, '暂停 pause'],
      [
        t.retention,
        t.noExpiry,
        t.oneDay,
        i18n.format(t.retentionDays, { days: 7 }),
        labels.month,
        labels.year,
        '保留 retention',
      ],
      [labels.privacy, '隐私 privacy'],
      [t.ignoreConcealed, t.ignoreConcealedDesc],
      [t.skipSecrets, t.skipSecretsDesc, '密码 password'],
      [labels.links, '链接'],
      [t.cleanTrackingLinks, t.cleanTrackingLinksDesc, '跟踪 tracking'],
      [
        t.trackingExcludedDomains,
        t.trackingExcludedDomainsDesc,
        t.trackingExcludedDomainsPlaceholder,
        '域名',
        ...(settings?.trackingExcludedDomains ?? []),
      ],
      [labels.capacity, '容量 限制 limit'],
      [labels.historyLimit, t.maxHistoryItems],
      [t.maxTextBytes, t.maxTextBytesDesc],
      [t.maxImageDimension, t.maxImageDimensionDesc],
      ...(isMac || isWindows
        ? [
            [
              t.ignoredApps,
              t.ignoredAppsDesc,
              labels.chooseApp,
              labels.exclusionRules,
              '应用 apps',
            ],
            ...apps.map((app) => [app]),
          ]
        : []),
      [labels.record, t.settingsClipboard, '记录 history'],
    ],
    storage: [
      [
        t.storageUsage,
        labels.totalUsage,
        labels.imagesUsage,
        labels.receivedUsage,
        labels.exportUsage,
        labels.otherUsage,
        '空间 storage',
      ],
      [labels.cleanImages, labels.cleanImagesDesc, '清理 图片 images'],
      [
        t.clearHistoryTitle,
        t.clearHistoryAction,
        t.clearHistoryDesc,
        '删除 清空 delete remove clear',
      ],
      [t.oldBackups, t.deleteOldBackups, t.oldBackupsDesc],
      [t.dataLocation, t.selectDataLocation, t.changeLocation, t.openFolder, '位置'],
      [
        t.favoritesBackup,
        t.favoritesBackupDesc,
        t.exportFavorites,
        t.importFavorites,

        '导出 导入 备份 backup import export',
      ],
      ['EcoPaste'],
      [labels.backupGuide, '备份与恢复 备份指南 backup and restore guide'],
    ],
    phone: [
      [
        phone.connect,
        phone.scan,
        phone.cardText,
        phone.disconnect,
        '扫码 二维码 互传 手机 phone iphone android qr',
      ],
    ],
    devices: [
      [devices.pasteHere, devices.pasteHereDesc, '共享'],
      [devices.syncHistory, devices.historyDesc, '历史 history'],
      [devices.syncFavorites, devices.favoritesMergeHint, '收藏 favorites'],
      [devices.add, devices.emptyTitle, devices.intro, '配对 pair'],
      [devices.enter],
      [labels.syncGuide, '同步教程 sync guide'],
      [devices.computers, devices.rename, devices.leave, devices.remove],
      [
        labels.computers,
        t.settingsDevices,
        '设备 同步 电脑 devices sync',
        ...Object.values(devices).filter((value) => typeof value === 'string'),
      ],
    ],
    about: [
      [t.checkUpdate, t.installUpdate, t.restartNow, '版本 更新 version update'],
      [labels.website, '官网 官方网站 website clipleaf.app'],
      ['GitHub', '源码 source code'],
      [labels.supportProject, '赞赏 打赏 赞助 donate sponsor'],
      [labels.userGuide, labels.openGuide, '使用指南 使用帮助 user guide help'],
      [t.diagnostics, t.diagnosticsDesc, '诊断'],
      [labels.reportProblem, labels.feedbackHint, '反馈问题 feedback report an issue'],
      [labels.emailFeedback, '邮件 邮箱 email me@rustypiano.com'],
      [labels.privacyPolicy, '隐私政策 privacy policy'],
      [labels.serviceTerms, '在线服务条款 online service terms'],
      [labels.licenses, '开源许可 licenses open source GPL'],
      [
        t.autoCheckUpdates,
        t.autoCheckUpdatesDesc,
        '应用更新 link cleaning rules feature availability',
      ],
      [
        t.shareUsageStats,
        t.shareUsageStatsDesc,
        t.shareUsageStatsHint,
        '统计 隐私 telemetry privacy',
      ],
      [guide[i18n.locale].whatsNew],
      [t.copyDiagnostics],
      [t.openLogs, '日志 log'],
      [labels.feedback],
    ],
  });
  const tabs = $derived(Object.keys(tabLabels) as SettingsTab[]);
  const matches = $derived.by(() => {
    const found = new Map<SettingsTab, string>();
    for (const tab of tabs) {
      const rows = [...entries[tab], [tabLabels[tab]]];
      const row =
        rows.find(([label]) => label.toLowerCase() === search) ??
        rows.find((values) => values.some((value) => value.toLowerCase().includes(search)));
      if (row) found.set(tab, row[0]);
    }
    return found;
  });
  const filtered = $derived(search ? [...matches.keys()] : tabs);
  const empty = $derived(!filtered.length);
  const match = $derived(search && matches.get(activeTab));
  const first = $derived(filtered[0]);
  $effect(() => {
    if (search && first) untrack(() => void switchTab(first));
  });

  let content: HTMLElement;
  let shortcuts = $state<ReturnType<typeof ShortcutSettings>>();
  let shortcutRequest: 'globalShortcut' | 'pinnedShortcut' | 'previousShortcut' | null = null;
  const scrollPositions: Partial<Record<SettingsTab, number>> = {};

  export function openTab(value: string) {
    query = '';
    if (value === 'globalShortcut' || value === 'pinnedShortcut' || value === 'previousShortcut') {
      shortcutRequest = value;
      void switchTab('shortcuts');
      return;
    }
    if (Object.hasOwn(tabLabels, value)) void switchTab(value as SettingsTab);
  }

  function handleKey(event: KeyboardEvent) {
    if (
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
      if (event.repeat) return;
      if (query) {
        query = '';
        sidebar.focusSearch();
      } else leave();
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      sidebar.focusSearch();
    }
  }

  function highlight(...labels: string[]) {
    if (!match || !labels.includes(match)) return;
    const term = search;
    return (node: HTMLElement) => {
      const signal = getAbortSignal();
      void reveal();
      async function reveal() {
        await tick();
        if (signal.aborted || !node.isConnected || search !== term) return;
        node.dispatchEvent(new Event('reveal-setting', { bubbles: true }));
        await tick();
        if (signal.aborted || !node.isConnected || search !== term) return;
        node.scrollIntoView({ block: 'nearest' });
        const animation = node.animate(
          [{ background: 'var(--qb-pick)' }, { background: 'transparent' }],
          {
            duration: 1600,
            easing: prefersReducedMotion.current ? 'steps(1)' : 'ease-out',
          }
        );
        signal.addEventListener('abort', () => animation.cancel(), { once: true });
      }
    };
  }

  async function switchTab(tab: SettingsTab) {
    scrollPositions[activeTab] = content.scrollTop;
    activeTab = tab;
    await tick();
    if (!content || activeTab !== tab) return;
    if (!search) content.scrollTop = scrollPositions[tab] ?? 0;
    if (shortcutRequest && shortcuts) {
      shortcuts.startRecording(shortcutRequest);
      shortcutRequest = null;
    }
  }

  onMount(() => {
    void refreshSettings();
    void loadDataPath();
    openTab(initialTab);
    sidebar.focusSearch();
    const unlisteners: (() => void)[] = [];
    let disposed = false;
    for (const subscription of [
      listen('settings-changed', () => void refreshSettings()),
      listen('received-moved', () => {
        confirmingMigration = false;
        void loadDataPath();
        void storage?.refresh();
      }),
    ])
      void subscription.then((stop) => (disposed ? stop() : unlisteners.push(stop)));
    return () => {
      disposed = true;
      reads.next();
      unlisteners.forEach((stop) => stop());
    };
  });

  async function refreshSettings() {
    const request = reads.next();
    loading = !settings;
    await saving;
    if (!reads.isCurrent(request)) return;
    try {
      const latest = await invoke<Settings>('get_settings');
      if (!reads.isCurrent(request)) return;
      settings = latest;
      i18n.setLocale(latest.locale);
    } catch (error) {
      if (reads.isCurrent(request)) toastStore.add(userError(error, 'loadSettingsFailed'), 'error');
    } finally {
      if (reads.isCurrent(request)) {
        loading = false;
        if (settings && shortcutRequest) void switchTab('shortcuts');
      }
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

  function save(changes: Partial<Settings> | null) {
    reads.next();
    if (settings && changes) settings = { ...settings, ...changes };
    const task: Promise<void> = (saving ?? Promise.resolve()).then(async () => {
      try {
        const result = await invoke<SettingsUpdateResult>('update_settings', { settings: changes });
        if (saving === task) {
          settings = result.settings;
          i18n.setLocale(settings.locale);
        }
        if (result.warning) toastStore.add(t.historyCleanupFailed, 'info');
        if (!changes) {
          if (themeStore.current !== 'system') {
            themeStore.setTheme('system', window.innerWidth / 2, window.innerHeight / 2);
          }
          toastStore.add(t.saved, 'success');
        }
      } catch (error) {
        toastStore.add(userError(error, 'saveSettingsFailed'), 'error');
        void refreshSettings();
      } finally {
        if (saving === task) saving = undefined;
      }
    });
    saving = task;
    return task;
  }

  async function resetSettings() {
    const confirmed = await confirmStore.ask({
      title: t.resetSettings,
      message: t.confirmResetSettings,
      confirmLabel: t.reset,
      destructive: true,
    });
    if (!confirmed) return;

    await save(null);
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
        confirmingMigration = true;
      }
    } catch (err) {
      toastStore.add(userError(err, 'selectDirectoryFailed'), 'error');
    }
  }

  async function confirmMigration() {
    try {
      changingDataPath = true;
      confirmingMigration = false;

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

<div class="settings-shell">
  <Sidebar
    bind:this={sidebar}
    {tabLabels}
    {activeTab}
    onBack={leave}
    {filtered}
    onSelect={switchTab}
    bind:query
    saving={!!saving}
  />
  <section class="settings-sheet" inert={changingDataPath}>
    {#if !empty && settings}
      <h2 {@attach highlight(tabLabels[activeTab])}>{tabLabels[activeTab]}</h2>
    {/if}
    <main bind:this={content}>
      {#if empty}
        <p class="mt-8 text-center text-sm text-muted-foreground" role="status">
          {labels.noMatches}
        </p>
      {:else if loading}
        <div class="qb-wait flex h-full items-center justify-center">
          <Loader2 class="h-5 w-5 animate-spin text-muted-foreground" />
        </div>
      {:else if settings}
        {#key activeTab}<div class="pane">
            {#if activeTab === 'general'}
              <GeneralSettings {settings} {save} {highlight} {resetSettings} />
            {:else if activeTab === 'shortcuts'}
              <ShortcutSettings bind:this={shortcuts} {settings} {save} {highlight} />
            {:else if activeTab === 'clipboard'}
              <ClipboardSettings {settings} {save} {highlight} {apps} {match} />
            {:else if unavailable}
              <p class="py-3 text-sm text-muted-foreground" role="status">{t.featureUnavailable}</p>
            {:else if activeTab === 'devices'}
              <DeviceSettings bind:this={devicesPage} {highlight} />
            {:else if activeTab === 'phone'}
              <PhoneSettings
                focusAction={() => !query && (initialTab === 'phone' || !sidebar.isSearching())}
              />
            {:else if activeTab === 'storage'}
              <StorageSettings
                bind:this={storage}
                {highlight}
                {currentDataPath}
                {loadingDataPath}
                {dataPathError}
                {loadDataPath}
                {changingDataPath}
                {changeDataLocation}
              />
            {:else if activeTab === 'about'}
              <AboutSection {settings} {save} {highlight} {onOpenFeature} />
            {/if}
          </div>{/key}
      {:else}
        <div class="flex h-full flex-col items-center justify-center gap-3">
          <p>{t.loadSettingsFailed}</p>
          <Button onclick={refreshSettings}>{t.recheck}</Button>
        </div>
      {/if}
    </main>
  </section>
</div>

{#if confirmingMigration}
  <Dialog
    aria-labelledby={MIGRATION_DIALOG_TITLE_ID}
    aria-describedby={MIGRATION_DIALOG_DESCRIPTION_ID}
    close={() => (confirmingMigration = false)}
    autofocus={'#' + MIGRATION_CANCEL_ID}
    card="w-[calc(100%-2rem)] max-w-md"
    class="space-y-4 p-5 sm:p-6"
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
        onclick={() => (confirmingMigration = false)}
      >
        {t.cancel}
      </Button>
      <Button size="sm" class="rounded-lg" onclick={confirmMigration} disabled={changingDataPath}>
        {t.startMigration}
      </Button>
    </div>
  </Dialog>
{/if}

<style>
  .settings-shell {
    --settings-segment-track: var(--qb-hover);
    display: grid;
    grid-template-columns: min(43%, 352px) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    height: 100vh;
    overflow: hidden;
    background: var(--qb-surface);
    color: var(--foreground);
    font-size: 14px;
    position: absolute;
    inset: 0;
    z-index: 40;
    border-radius: 16px;
  }
  .settings-sheet {
    --inset: 22px;
    container-type: inline-size;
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
    padding-inline: var(--inset);
    font-size: 13.5px;
    font-weight: 600;
  }
  main {
    flex: 1;
    overflow: auto;
    overscroll-behavior: contain;
    overflow-anchor: none;
    padding: 0 0 20px var(--inset);
    scrollbar-width: thin;
    scrollbar-color: var(--border) transparent;
  }
  main > * {
    width: calc(100cqw - 2 * var(--inset));
    max-width: 100%;
  }
  .pane :global(.settings-rows > *) {
    padding: 8px 0;
    min-height: 54px;
  }
  .pane :global(.settings-rows > .divided) {
    padding-top: 9px;
    box-shadow: inset 0 1px var(--border);
  }
  .pane :global(.settings-sections > *) {
    margin-block-end: 14px;
  }
  .pane :global(.settings-sections > section > h3) {
    line-height: calc(4 / 3);
    font-size: 12.5px;
    font-weight: 500;
    margin-bottom: 4px;
  }
  .pane :global([role='radiogroup']) {
    max-width: 100%;
    flex-wrap: wrap;
  }
  .pane :global(button[data-variant='outline']) {
    border-color: transparent;
    background: var(--qb-hover);
    box-shadow: none;
  }
  .pane :global(button[data-variant='outline']:hover) {
    background: var(--qb-selection);
  }
  @media (max-width: 759px) {
    .settings-shell {
      grid-template-columns: min(31%, 200px) minmax(0, 1fr);
    }
    .settings-sheet {
      --inset: 12px;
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
