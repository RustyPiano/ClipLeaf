import { SvelteSet } from 'svelte/reactivity';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { selectionStore, type QuickBarPanel } from './selection.svelte';
import { phoneLink } from './phone.svelte';
import { selectionOutput } from './selection-output.svelte';
import { userError } from '$lib/utils/user-error';
import { toastStore } from './toast.svelte';
import { confirmStore } from './confirm.svelte';
import { quickbarLabels } from '$lib/i18n/quickbar';
import { i18n } from '$lib/i18n';
import { CopyHistory } from './copy-history.svelte';
import { clipDetails } from './clip-details.svelte';
import type {
  AnnotationUpdate,
  ClipFilter,
  ClipItem,
  PasteFormat,
  RecentClipsPage,
  ReorderDirection,
  Settings,
  SyncStatus,
  UpdateInfo,
} from '$lib/types';
import {
  applyClipboardChanged,
  comparePinOrder,
  clipTextPreview,
  getPinnedDisplayItems,
  getRecentDisplayItems,
  matchesClipFilter,
  isSingleUrl,
} from '$lib/utils/clip-items';
import { RequestSequencer } from '$lib/utils/request-sequencer';

class ClipboardStore {
  recentItems = $state.raw<ClipItem[]>([]);
  pinnedItems = $state.raw<ClipItem[]>([]);
  isLoading = $state(false);
  historyError = $state<string | null>(null);
  recentRemaining = $state(0);
  isLoadingMore = $state(false);
  lastDeleted = $state.raw<{ id: string } | null>(null);
  private static readonly PAGE_SIZE = 100;
  private pageRequests = new RequestSequencer();
  private pinnedLoaded = false;
  private historyRead: { incoming: ClipItem[]; removed: Set<string> } | null = null;
  private pendingReload: Promise<void> | null = null;
  private reloadNeeded = false;
  private incomingCount = 0;
  private searchPanel = $state<QuickBarPanel>('recent');
  private pendingPinIds = new Set<string>();

  searchResults = $state.raw<ClipItem[]>([]);
  searchQuery = $state('');
  activeSearchQuery = $state('');
  filter = $state<ClipFilter>('all');
  sourceApp = $state<string | null>(null);
  activeFilter = $state.raw<{ type: ClipFilter; sourceApp: string | null }>({
    type: 'all',
    sourceApp: null,
  });
  isSearchPending = $state(false);
  searchError = $state<string | null>(null);
  searchHasMore = $state(false);
  private pendingFilterItems = $state.raw<ClipItem[] | null>(null);
  private pendingFilter: Promise<void> | null = null;
  private filterChangedDuringSearch = false;
  private pendingSearch: Promise<void> | null = null;
  private pendingSearchQuery = '';
  private searchRead: { removed: Set<string> } | null = null;

  newFavoriteOpen = $state(false);
  newFavoriteSaving = $state(false);
  newFavoriteLabel = $state('');
  newFavoriteContent = $state('');
  contentDrafts = $state.raw<Record<string, { text: string }>>({});
  readonly savingContentIds = new SvelteSet<string>();
  editingClipId = $state<string | null>(null);
  editingLabelId = $state<string | null>(null);
  labelDrafts = $state<Record<string, string>>({});
  readonly savingLabelIds = new SvelteSet<string>();

  quickbarOpen = $state(false);
  keepOpen = $state(false);
  private keepOpenRequests = new RequestSequencer();
  private orderChanged = false;
  autoPaste = $state(true);
  pasteFormat = $state<PasteFormat>('original');
  maxHistoryItems = $state<number>();
  capturePaused = $state(false);
  onboardingCompleted = $state(true);
  globalShortcut = $state('');
  pinnedShortcut = $state<string | null>(null);
  previousShortcut = $state<string | null>(null);
  ignoredApps = $state.raw<string[]>([]);
  firstLaunch = $state(false);
  settingsLoaded = $state(false);
  update = $state.raw<UpdateInfo | null>(null);

  copyHistory = $state.raw<CopyHistory | null>(null);

  get newFavoriteVisible() {
    return this.newFavoriteOpen && selectionStore.panel === 'pinned' && !this.copyHistory;
  }

  get displayPanel() {
    return this.activeSearchQuery || this.isSearchPending ? this.searchPanel : selectionStore.panel;
  }

  get panelItems() {
    return this.displayPanel === 'pinned' ? this.pinnedDisplayItems : this.recentDisplayItems;
  }

  private get refilling() {
    return (
      !this.copyHistory &&
      this.searchHasMore &&
      this.deleting.size > 0 &&
      this.searchResults.some((item) => this.deleting.has(item.id))
    );
  }

  get displayItems() {
    if (this.copyHistory) return this.copyHistory.visibleItems;
    const items = this.panelItems;
    return this.deleting.size && !this.refilling
      ? items.filter((item) => !this.deleting.has(item.id))
      : items;
  }

  get displayCount() {
    const remaining =
      !this.activeSearchQuery && this.displayPanel === 'recent' ? this.recentRemaining : 0;
    return this.displayItems.length + remaining;
  }

  get historyBackLabel() {
    const labels = quickbarLabels[i18n.locale];
    return selectionStore.panel === 'pinned' && !this.searchQuery.trim()
      ? labels.backToList
      : labels.backToResults;
  }

