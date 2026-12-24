<script lang="ts">
  import { isWindows, isLinux, isMac } from '$lib/utils/platform';
  import { tick } from 'svelte';
  import {
    ArrowLeft,
    Settings,
    Keyboard,
    ClipboardList,
    Database,
    Info,
    Laptop,
    Smartphone,
    Loader2,
  } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import { settingsText } from '$lib/i18n/settings';
  import { deviceText } from '$lib/i18n/devices';
  import { phoneText } from '$lib/i18n/phone';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { quickbarShortcuts } from '$lib/utils/quickbar-shortcuts';
  import type { SettingsTab } from '$lib/types';

  let {
    activeTab,
    tabLabels,
    apps,
    saving,
    onBack,
    onSelect,
    query = $bindable(),
    empty = $bindable(),
  }: {
    activeTab: SettingsTab;
    tabLabels: Record<SettingsTab, string>;
    apps: string[];
    saving: boolean;
    onBack?: () => void;
    onSelect: (tab: SettingsTab) => void;
    query: string;
    empty: boolean;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);
  const tabs = $derived([
    {
      id: 'general',
      icon: Settings,
      keywords: [
        t.settingsAppearance,
        t.autoPaste,
        t.autostart,
        t.settingsTray,
        ...(!isLinux ? [t.trayClickOpensQuickbar, t.trayClickOpensQuickbarDesc] : []),
        t.trayTextLength,
        t.maxPinnedInTray,
        t.maxRecentInTray,
        t.themeSystem,
        t.themeLight,
        t.themeDark,
        t.themePink,
        labels.onSelect,
        labels.richContent,
        labels.preserve,
        labels.plain,
        labels.alwaysPlain,
        t.pasteFormatTakePlainDesc,
        t.pasteFormatGlobalPlainDesc,
        t.resetSettingsDesc,
        ...(isMac ? [labels.accessibilityRequired] : []),
        t.themeMode,
        t.language,
        t.pasteFormat,
        t.resetSettings,
        labels.trayLabelsOnly,
        labels.hideTrayRecent,
        '启动 登录 复制 粘贴 格式 纯文本 浅色 深色 粉色 菜单栏 theme language dark light pink paste copy startup tray',
      ],
    },
    {
      id: 'shortcuts',
      icon: Keyboard,
      keywords: [
        t.openClipLeaf,
        t.pinnedShortcut,
        t.previousShortcut,
        t.previousShortcutHint,
        ...(isWindows ? [t.winVOpensQuickbar, t.winVOpensQuickbarDesc, 'win+v'] : []),
        labels.inWindow,
        labels.switchPanel,
        ...(Object.keys(quickbarShortcuts) as (keyof typeof quickbarShortcuts)[]).map((key) =>
          key === 'pause' || key === 'previewShortcut' ? quickbarLabels[i18n.locale][key] : t[key]
        ),
        '快捷键 键盘 keyboard shortcut',
      ],
    },
    {
      id: 'clipboard',
      icon: ClipboardList,
      keywords: [
        t.settingsClipboard,
        t.retention,
        t.cleanTrackingLinks,
        t.maxTextBytes,
        t.maxImageDimension,
        labels.historyLimit,
        t.skipSecrets,
        t.ignoreConcealed,
        t.ignoreConcealedDesc,
        t.skipSecretsDesc,
        ...(!isLinux
          ? [
              t.ignoredApps,
              t.ignoredAppsDesc,
              labels.chooseApp,
              labels.exclusionRules,
              ...apps,
              '应用 apps',
            ]
          : []),
        t.cleanTrackingLinksDesc,
        t.trackingExcludedDomains,
        t.trackingExcludedDomainsDesc,
        t.maxTextBytesDesc,
        t.maxImageDimensionDesc,
        labels.capacity,
        labels.links,
        labels.privacy,
        labels.month,
        labels.year,
        t.noExpiry,
        t.oneDay,
        quickbarLabels[i18n.locale].pause,
        '记录 暂停 保留 密码 隐私 链接 跟踪 域名 容量 限制 history pause retention privacy password tracking limit',
      ],
    },
    {
      id: 'storage',
      icon: Database,
      keywords: [
        t.selectDataLocation,
        labels.cleanImages,
        labels.cleanImagesDesc,
        t.storageUsage,
        t.currentLocation,
        t.changeLocation,
        t.openFolder,
        t.favoritesBackup,
        t.exportFavorites,
        t.importFavorites,
        t.clearHistoryTitle,
        t.clearHistoryAction,
        t.deleteOldBackups,
        t.oldBackups,
        '删除 清空 清理 图片 空间 位置 导出 导入 备份 delete remove clear storage images backup import export',
      ],
    },
    {
      id: 'phone',
      icon: Smartphone,
      keywords: [
        phoneText[i18n.locale].scan,
        phoneText[i18n.locale].cardText,
        phoneText[i18n.locale].disconnect,
        '扫码 二维码 互传 手机 phone iphone android qr',
      ],
    },
    {
      id: 'devices',
      icon: Laptop,
      keywords: [
        t.settingsDevices,
        ...Object.values(deviceText[i18n.locale]).filter((value) => typeof value === 'string'),
        '设备 同步 电脑 共享 收藏 配对 devices sync pair favorites',
      ],
    },
    {
      id: 'about',
      icon: Info,
      keywords: [
        t.checkUpdate,
        t.diagnostics,
        labels.feedback,
        t.autoCheckUpdates,
        t.autoCheckUpdatesDesc,
        t.copyDiagnostics,
        t.diagnosticsDesc,
        t.openLogs,
        t.installUpdate,
        t.restartNow,
        '版本 更新 反馈 日志 诊断 version update feedback log',
      ],
    },
  ] as const);
  const filtered = $derived(
    tabs.filter((tab) =>
      [tabLabels[tab.id], ...tab.keywords]
        .join(' ')
        .toLowerCase()
        .includes(query.trim().toLowerCase())
    )
  );
  function gap(id: SettingsTab, index: number) {
    return index > 0 && !query && (id === 'phone' || id === 'about');
  }
  const offset = $derived.by(() => {
    let y = 0;
    for (const [index, tab] of filtered.entries()) {
      if (gap(tab.id, index)) y += 13;
      if (tab.id === activeTab) return y;
      y += 40;
    }
    return null;
  });

  let search: HTMLInputElement;
  let nav: HTMLElement;

  export function isSearching() {
    return document.activeElement === search;
  }

  export function focusSearch() {
    search.focus({ preventScroll: true });
  }

  export function clearQuery() {
    query = '';
    empty = false;
  }

  function filter(value: string) {
    query = value;
    empty = !filtered.length;
    if (filtered.length) onSelect(query.trim() ? filtered[0].id : activeTab);
  }

  async function handleKey(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229 || !filtered.length) return;
    if (event.key === 'Enter' && event.target === search) {
      event.preventDefault();
      nav.querySelector<HTMLButtonElement>('[aria-current]')?.focus();
      return;
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    event.preventDefault();
    const current = filtered.findIndex((tab) => tab.id === activeTab);
    const next =
      (current + (event.key === 'ArrowDown' ? 1 : -1) + filtered.length) % filtered.length;
    onSelect(filtered[next].id);
    await tick();
    const currentButton = nav?.querySelector<HTMLButtonElement>('[aria-current]');
    currentButton?.scrollIntoView({ block: 'nearest' });
    if (event.target !== search) currentButton?.focus({ preventScroll: true });
  }