  get displayQuery() {
    return this.copyHistory ? '' : this.activeSearchQuery;
  }

  get canShowInHistory() {
    return (
      !this.copyHistory &&
      (this.hasFilter || !!this.searchQuery.trim() || selectionStore.panel === 'pinned')
    );
  }

  async showInHistory(item: ClipItem) {
    const history = new CopyHistory(item, selectionStore.index(this.displayItems), this.deleting);
    selectionStore.selectedId = item.id;
    this.copyHistory = history;
    try {
      await history.load();
      if (this.copyHistory !== history) return;
      const items = history.visibleItems;
      if (!items.length) this.leaveCopyHistory();
      else selectionStore.setSelectedIndex(selectionStore.index(items), items);
    } catch (error) {
      if (this.copyHistory !== history) return;
      this.leaveCopyHistory();
      toastStore.add(userError(error, 'loadHistoryFailed'), 'error');
    }
  }

  leaveCopyHistory() {
    const history = this.copyHistory;
    if (!history) return;
    history.cancel();
    this.copyHistory = null;
    const index = this.panelItems.findIndex((item) => item.id === history.anchor.id);
    selectionStore.setSelectedIndex(index < 0 ? history.originalIndex : index, this.panelItems);
  }

  get interactionPending() {
    return (
      !!this.copyHistory?.loading ||
      this.refilling ||
      this.isSearchPending ||
      this.pendingFilterItems !== null
    );
  }

  get hasFilter() {
    return this.filter !== 'all' || this.sourceApp !== null;
  }

  private get filterArgs() {
    return {
      ...(this.filter !== 'all' ? { filter: this.filter } : {}),
      ...(this.sourceApp !== null ? { sourceApp: this.sourceApp } : {}),
    };
  }

  recentDisplayItems = $derived(
    this.pendingFilterItems ??
      getRecentDisplayItems({
        activeSearchQuery: this.activeSearchQuery,
        searchResults: this.searchResults,
        recentItems: this.recentItems,
        pinnedItems: this.pinnedItems,
      }).filter((item) =>
        matchesClipFilter(item, this.activeFilter.type, this.activeFilter.sourceApp)
      )
  );

  pinnedDisplayItems = $derived(
    getPinnedDisplayItems({
      activeSearchQuery: this.activeSearchQuery,
      searchResults: this.searchResults,
      recentItems: this.recentItems,
      pinnedItems: this.pinnedItems,
    }).filter((item) =>
      matchesClipFilter(item, this.activeFilter.type, this.activeFilter.sourceApp)
    )
  );