</script>

<aside>
  <div class="search">
    {#if onBack}<button
        type="button"
        class="back"
        aria-label={labels.back}
        title={labels.back + ' Esc'}
        onclick={onBack}
      >
        <ArrowLeft size={16} />
      </button>{/if}
    <input
      type="text"
      bind:this={search}
      value={query}
      placeholder={labels.search}
      aria-label={labels.search}
      aria-controls="settings-tabs"
      autocomplete="off"
      spellcheck="false"
      oninput={(event) => {
        if (!(event instanceof InputEvent && event.isComposing)) filter(event.currentTarget.value);
      }}
      oncompositionend={(event) => filter(event.currentTarget.value)}
      onkeydown={handleKey}
    />
  </div>
  <div class="subject">{t.settings}</div>
  <nav id="settings-tabs" bind:this={nav} aria-label={t.settings}>
    {#if offset !== null}<div
        class="indicator"
        style:transform={`translateY(${offset}px)`}
        aria-hidden="true"
      ></div>{/if}
    {#each filtered as tab, i (tab.id)}
      <button
        type="button"
        aria-current={activeTab === tab.id ? 'page' : undefined}
        class="settings-no-press"
        class:gap={gap(tab.id, i)}
        onkeydown={handleKey}
        onclick={() => onSelect(tab.id)}
      >
        <tab.icon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="truncate">{tabLabels[tab.id]}</span>
      </button>
    {/each}
  </nav>
  <p
    class="mt-auto flex items-center gap-1.5 px-3 py-2 text-xs text-muted-foreground"
    role="status"
  >
    {#if saving}<Loader2 class="size-3 animate-spin" aria-hidden="true" />{t.saving}{/if}
  </p>
</aside>

<style>
  aside {
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    padding: 0 8px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 54px;
    flex: none;
    padding: 4px 0 0 10px;
  }
  .search input {
    min-width: 0;
    flex: 1;
    height: 100%;
    font-size: 16px;
    background: none;
    outline: none;
  }
  .search input:focus-visible {
    outline: none;
  }
  .search input::placeholder,
  .subject,
  .back {
    color: var(--muted-foreground);
  }
  .back {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    margin-left: -6px;
    border-radius: 8px;
  }
  .subject {
    display: flex;
    align-items: center;
    height: 34px;
    flex: none;
    padding: 0 10px;
    font-size: 13px;
  }
  nav {
    position: relative;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: none;
    padding: 4px 0 8px;
  }
  nav button {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    font-size: 14px;
    width: 100%;
  }
  button:hover:not([aria-current]) {
    background: var(--qb-hover);
    color: var(--foreground);
  }
  .indicator {
    position: absolute;
    overflow-anchor: none;
    left: 0;
    right: 0;
    top: 4px;
    height: 40px;
    border-radius: 10px;
    background: var(--qb-selection);
    pointer-events: none;
  }
  @media (max-width: 470px) {
    aside {
      display: grid;
      grid-template-columns: minmax(0, 1fr) auto;
      align-items: center;
    }
    nav {
      grid-column: 1 / -1;
      grid-row: 2;
    }
    p[role='status'] {
      grid-column: 2;
      grid-row: 1;
      margin: 0;
    }
    .indicator {
      display: none;
    }
    button[aria-current] {
      background: var(--qb-selection);
    }
  }
  button.gap {
    margin-top: 13px;
  }
  button.gap::before {
    content: '';
    position: absolute;
    left: 12px;
    right: 12px;
    top: -7px;
    border-top: 1px solid var(--border);
  }
  @media (max-width: 619px) {
    .search {
      padding-left: 2px;
      gap: 2px;
    }
    .search input {
      font-size: 13px;
    }
    nav button {
      gap: 6px;
      padding: 0 6px;
      font-size: 13px;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .indicator {
      transition: transform 120ms var(--qb-ease);
    }
  }
</style>