  async setKeepOpen(enabled: boolean) {
    const request = this.keepOpenRequests.next();
    try {
      await invoke('set_quickbar_keep_open', { enabled });
      if (this.keepOpenRequests.isCurrent(request)) this.keepOpen = enabled;
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async initialize() {
    await listen<string>('image-qr-ready', ({ payload }) => void clipDetails.qrReady(payload));
    await listen<string>('image-text-ready', ({ payload }) => this.imageTextReady(payload));
    await listen<{ changed: number; removed: string[] } | null>('clips-used', ({ payload }) => {
      if (!payload && this.keepOpen) {
        this.orderChanged = true;
        return;
      }
      if (payload) {
        if (payload.changed) {
          clipDetails.refresh();
          for (const id of selectionStore.selectedIds) selectionOutput.invalidate(id);
        }
        if (payload.removed.length) this.removeClipsLocally(payload.removed, false);
        this.incomingCount += payload.changed;
        if (payload.changed) void this.copyHistory?.refresh(payload.changed);
      }
      void this.reloadFromBackend();
    });
    await listen('received-moved', () => {
      this.deleted?.dismiss();
      this.deleted = undefined;
    });
    await listen('settings-changed', () => {
      void this.refreshSettings();
    });
    await listen<ClipItem>('clipboard-changed', async ({ payload }) => {
      selectionStore.cancelUse();
      clipDetails.refresh(payload.id);
      selectionOutput.invalidate(payload.id);
      this.copyHistory?.capture(payload);
      if (this.orderChanged || this.searchQuery.trim() || this.recentRemaining) {
        this.incomingCount++;
        await this.reloadFromBackend();
        return;
      }

      this.applyIncomingItem(payload);
    });

    await listen<string[]>('history-trimmed', async ({ payload }) => {
      this.removeClipsLocally(payload);
      if (this.searchHasMore || this.recentRemaining) await this.reloadFromBackend();
    });

    await listen<string[]>('history-cleared', async ({ payload }) => {
      this.removeClipsLocally(payload);
      await this.reloadFromBackend();
    });

    await listen('quickbar-hidden', () => {
      this.keepOpenRequests.next();
      this.keepOpen = false;
      this.leaveCopyHistory();
      selectionStore.reset();
      clipDetails.clearFileStatus();
      void this.clearSearch({ resetFilter: true, reload: this.hasFilter || this.orderChanged });
      this.resetRecentPagination();
    });

    await listen<UpdateInfo>('update-status', ({ payload }) => this.setUpdateStatus(payload));

    await this.refreshSettings();
    void this.refreshUpdateStatus();
    await this.loadHistory();
  }

  private setUpdateStatus(status: UpdateInfo) {
    this.update = status;
    phoneLink.setAvailable(status.config?.features.phoneLink !== false);
  }

  private async refreshUpdateStatus() {
    try {
      const status = await invoke<UpdateInfo>('get_update_status');
      if (!this.update) this.setUpdateStatus(status);
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async completeOnboarding(autoPaste: boolean, enableAutostart?: boolean) {
    try {
      await invoke('complete_onboarding', { autoPaste, enableAutostart });
      this.autoPaste = autoPaste;
      this.onboardingCompleted = true;
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async loadHistory(options: { showLoading?: boolean; filterOnly?: boolean } = {}) {
    const showLoading = options.showLoading ?? true;
    const read = { incoming: [] as ClipItem[], removed: new Set<string>() };
    if (!options.filterOnly || this.orderChanged) this.pinnedLoaded = false;
    this.orderChanged = false;
    this.historyRead = read;
    this.pageRequests.next();
    this.isLoadingMore = false;

    if (showLoading) {
      this.isLoading = true;
    }
    this.historyError = null;

    let pageLimit = Math.max(ClipboardStore.PAGE_SIZE, this.recentItems.length);
    const incomingCount = this.incomingCount;
    if (incomingCount) {
      for (let i = this.recentItems.length - 1; i >= 0; i--) {
        const { id } = this.recentItems[i];
        if (selectionStore.selectedId === id || selectionStore.selectedIds.has(id)) {
          pageLimit = Math.max(pageLimit, i + 1 + incomingCount);
          break;
        }
      }
    }

    try {
      const [page, pinned] = await Promise.all([
        invoke<RecentClipsPage>('get_recent_clips', {
          limit: pageLimit,
          ...this.filterArgs,
        }),
        this.pinnedLoaded ? null : invoke<ClipItem[]>('get_pinned_clips'),
      ]);

      if (this.historyRead === read && this.incomingCount === incomingCount) {
        this.incomingCount = 0;
        selectionStore.retain(this.recentItems);
        selectionStore.retain(this.pinnedItems);
        let nextItems = { recentItems: page.items, pinnedItems: pinned ?? this.pinnedItems };
        for (const incoming of read.incoming) {
          nextItems = applyClipboardChanged({
            ...nextItems,
            incoming,
            includeRecent: matchesClipFilter(incoming, this.filter, this.sourceApp),
          });
        }

        const keep = (item: ClipItem) => !read.removed.has(item.id);
        this.recentItems = read.removed.size
          ? nextItems.recentItems.filter(keep)
          : nextItems.recentItems;
        if (pinned) {
          this.pinnedItems = read.removed.size
            ? nextItems.pinnedItems.filter(keep)
            : nextItems.pinnedItems;
          this.pinnedLoaded = true;
        }
        this.recentRemaining = page.remaining;
        this.isLoadingMore = false;
        this.historyError = null;
        if (!this.searchQuery.trim()) {
          this.searchResults = [];
        }
      }
    } catch (error) {
      if (this.historyRead === read) {
        if (this.pendingFilterItems) {
          this.recentItems = [];
          this.recentRemaining = 0;
        }
        this.historyError = userError(error, 'loadHistoryFailed');
        toastStore.add(this.historyError, 'error');
      }
    } finally {
      if (this.historyRead === read) {
        this.isLoading = false;
        this.pendingFilterItems = null;
        this.historyRead = null;
        this.pendingFilter = null;
        this.applyFilter();
      }
    }
  }

  async loadMoreRecent() {
    if (this.interactionPending || this.historyRead || this.isLoadingMore || !this.recentRemaining)
      return;
    if (this.searchQuery.trim() || this.activeSearchQuery.trim()) return;

    const cursor = this.recentItems[this.recentItems.length - 1];
    if (!cursor) {
      this.recentRemaining = 0;
      return;
    }

    this.isLoadingMore = true;
    this.historyError = null;
    const requestId = this.pageRequests.next();

    try {
      const page = await invoke<RecentClipsPage>('get_recent_clips', {
        limit: ClipboardStore.PAGE_SIZE,
        beforeTimestamp: cursor.timestamp,
        beforeId: cursor.id,
        ...this.filterArgs,
      });

      if (!this.pageRequests.isCurrent(requestId)) return;

      const existingIds = new Set(this.recentItems.map((item) => item.id));
      const olderItems = page.items.filter((item) => !existingIds.has(item.id));
      this.recentItems = [...this.recentItems, ...olderItems];
      this.recentRemaining = page.remaining;
      this.historyError = null;
    } catch (error) {
      if (this.pageRequests.isCurrent(requestId)) {
        this.historyError = userError(error, 'loadHistoryFailed');
        toastStore.add(this.historyError, 'error');
      }
    } finally {
      if (this.pageRequests.isCurrent(requestId)) {
        this.isLoadingMore = false;
      }
    }
  }

  resetRecentPagination() {
    this.pageRequests.next();
    this.isLoadingMore = false;
    if (this.recentItems.length > ClipboardStore.PAGE_SIZE) {
      this.recentRemaining += this.recentItems.length - ClipboardStore.PAGE_SIZE;
      this.recentItems = this.recentItems.slice(0, ClipboardStore.PAGE_SIZE);
    }
  }

  private qrCleaning?: string;
  private settingsRequests = new RequestSequencer();

  async refreshSettings() {
    const request = this.settingsRequests.next();
    try {
      const settings = await invoke<Settings>('get_settings');
      if (!this.settingsRequests.isCurrent(request)) return;
      const cleaning = JSON.stringify([
        settings.cleanTrackingLinks,
        settings.trackingExcludedDomains,
      ]);
      if (this.qrCleaning !== undefined && this.qrCleaning !== cleaning) {
        clipDetails.clearImageCache();
        this.imageRevision++;
      }
      this.qrCleaning = cleaning;
      if (!this.settingsLoaded) this.firstLaunch = !settings.onboardingCompleted;
      this.settingsLoaded = true;
      this.pinnedShortcut = settings.pinnedShortcut;
      this.previousShortcut = settings.previousShortcut;
      this.ignoredApps = settings.ignoredApps;
      this.autoPaste = settings.autoPaste;
      this.capturePaused = settings.capturePaused;
      this.onboardingCompleted = settings.onboardingCompleted;
      this.globalShortcut = settings.globalShortcut;
      this.pasteFormat = settings.pasteFormat;
      this.maxHistoryItems = settings.maxHistoryItems;
      i18n.setLocale(settings.locale);
    } catch (error) {
      if (this.settingsRequests.isCurrent(request))
        toastStore.add(userError(error, 'loadSettingsFailed'), 'error');
    }
  }

  private applyFilter() {
    if (this.isSearchPending || this.pendingFilterItems) return;
    if (this.activeFilter.type === this.filter && this.activeFilter.sourceApp === this.sourceApp)
      return;
    this.activeFilter = { type: this.filter, sourceApp: this.sourceApp };
    selectionStore.resetCursor();
  }

  setFilter(next: ClipFilter, sourceApp: string | null = this.sourceApp, panelChanged = false) {
    const changed = this.filter !== next || this.sourceApp !== sourceApp;
    const searching = !!this.searchQuery.trim();
    if (!changed && !(panelChanged && searching)) return;
    selectionStore.cancelUse();
    if (!searching) this.pendingFilterItems = this.recentDisplayItems;
    selectionStore.retain(this.panelItems);
    this.filter = next;
    this.sourceApp = sourceApp;
    this.pendingSearch = null;
    if (searching) {
      if (changed) this.filterChangedDuringSearch = true;
      void this.search(this.searchQuery);
    } else {
      this.recentItems = [];
      this.pendingFilter = this.loadHistory({ showLoading: false, filterOnly: true });
    }
  }

  async waitForFilter() {
    if (this.refilling) await this.listChange;
    await this.pendingFilter;
    return !this.historyError && !this.interactionPending;
  }

  dismissDiscard?: () => void;

  setContentDraft(id: string, value: string) {
    this.dismissDiscard?.();
    this.dismissDiscard = undefined;
    selectionStore.cancelUse();
    this.contentDrafts = { ...this.contentDrafts, [id]: { text: value } };
  }

  clearContentDraft(id: string, draft = this.contentDrafts[id]) {
    if (!draft || this.contentDrafts[id] !== draft) return false;
    if (this.editingClipId === id) this.editingClipId = null;
    const next = { ...this.contentDrafts };
    delete next[id];
    this.contentDrafts = next;
    return true;
  }

  resetNewFavoriteDraft() {
    this.newFavoriteOpen = false;
    this.newFavoriteLabel = '';
    this.newFavoriteContent = '';
  }

  syncQuickbarPanel(panel: QuickBarPanel) {
    void invoke('set_quickbar_panel', { panel }).catch(() => {});
  }

  setSearchQuery(query: string, pending = true) {
    this.searchRead = null;
    this.pendingSearch = null;
    selectionStore.cancelUse();
    if (query !== this.searchQuery) selectionStore.retain(this.panelItems);
    this.searchPanel = this.displayPanel;
    this.searchQuery = query;
    this.isSearchPending = pending;
    this.searchError = null;
  }

  search(query: string, options: { silent?: boolean } = {}) {
    if (
      this.pendingSearch &&
      this.pendingSearchQuery === query &&
      this.searchQuery === query &&
      this.isSearchPending
    ) {
      return this.pendingSearch;
    }
    this.pendingSearchQuery = query;
    const task = this.runSearch(query, options);
    this.pendingSearch = task;
    void task.finally(() => {
      if (this.pendingSearch === task) this.pendingSearch = null;
    });
    return task;
  }

  private async runSearch(query: string, options: { silent?: boolean } = {}) {
    if (query.trim() && this.searchQuery !== query) {
      return;
    }
    if (!query.trim()) {
      return this.clearSearch();
    }

    const panel = selectionStore.panel;
    const silent = options.silent ?? false;
    const read = { removed: new Set<string>() };
    this.searchRead = read;
    this.searchError = null;

    if (!silent) {
      this.isSearchPending = true;
    }
    try {
      const results = await invoke<ClipItem[]>('search_clips', {
        query,
        ...(panel === 'pinned' ? { pinnedOnly: true } : {}),
        ...this.filterArgs,
      });
      if (this.searchRead === read) {
        const matches = read.removed.size
          ? results.filter((item) => !read.removed.has(item.id))
          : results;
        this.searchHasMore = matches.length > 1000;
        selectionStore.retain(this.searchResults);
        this.searchResults = matches.slice(0, 1000);
        if (this.activeSearchQuery !== query || this.searchPanel !== panel)
          selectionStore.resetCursor();
        this.searchPanel = panel;
        this.activeSearchQuery = query;
        this.searchError = null;
      }
    } catch (error) {
      if (this.searchRead === read) {
        if (!silent) {
          this.searchResults = [];
          this.searchHasMore = false;
          this.searchPanel = panel;
          this.activeSearchQuery = query;
        }
        this.searchError = userError(error, 'searchFailed');
        toastStore.add(this.searchError, 'error');
      }
    } finally {
      if (this.searchRead === read) {
        this.searchRead = null;
        this.isSearchPending = false;
        this.applyFilter();
      }
    }
  }

  async clearSearch(options: { reload?: boolean; resetFilter?: boolean } = {}) {
    selectionStore.retain(this.panelItems);
    const resetFilter = options.resetFilter && this.hasFilter;
    const refreshFilter = resetFilter || this.filterChangedDuringSearch;
    this.filterChangedDuringSearch = false;
    if (refreshFilter) this.pendingFilterItems = this.recentDisplayItems;
    if (resetFilter) {
      this.filter = 'all';
      this.sourceApp = null;
    }
    this.searchRead = null;
    this.pendingSearch = null;
    selectionStore.cancelUse();
    this.searchHasMore = false;
    if (resetFilter || this.searchQuery || this.activeSearchQuery) selectionStore.resetCursor();
    this.searchQuery = '';
    this.activeSearchQuery = '';
    this.searchResults = [];
    this.isSearchPending = false;
    this.searchError = null;
    this.isLoading = false;
    if (refreshFilter || options.reload !== false) {
      this.pendingFilter = this.loadHistory({ showLoading: false });
      await this.pendingFilter;
    }
  }

  async confirmClear(title: string, message: string, confirmLabel: string, signal?: AbortSignal) {
    const { devices } = await invoke<SyncStatus>('get_sync_status');
    return confirmStore.ask(
      {
        title,
        message: devices.length
          ? [message, i18n.t.onlyThisComputer].join(i18n.locale === 'en' ? ' ' : '')
          : message,
        confirmLabel,
        destructive: true,
      },
      signal
    );
  }

  async clearNonPinned() {
    const t = i18n.t;
    try {
      if (!(await this.confirmClear(t.clearNonPinned, t.confirmClearHistory, t.clear))) return;
      const warning = await invoke<string | null>('clear_non_pinned_history');
      if (warning) toastStore.add(t.historyCleanupIncomplete, 'info');
    } catch (error) {
      toastStore.add(userError(error, 'clearFailed'), 'error');
    }
  }

  private async restorePins(ids: string[], isPinned: boolean, order: string[]) {
    try {
      await invoke('batch_toggle_pin', {
        ids,
        isPinned,
        restoreOrder: isPinned ? order : undefined,
      });
      for (const id of ids) this.setHistoryPin(id, isPinned);
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      await this.reloadFromBackend();
    }
  }

  async togglePin(id: string) {
    if (this.interactionPending || this.pendingPinIds.has(id)) return;
    const item = this.findItem(id);
    if (!item) return;

    const nextPinned = !item.isPinned;
    const order = nextPinned ? [] : this.pinnedItems.map((entry) => entry.id);
    this.pendingPinIds.add(id);
    this.historyRead = null;
    this.applyPinLocally([id], nextPinned);
    this.setHistoryPin(id, nextPinned);

    try {
      await invoke('toggle_pin', { id, isPinned: nextPinned });
      toastStore.add(
        nextPinned ? i18n.t.pinnedToast : i18n.t.unpinnedToast,
        nextPinned ? 'pin' : 'info',
        () => void this.restorePins([id], !nextPinned, order)
      );
      await this.reloadFromBackend();
    } catch (error) {
      this.setHistoryPin(id, item.isPinned);
      toastStore.add(userError(error), 'error');
      await this.reloadFromBackend();
    } finally {
      this.pendingPinIds.delete(id);
    }
  }

  private setHistoryPin(id: string, isPinned: boolean) {
    const history = this.copyHistory;
    if (history)
      history.items = history.items.map((item) => (item.id === id ? { ...item, isPinned } : item));
  }

  async batchTogglePin(ids: string[]) {
    if (this.interactionPending || !ids.length) return;
    const items = ids.map((id) => this.findItem(id)).filter((item): item is ClipItem => !!item);
    if (!items.length) return;

    const nextPinned = items.some((item) => !item.isPinned);
    const order = nextPinned ? [] : this.pinnedItems.map((entry) => entry.id);
    const targetIds = items
      .filter((item) => item.isPinned !== nextPinned && !this.pendingPinIds.has(item.id))
      .map((item) => item.id);
    if (!targetIds.length) return;

    const clear = selectionStore.selectionCleanup();
    for (const id of targetIds) this.pendingPinIds.add(id);
    this.historyRead = null;
    this.applyPinLocally(targetIds, nextPinned);

    try {
      const changed = await invoke<number>('batch_toggle_pin', {
        ids: targetIds,
        isPinned: nextPinned,
      });
      clear();
      const count = typeof changed === 'number' ? changed : targetIds.length;
      if (count > 0) {
        toastStore.add(
          i18n.format(nextPinned ? i18n.t.batchPinnedToast : i18n.t.batchUnpinnedToast, {
            n: count,
          }),
          nextPinned ? 'pin' : 'info',
          () => void this.restorePins(targetIds, !nextPinned, order)
        );
      }
      await this.reloadFromBackend();
    } catch (error) {
      toastStore.add(userError(error), 'error');
      await this.reloadFromBackend();
    } finally {
      for (const id of targetIds) this.pendingPinIds.delete(id);
    }
  }

  private deleting = new SvelteSet<string>();
  private deleted?: { id: string; recent?: ClipItem; dismiss: () => void };

  async deleteItem(id: string) {
    if (this.interactionPending || this.deleting.has(id)) return;
    const recent = this.recentItems.find((item) => item.id === id);
    selectionStore.cancelUse();
    this.deleting.add(id);
    if (!this.refilling) this.lastDeleted = { id };
    await this.queueListChange(async () => {
      try {
        await invoke('delete_clip', { id });
        this.copyHistory?.rememberDeleted(id);
        await this.removeDeleted([id], false);
        this.deleted?.dismiss();
        this.deleted = {
          id,
          recent,
          dismiss: toastStore.add(
            i18n.t.deletedToast,
            'info',
            () => void this.queueListChange(() => this.undoDelete()),
            () => (this.deleted = undefined)
          ),
        };
      } catch (error) {
        toastStore.add(userError(error), 'error');
      } finally {
        this.deleting.delete(id);
      }
    });
  }

  private async undoDelete() {
    if (!this.deleted) return;
    const { id, recent, dismiss } = this.deleted;
    this.deleted = undefined;
    dismiss();
    try {
      const merged = await invoke<string | null>('undo_delete_clip', { id });
      if (merged) this.removeClipsLocally([merged]);
      this.copyHistory?.restore(id);
      if (recent) this.applyIncomingItem(recent);
      await this.reloadFromBackend();
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async batchDeleteItems(ids: string[]) {
    if (this.interactionPending || !ids.length) return;
    const t = i18n.t;
    const confirmed = await confirmStore.ask({
      title: t.deleteSelected,
      message: i18n.format(t.confirmDeleteSelected, { n: ids.length }),
      confirmLabel: t.delete,
      destructive: true,
    });
    if (!confirmed) return;

    try {
      await invoke('batch_delete_clips', { ids });
      await this.removeDeleted(ids);
      toastStore.add(i18n.format(t.batchDeletedToast, { n: ids.length }), 'info');
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  startLabelEdit(item: ClipItem) {
    this.labelDrafts[item.id] ??= item.label ?? '';
    this.editingLabelId = item.id;
  }

  private patchItem(id: string, changes: Partial<ClipItem>) {
    const patch = (item: ClipItem) => (item.id === id ? { ...item, ...changes } : item);
    selectionStore.patch(id, changes);
    this.recentItems = this.recentItems.map(patch);
    this.pinnedItems = this.pinnedItems.map(patch);
    this.searchResults = this.searchResults.map(patch);
    if (this.copyHistory) this.copyHistory.items = this.copyHistory.items.map(patch);
  }

  imageRevision = $state(0);
  textRevision = $state.raw<{ id: string }>();

  annotationChanged(id: string, patch: AnnotationUpdate) {
    this.imageRevision++;
    phoneLink.invalidate(id);
    clipDetails.remove(id);
    this.patchItem(id, { ...patch, highlights: undefined, hasQr: undefined });
    if (this.historyRead) void this.loadHistory({ showLoading: false });
    if (this.searchQuery.trim()) void this.search(this.searchQuery, { silent: true });
  }

  private readonly labelUndos = new Map<string, () => void>();
  async setClipLabel(id: string, label: string) {
    this.savingLabelIds.add(id);
    try {
      const normalized = label.trim() || null;
      const previous = await invoke<string | null>('set_clip_label', { id, label });
      phoneLink.invalidate(id);
      this.patchItem(id, { label: normalized });
      if (previous !== normalized) {
        this.labelUndos.get(id)?.();
        const dismiss = toastStore.add(
          i18n.t.labelSavedToast,
          'success',
          async () => {
            this.labelUndos.delete(id);
            try {
              const restored = await invoke<boolean>('undo_clip_label', {
                id,
                label: previous,
                expected: normalized,
              });
              if (restored) {
                phoneLink.invalidate(id);
                this.patchItem(id, { label: previous });
              } else {
                toastStore.add(i18n.t.labelUndoSkipped, 'info');
              }
              await this.reloadFromBackend();
            } catch (error) {
              toastStore.add(userError(error), 'error');
            }
          },
          () => this.labelUndos.delete(id)
        );
        this.labelUndos.set(id, dismiss);
      }
      await this.reloadFromBackend();
    } finally {
      this.savingLabelIds.delete(id);
    }
  }

  private textChanged(id: string, content: string) {
    clipDetails.invalidate(id);
    selectionOutput.invalidate(id);
    phoneLink.invalidate(id);
    selectionStore.cancelUse();
    this.textRevision = { id };
    this.patchItem(id, {
      content: clipTextPreview(content),
      contentBytes: new TextEncoder().encode(content).length,
      isLink: isSingleUrl(content),
      highlights: undefined,
    });
  }

  async updateClipContent(item: ClipItem, content: string, current: () => boolean) {
    const original = await clipDetails.fetchFullClip(item.id);
    if (!original || original.truncated) throw new Error(i18n.t.loadContentFailed);
    const copy = item.hasHtml || !!original.originalText;
    const previous = copy ? undefined : original.text;
    if (previous === content) return;
    let id = item.id;
    if (copy) {
      id = await invoke<string>('save_plain_copy', { id, content });
      if (current()) {
        this.leaveCopyHistory();
        await this.clearSearch({ resetFilter: true });
        if (current()) selectionStore.selectedId = id;
      } else await this.reloadFromBackend();
    } else {
      await invoke('update_clip_content', { id, content });
      this.textChanged(id, content);
      await this.reloadFromBackend();
    }
    const message = copy
      ? i18n.locale === 'zh-CN'
        ? '已另存为纯文本，原内容还在'
        : 'Saved a plain text copy'
      : i18n.t.contentSavedToast;
    toastStore.add(message, 'success', async () => {
      try {
        await invoke('undo_text_edit', {
          id,
          expected: content,
          previous,
          pinned: item.isPinned,
          label: item.label,
        });
        if (previous === undefined) this.removeClipsLocally([id]);
        else this.textChanged(id, previous);
        await this.reloadFromBackend();
        if (this.panelItems.some((row) => row.id === item.id)) selectionStore.selectedId = item.id;
      } catch (error) {
        toastStore.add(userError(error), 'error');
      }
    });
  }

  async createPinnedClip(): Promise<ClipItem | null> {
    if (this.newFavoriteSaving || !this.newFavoriteContent.trim()) return null;
    this.newFavoriteSaving = true;
    try {
      const created = await invoke<ClipItem>('create_pinned_clip', {
        content: this.newFavoriteContent,
        label: this.newFavoriteLabel.trim() || null,
      });
      this.pinnedItems = [...this.pinnedItems, created].sort(comparePinOrder);
      toastStore.add(i18n.t.createdPinnedToast, 'pin');
      return created;
    } catch (error) {
      toastStore.add(userError(error), 'error');
      return null;
    } finally {
      this.newFavoriteSaving = false;
    }
  }

  private listChange?: Promise<void>;

  undo() {
    if (!this.listChange) return toastStore.undo();
    void this.listChange.then(
      () => toastStore.undo(),
      () => false
    );
    return true;
  }

  private queueListChange(change: () => Promise<void>) {
    const task = this.listChange ? this.listChange.then(change, change) : change();
    this.listChange = task;
    return task.finally(() => {
      if (this.listChange === task) this.listChange = undefined;
    });
  }

  private rememberOrder(id: string, items: ClipItem[]) {
    const index = items.findIndex((item) => item.id === id);
    if (index < 0) return;
    const after = items[index - 1]?.id ?? null;
    toastStore.add(
      i18n.locale === 'zh-CN' ? '已调整收藏顺序' : 'Favorites reordered',
      'info',
      () => {
        void this.queueListChange(async () => {
          await invoke('move_pinned', { id, after });
          await this.reloadFromBackend();
        }).catch((error) => toastStore.add(userError(error), 'error'));
      }
    );
  }

  movePinned(id: string, after: string | null) {
    return this.queueListChange(() => this.placePinned(id, after));
  }

  private async placePinned(id: string, after: string | null) {
    const previous = this.pinnedItems;
    const next = [...previous].sort(comparePinOrder);
    const from = next.findIndex((item) => item.id === id);
    if (from < 0) throw new Error(i18n.t.operationFailed);
    const [moved] = next.splice(from, 1);
    const target = after === null ? 0 : next.findIndex((item) => item.id === after) + 1;
    if (after !== null && !target) throw new Error(i18n.t.operationFailed);
    if (target === from) return;
    next.splice(target, 0, moved);
    const ordered = next.map((item, index) => ({ ...item, pinOrder: index + 1 }));
    this.pinnedItems = ordered;
    try {
      await invoke('move_pinned', { id, after });
      this.rememberOrder(id, previous);
    } catch (error) {
      if (this.pinnedItems === ordered) this.pinnedItems = previous;
      else await this.reloadFromBackend();
      throw error;
    }
    if (this.pinnedItems !== ordered || this.historyRead) await this.reloadFromBackend();
  }

  reorderPinned(id: string, direction: ReorderDirection) {
    return this.queueListChange(async () => {
      const previous = this.pinnedItems;
      const index = previous.findIndex((item) => item.id === id);
      if (index < 0 || !previous[index + (direction === 'up' ? -1 : 1)]) return;
      await invoke('reorder_pinned', { id, direction });
      this.rememberOrder(id, previous);
      await this.reloadFromBackend();
    });
  }

  async hideQuickbar() {
    selectionStore.cancelUse();
    try {
      await invoke('hide_quickbar');
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async imageTextReady(id: string) {
    void clipDetails.imageTextReady(id);
    if (!this.searchQuery.trim()) return;
    await this.pendingSearch;
    if (!this.searchQuery.trim() || this.isSearchPending || this.pendingSearch) return;
    if (!this.copyHistory && !selectionStore.selectedId) {
      selectionStore.selectedId = this.searchResults[0]?.id ?? null;
    }
    await this.search(this.searchQuery, { silent: true });
  }

  private reloadFromBackend(): Promise<void> {
    this.reloadNeeded = true;
    if (this.pendingReload) return this.pendingReload;
    this.pendingReload = this.drainReloads();
    return this.pendingReload;
  }

  private async drainReloads() {
    try {
      do {
        this.reloadNeeded = false;
        await this.loadHistory({ showLoading: false });
        await this.pendingSearch;
        if (!this.reloadNeeded && this.searchQuery.trim()) {
          await this.search(this.searchQuery, { silent: true });
        }
      } while (this.reloadNeeded);
    } finally {
      this.pendingReload = null;
    }
  }

  private applyIncomingItem(incoming: ClipItem) {
    this.historyRead?.incoming.push(incoming);

    const nextItems = applyClipboardChanged({
      recentItems: this.recentItems,
      pinnedItems: this.pinnedItems,
      incoming,
      includeRecent: matchesClipFilter(incoming, this.filter, this.sourceApp),
    });

    this.recentItems = nextItems.recentItems;
    this.pinnedItems = nextItems.pinnedItems;
  }

  private applyPinLocally(ids: string[], nextPinned: boolean) {
    const idSet = new Set(ids);
    const maxOrder = this.pinnedItems.reduce((max, item) => Math.max(max, item.pinOrder ?? 0), 0);
    let order = maxOrder + 1;

    if (nextPinned) {
      const newlyPinned: ClipItem[] = [];
      for (const id of ids) {
        if (this.pinnedItems.some((item) => item.id === id)) continue;
        const found = this.findItem(id);
        if (found) {
          newlyPinned.push({ ...found, isPinned: true, pinOrder: order++ });
        }
      }
      this.recentItems = this.recentItems.filter((item) => !idSet.has(item.id));
      this.pinnedItems = [...this.pinnedItems, ...newlyPinned].sort(comparePinOrder);
    } else {
      const unpinned = this.pinnedItems
        .filter((item) => idSet.has(item.id))
        .map((item) => ({ ...item, isPinned: false, pinOrder: null }));
      this.pinnedItems = this.pinnedItems.filter((item) => !idSet.has(item.id));
      const existingRecentIds = new Set(this.recentItems.map((item) => item.id));
      const merged = [
        ...this.recentItems,
        ...unpinned.filter((item) => !existingRecentIds.has(item.id)),
      ];
      merged.sort((a, b) => b.timestamp - a.timestamp);
      this.recentItems = merged;
    }

    this.searchResults = this.searchResults.map((item) =>
      idSet.has(item.id)
        ? {
            ...item,
            isPinned: nextPinned,
            pinOrder: nextPinned ? (item.pinOrder ?? order++) : null,
          }
        : item
    );
  }

  private async removeDeleted(ids: string[], cancelUse = true) {
    if (
      this.searchHasMore &&
      !this.isSearchPending &&
      this.searchQuery &&
      this.searchQuery === this.activeSearchQuery
    ) {
      if (cancelUse) selectionStore.cancelUse();
      this.pendingSearch = null;
      this.isSearchPending = true;
      await this.search(this.searchQuery, { silent: true });
      this.removeClipsLocally(ids, false);
      return;
    }
    this.removeClipsLocally(ids, cancelUse);
  }

  private removeClipsLocally(ids: string[], cancelUse = true) {
    const idSet = new Set(ids);
    if (cancelUse && !this.interactionPending) selectionStore.cancelUse();
    this.pageRequests.next();
    this.isLoadingMore = false;
    for (const id of ids) {
      clipDetails.remove(id);
      selectionOutput.invalidate(id);
      this.historyRead?.removed.add(id);
      this.searchRead?.removed.add(id);
      this.labelUndos.get(id)?.();
      this.labelUndos.delete(id);
      phoneLink.invalidate(id);
      delete this.labelDrafts[id];
      this.clearContentDraft(id);
      if (this.editingLabelId === id) this.editingLabelId = null;
      selectionStore.forget(id);
    }
    this.copyHistory?.remove(idSet);
    this.recentItems = this.recentItems.filter((item) => !idSet.has(item.id));
    this.pinnedItems = this.pinnedItems.filter((item) => !idSet.has(item.id));
    this.searchResults = this.searchResults.filter((item) => !idSet.has(item.id));
    if (this.pendingFilterItems)
      this.pendingFilterItems = this.pendingFilterItems.filter((item) => !idSet.has(item.id));
  }

  private findItem(id: string) {
    return (
      this.copyHistory?.items.find((item) => item.id === id) ??
      this.recentItems.find((item) => item.id === id) ??
      this.pinnedItems.find((item) => item.id === id) ??
      this.searchResults.find((item) => item.id === id) ??
      selectionStore.retainedItem(id)
    );
  }
}

export const clipboardStore = new ClipboardStore();
