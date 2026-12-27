<script lang="ts">
  import { recordUsage } from '$lib/usage';
  import { prefersReducedMotion } from 'svelte/motion';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { guide } from '$lib/i18n/guide';
  import WhatsNew from './WhatsNew.svelte';
  import Announcement from './Announcement.svelte';
  import ClipMenu from './ClipMenu.svelte';
  import { getAbortSignal, onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import { selectionStore, type QuickBarPanel } from '$lib/stores/selection.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { userError } from '$lib/utils/user-error';
  import { isLinux } from '$lib/utils/platform';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { handleMenuKey } from '$lib/utils/menu-keyboard';
  import { createQuickbarTips, finishTip } from '$lib/utils/quickbar-tips.svelte';
  import { acknowledgeFeatures, recordLaunch } from '$lib/utils/feature-history';
  import { SEARCH_INPUT_ID, ONBOARDING_START_ID } from '$lib/constants';
  import type { PasteMode } from '$lib/types';
  import { createQuickbarHover } from '$lib/utils/quickbar-hover';
  import QuickBarToolbar from './quickbar/QuickBarToolbar.svelte';
  import QuickBarHints from './quickbar/QuickBarHints.svelte';
  import QuickBarMenu from './quickbar/QuickBarMenu.svelte';
  import ClipList from './quickbar/ClipList.svelte';
  import SearchBar from '$lib/components/SearchBar.svelte';
  import ClipPreview from '$lib/components/ClipPreview.svelte';
  import PermissionCheck from '$lib/components/PermissionCheck.svelte';
  import Onboarding from '$lib/components/Onboarding.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import { MoreHorizontal, PanelRight, Settings } from 'lucide-svelte';

  const t = $derived(i18n.t);
  const onboardingOpen = $derived(!clipboardStore.onboardingCompleted);
  const displayItems = $derived(
    selectionStore.panel === 'pinned'
      ? clipboardStore.pinnedDisplayItems
      : clipboardStore.recentDisplayItems
  );
  const selectedIndex = $derived(selectionStore.index(displayItems));
  const selectedItem = $derived(displayItems[selectedIndex]);
  let list: ClipList | undefined = $state();
  let actionsOpen = $state(false);
  let actionsContainer: HTMLDivElement | undefined = $state();

  let viewportWidth = $state(window.innerWidth);
  let resizing = $state(false);
  let previewTimer: ReturnType<typeof setTimeout>;
  let previewEnabled = $state(localStorage.getItem('preview-enabled') !== 'false');
  let narrowOpen = $state(false);
  const narrow = $derived(viewportWidth < 620);
  const showPreview = $derived(!!selectedItem && (narrow ? narrowOpen : previewEnabled));
  const labelEditorVisible = $derived(list?.isVisible(clipboardStore.editingLabelId) ?? false);
  const editing = $derived(
    labelEditorVisible ||
      clipboardStore.newFavoriteOpen ||
      (showPreview && selectedItem?.id === clipboardStore.editingClipId)
  );
  const selectedVisible = $derived(list?.isVisible(selectedItem?.id));
  const multiCount = $derived(selectionStore.selectedIds.size);
  const canReorder = $derived(
    selectionStore.panel === 'pinned' &&
      !clipboardStore.hasFilter &&
      !clipboardStore.searchQuery &&
      !clipboardStore.interactionPending &&
      !multiCount
  );
  const selectedImageCount = $derived(
    displayItems.filter(
      (item) => item.contentType === 'image' && selectionStore.selectedIds.has(item.id)
    ).length
  );
  const mergeCount = $derived(multiCount - selectedImageCount);
  $effect(() => {
    if (clipboardStore.interactionPending || !multiCount) return;
    const available = new Set(displayItems.map((item) => item.id));
    for (const id of selectionStore.selectedIds) {
      if (!available.has(id)) selectionStore.selectedIds.delete(id);
    }
  });

  let lastQuery = clipboardStore.activeSearchQuery;
  $effect(() => {
    const query = clipboardStore.activeSearchQuery;
    if (query !== lastQuery) {
      lastQuery = query;
      hover.disarm();
      list?.scrollToTop();
    }
  });

  let lastSelectedIndex = 0;
  $effect(() => {
    if (selectedItem?.id === selectionStore.selectedId) lastSelectedIndex = selectedIndex;
  });
  $effect(() => {
    if (selectionStore.selectedId && selectedItem?.id !== selectionStore.selectedId) {
      selectionStore.setSelectedIndex(lastSelectedIndex, displayItems);
      list?.revealSelection();
    }
  });

  function focusSearch() {
    const target = clipboardStore.onboardingCompleted ? SEARCH_INPUT_ID : ONBOARDING_START_ID;
    document.getElementById(target)?.focus({ preventScroll: true });
  }

  function openSettings(tab?: string) {
    invoke('open_settings_window', { tab }).catch((error) =>
      toastStore.add(userError(error), 'error')
    );
  }

  function resetPanel(panel: QuickBarPanel) {
    hover.disarm();
    narrowOpen = false;
    const changed = selectionStore.panel !== panel;
    selectionStore.reset(panel);
    clipboardStore.syncQuickbarPanel(panel);
    clipboardStore.setFilter('all', null, changed);
    actionsOpen = false;
    if (panel === 'recent') clipboardStore.resetRecentPagination();
    list?.scrollToTop();
    focusSearch();
  }

  const labels = $derived(quickbarLabels[i18n.locale]);
  const guideText = $derived(guide[i18n.locale]);
  let preview = $state<ClipPreview>();
  let menu = $state<{ id: string; x: number; y: number } | null>(null);
  let quickbar: HTMLDivElement;
  let newsOpen = $state(false);
  let showNews = $state(false);
  let shortcutFailures = $state.raw<string[]>([]);
  const shortcutFailed = $derived(shortcutFailures.includes('globalShortcut'));
  let recordingBusy = $state(false);
  let quickbarOpen = $state(false);
  let openAnimation: Animation | undefined;
  const tips = createQuickbarTips(() => ({
    enabled:
      quickbarOpen &&
      clipboardStore.settingsLoaded &&
      !onboardingOpen &&
      !confirmStore.open &&
      !clipActions.isUsing &&
      !clipboardStore.interactionPending &&
      !!selectedItem &&
      !menu &&
      !actionsOpen &&
      !newsOpen,
    multiCount,
    firstUse:
      !clipActions.used &&
      !editing &&
      (clipboardStore.firstLaunch || localStorage.getItem('learned-firstUse') !== null),
    favorite: !!selectedItem?.isPinned && !editing,
    richText: !!selectedItem?.hasHtml && !editing,
  }));
  const activeTip = $derived(tips.active);
  $effect(() => {
    if (clipActions.used) finishTip('firstUse');
  });

  let fileRefresh = $state(0);
  const fileItem = $derived(
    quickbarOpen &&
      !clipboardStore.interactionPending &&
      (showPreview || menu) &&
      selectedItem?.contentType === 'files'
      ? selectedItem
      : null
  );
  $effect(() => {
    if (!showPreview && !menu) clipDetails.clearFileStatus();
    if (!fileItem) return;
    const id = fileItem.id;
    void fileRefresh;
    const signal = getAbortSignal();
    const timer = setTimeout(() => void clipDetails.checkFiles(id, signal), 80);
    return () => clearTimeout(timer);
  });

  function acknowledgeNews() {
    acknowledgeFeatures();
    showNews = false;
    newsOpen = false;
    focusSearch();
  }

  async function checkShortcuts(startup = false) {
    try {
      shortcutFailures = await invoke<string[]>('shortcut_failures');
      if (startup && shortcutFailures.length && clipboardStore.onboardingCompleted)
        await invoke('show_quickbar');
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async function changeRecording(paused: boolean) {
    if (recordingBusy) return;
    actionsOpen = false;
    recordingBusy = true;
    try {
      await invoke('set_capture_paused', { paused });
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      recordingBusy = false;
      focusSearch();
    }
  }

  $effect(() => {
    if (menu && (clipboardStore.interactionPending || selectedItem?.id !== menu.id)) menu = null;
  });

  function closeMenu() {
    if (actionsOpen) {
      actionsOpen = false;
      actionsContainer?.querySelector('button')?.focus();
    } else {
      menu = null;
      focusSearch();
    }
  }

  function contextMenu(event: MouseEvent) {
    const target = event.target as HTMLElement;
    const row = target.closest<HTMLElement>('.clip-row');
    if (!row || target.closest('[data-row-editor]')) return;
    event.preventDefault();
    if (clipboardStore.interactionPending || editing || multiCount) return;
    const idx = Number(row.getAttribute('aria-rowindex')) - 1;
    openMenu(idx, event.clientX, event.clientY);
  }

  function openMenu(index: number, x: number, y: number) {
    const item = displayItems[index];
    if (!item) return;
    actionsOpen = false;
    hover.disarm();
    selectionStore.setSelectedIndex(index, displayItems);
    menu = { id: item.id, x, y };
    fileRefresh++;
  }

  function editLabel() {
    narrowOpen = false;
    list?.revealSelection();
    clipboardStore.startLabelEdit(selectedItem);
  }

  async function showDetail(action: 'edit' | 'qr' | 'view') {
    const id = selectedItem?.id;
    if (narrow) narrowOpen = true;
    else {
      previewEnabled = true;
      localStorage.setItem('preview-enabled', 'true');
    }
    await tick();
    if (selectedItem?.id !== id || !preview) return;
    if (action === 'edit') await preview.startEditContent();
    if (action === 'qr') await preview.showQr();
    if (action === 'view') await preview.expand();
  }

  function togglePreview() {
    hover.disarm();
    if (narrow) narrowOpen = !narrowOpen;
    else {
      resizing = true;
      clearTimeout(previewTimer);
      previewTimer = setTimeout(() => (resizing = false), 180);
      previewEnabled = !previewEnabled;
      localStorage.setItem('preview-enabled', String(previewEnabled));
    }
    focusSearch();
  }

  const hover = createQuickbarHover(
    () => ({
      displayItems,
      selectedIndex,
      showPreview,
      menuOpen: actionsOpen || !!menu,
      blocked: clipboardStore.interactionPending || editing,
    }),
    (index) => selectionStore.setSelectedIndex(index, displayItems)
  );

  async function waitForResults() {
    if (clipboardStore.isSearchPending) {
      const query = clipboardStore.searchQuery;
      await clipboardStore.search(query);
      if (
        clipboardStore.isSearchPending ||
        clipboardStore.searchError ||
        clipboardStore.activeSearchQuery !== query
      )
        return false;
    }
    return !clipboardStore.interactionPending || clipboardStore.waitForFilter();
  }

  async function useSelection(mode: PasteMode = 'default', plain?: boolean, slot?: number) {
    if (clipActions.isUsing) return;
    hover.disarm();
    if (clipboardStore.interactionPending) {
      const revision = selectionStore.beginUse();
      let timer: ReturnType<typeof setTimeout>;
      const ready = await Promise.race([
        waitForResults(),
        new Promise<null>((resolve) => {
          timer = setTimeout(() => resolve(null), 1500);
        }),
      ]).finally(() => clearTimeout(timer));
      if (!selectionStore.isCurrentUse(revision)) return;
      if (ready === null) toastStore.add(t.searchPendingHint, 'info');
      if (!ready) return;
    }
    const selected = [...selectionStore.selectedIds];
    if (slot === undefined && selected.length >= 2) {
      if (mergeCount) await clipActions.useSelectedClips(mode);
    } else {
      const item =
        slot === undefined && selected.length === 1
          ? displayItems.find((clip) => clip.id === selected[0])
          : displayItems[slot ?? selectionStore.index(displayItems)];
      if (item && !clipDetails.fileMissing(item.id))
        await clipActions.useClip(item, mode, { plain });
    }
  }

  async function clearHistory() {
    actionsOpen = false;
    await clipboardStore.clearNonPinned();
    focusSearch();
  }

  function openNewPinned() {
    actionsOpen = false;
    if (clipboardStore.searchQuery) void clipboardStore.clearSearch({ resetFilter: true });
    resetPanel('pinned');
    clipboardStore.newFavoriteOpen = true;
  }

  const quickbarHeader = '.qb-header, .qb-filter-bar, .qb-preview header';
  const headerControls = 'button, input, textarea, select, a, [contenteditable], [role=menu], kbd';
  let windowPress: PointerEvent | undefined;

  function handleWindowPointerDown(event: PointerEvent) {
    hover.pointerDown(event);
    if (actionsOpen && actionsContainer && !actionsContainer.contains(event.target as Node)) {
      actionsOpen = false;
    }
    const target = event.target as Element;
    if (event.button !== 0 || !target.closest(quickbarHeader) || target.closest(headerControls))
      return;
    event.preventDefault();
    target.setPointerCapture(event.pointerId);
    windowPress = event;
  }

  function handleWindowPointerMove(event: PointerEvent) {
    if (isLinux && event.button === 0 && event.buttons === 1) {
      handleWindowPointerDown(event);
      return;
    }
    hover.pointerMove(event);
    if (windowPress?.pointerId !== event.pointerId || !(event.buttons & 1)) return;
    if (Math.hypot(event.clientX - windowPress.clientX, event.clientY - windowPress.clientY) <= 5)
      return;
    windowPress = undefined;
    (event.target as Element).releasePointerCapture(event.pointerId);
    void invoke('start_quickbar_drag').catch((error) => toastStore.add(userError(error), 'error'));
  }

  function handleWindowDoubleClick(event: MouseEvent) {
    const target = event.target as Element;
    if (
      event.button !== 0 ||
      !target.closest(quickbarHeader) ||
      target.closest(headerControls) ||
      target.closest('span, strong, dd, svg, img')
    )
      return;
    event.preventDefault();
    void invoke('reset_quickbar_position').catch((error) =>
      toastStore.add(userError(error), 'error')
    );
  }

  function handleWindowFocusIn(event: FocusEvent) {
    if (menu && !(event.target as HTMLElement).closest('[role=menu]')) menu = null;
    if (actionsOpen && actionsContainer && !actionsContainer.contains(event.target as Node)) {
      actionsOpen = false;
    }
  }

  function handleKey(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229 || confirmStore.open)
      return;
    if (!clipboardStore.onboardingCompleted) {
      if (event.key === 'Escape') {
        event.preventDefault();
        void clipboardStore.hideQuickbar();
      }
      return;
    }
    const target = event.target as HTMLElement;
    if (target.closest('dialog,[data-row-editor]')) return;
    if (menu || actionsOpen) {
      handleMenuKey(event, quickbar, closeMenu);
      return;
    }
    const mod = event.metaKey || event.ctrlKey;
    if (mod && event.key === ',') {
      event.preventDefault();
      openSettings();
      return;
    }
    if (mod && event.shiftKey && event.key.toLowerCase() === 'p') {
      event.preventDefault();
      if (!event.repeat) void changeRecording(!clipboardStore.capturePaused);
      return;
    }
    if (mod && event.shiftKey && event.key.toLowerCase() === 'i') {
      event.preventDefault();
      if (!event.repeat && selectedItem) togglePreview();
      return;
    }
    if (
      (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) &&
      selectedItem &&
      !multiCount &&
      !clipboardStore.interactionPending
    ) {
      event.preventDefault();
      const bounds = document
        .getElementById('clip-item-' + selectedItem.id)
        ?.getBoundingClientRect();
      openMenu(selectedIndex, bounds?.left ?? 16, bounds?.bottom ?? 90);
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      hover.disarm();
      selectionStore.cancelUse();
      if (narrow && narrowOpen) togglePreview();
      else if (clipboardStore.newFavoriteOpen) {
        clipboardStore.resetNewFavoriteDraft();
        focusSearch();
      } else if (multiCount) {
        selectionStore.clearSelection();
      } else if (clipboardStore.searchQuery.trim() || clipboardStore.hasFilter) {
        void clipboardStore.clearSearch({ resetFilter: true });
        focusSearch();
      } else {
        void clipboardStore.hideQuickbar();
      }
      return;
    }
    const input = target.id === SEARCH_INPUT_ID;
    if (!input && target.closest('button, a, summary, input, textarea, select')) return;
    if (clipboardStore.interactionPending && event.key !== 'Enter' && !/^[1-9]$/.test(event.key))
      return;
    const switchPanelShortcut =
      (mod && (event.key === '[' || event.key === ']')) ||
      (event.ctrlKey && event.key === 'Tab') ||
      (event.altKey &&
        (event.key === 'ArrowLeft' || event.key === 'ArrowRight') &&
        !clipboardStore.searchQuery);

    if (switchPanelShortcut) {
      event.preventDefault();
      resetPanel(selectionStore.panel === 'recent' ? 'pinned' : 'recent');
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      hover.disarm();
      if (mod && event.shiftKey && selectionStore.panel === 'pinned' && selectedItem) {
        if (!canReorder) return;
        void clipboardStore
          .reorderPinned(selectedItem.id, event.key === 'ArrowUp' ? 'up' : 'down')
          .then(() => list?.revealSelection())
          .catch((error) => toastStore.add(userError(error), 'error'));
      } else {
        const delta = event.key === 'ArrowDown' ? 1 : -1;
        if (event.shiftKey && !mod) selectionStore.extendSelection(delta, displayItems);
        else selectionStore.move(delta, displayItems);
        list?.revealSelection();
        if (selectionStore.panel === 'recent' && selectedIndex >= displayItems.length - 10) {
          void clipboardStore.loadMoreRecent();
        }
      }
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (!event.repeat)
        void useSelection(
          mod ? 'opposite' : 'default',
          event.altKey ? !clipActions.takesPlainText : undefined
        );
    } else if (mod && !multiCount && /^[1-9]$/.test(event.key)) {
      event.preventDefault();
      if (!event.repeat) void useSelection('default', undefined, Number(event.key) - 1);
    } else if (mod && event.key.toLowerCase() === 'p') {
      event.preventDefault();
      if (multiCount) {
        void clipboardStore.batchTogglePin([...selectionStore.selectedIds]);
      } else if (selectedItem) {
        void clipboardStore.togglePin(selectedItem.id);
      }
    } else if (
      mod &&
      !event.repeat &&
      !(input && clipboardStore.searchQuery.length) &&
      ['Backspace', 'Delete'].includes(event.key)
    ) {
      event.preventDefault();
      if (multiCount) {
        void clipboardStore.batchDeleteItems([...selectionStore.selectedIds]);
      } else if (selectedItem) {
        void clipboardStore.deleteItem(selectedItem.id);
      }
    } else if (!input && !mod && !event.altKey && event.key.length === 1) {
      event.preventDefault();
      focusSearch();
      const search = document.getElementById(SEARCH_INPUT_ID) as HTMLInputElement;
      search.setRangeText(event.key, search.selectionStart ?? 0, search.selectionEnd ?? 0, 'end');
      search.dispatchEvent(new Event('input', { bubbles: true }));
    }
  }

  const visibleQuery = $derived(quickbarOpen ? clipboardStore.activeSearchQuery : '');
  $effect(() => {
    if (!visibleQuery) return;
    untrack(() => {
      if (!clipboardStore.searchError)
        recordUsage(clipboardStore.searchResults.length ? 'search' : 'emptySearch');
    });
  });

  const previewImage = $derived(
    quickbarOpen && showPreview && selectedItem?.contentType === 'image' ? selectedItem.id : null
  );
  $effect(() => {
    if (!previewImage) return;
    const timer = setTimeout(() => recordUsage('imagePreview'), 200);
    return () => clearTimeout(timer);
  });

  onMount(() => {
    document.documentElement.classList.add('quickbar-window');
    void clipboardStore.initialize().then(() => {
      if (clipboardStore.firstLaunch && localStorage.getItem('learned-firstUse') === null)
        localStorage.setItem('learned-firstUse', '0');
      if (clipboardStore.settingsLoaded) showNews = recordLaunch(clipboardStore.firstLaunch);
      void checkShortcuts(true);
    });
    focusSearch();
    const unlisteners: (() => void)[] = [];
    let disposed = false;
    for (const subscription of [
      listen('shortcut-failed', () => void checkShortcuts(true)),
      listen<{ panel?: QuickBarPanel }>('quickbar-opened', (event) => {
        quickbarOpen = true;
        menu = null;
        void checkShortcuts();
        hover.disarm();
        if (!prefersReducedMotion.current) {
          openAnimation?.cancel();
          openAnimation = quickbar.animate([{ opacity: 0.82 }, { opacity: 1 }], {
            duration: 90,
            easing: 'ease-out',
          });
        }
        const panel = event.payload?.panel === 'pinned' ? 'pinned' : 'recent';
        if (selectionStore.panel !== panel) selectionStore.cancelUse();
        if (clipboardStore.editingClipId && (narrow || previewEnabled)) {
          const targetId = clipboardStore.editingClipId;
          const inPinned = clipboardStore.pinnedItems.some((item) => item.id === targetId);
          const inRecent = clipboardStore.recentItems.some((item) => item.id === targetId);
          if ((panel === 'pinned' && inPinned) || (panel === 'recent' && (inRecent || inPinned))) {
            selectionStore.panel = panel;
            if (narrow) narrowOpen = true;
            selectionStore.selectedId = targetId;
            list?.revealSelection();
            clipboardStore.syncQuickbarPanel(panel);
            actionsOpen = false;
            return;
          }
        }
        if (clipboardStore.newFavoriteOpen && panel === 'pinned') {
          selectionStore.panel = 'pinned';
          clipboardStore.syncQuickbarPanel('pinned');
          actionsOpen = false;
          return;
        }
        resetPanel(panel);
      }),
      listen('confirm-clear-history', () => void clearHistory(), { target: 'main' }),
      listen<string>('app-icon-saved', (event) => appIconStore.invalidate(event.payload)),
      listen('quickbar-hidden', () => {
        windowPress = undefined;
        confirmStore.cancel();
        hover.disarm();
        quickbarOpen = false;
        tips.reset();
        menu = null;
        newsOpen = false;
        narrowOpen = false;
        list?.scrollToTop();
        actionsOpen = false;
      }),
    ])
      void subscription.then((stop) => (disposed ? stop() : unlisteners.push(stop)));
    return () => {
      hover.cancel();
      clearTimeout(previewTimer);
      disposed = true;
      unlisteners.forEach((stop) => stop());
      document.documentElement.classList.remove('quickbar-window');
    };
  });
</script>

<svelte:window
  oncontextmenu={contextMenu}
  onkeydowncapture={handleKey}
  onresize={() => (viewportWidth = window.innerWidth)}
  onpointermove={handleWindowPointerMove}
  onlostpointercapture={(event) => {
    if (windowPress?.pointerId === event.pointerId) windowPress = undefined;
  }}
  ondblclick={handleWindowDoubleClick}
  onpointerdown={handleWindowPointerDown}
  onfocus={() => fileRefresh++}
  onfocusin={handleWindowFocusIn}
/>

<div
  bind:this={quickbar}
  role="presentation"
  onpointerenter={hover.disarm}
  class="quickbar-panel relative flex h-screen flex-col overflow-hidden rounded-xl"
>
  {#if clipboardStore.onboardingCompleted}
    <PermissionCheck />
    {#each shortcutFailures as key (key)}
      <div class="mx-3 mt-2 flex items-center justify-between text-xs" role="alert">
        {i18n.format(labels.shortcutProblem, {
          shortcut: shortcutLabel(
            key === 'globalShortcut'
              ? clipboardStore.globalShortcut
              : (clipboardStore.pinnedShortcut ?? '')
          ),
        })}
        <Button size="sm" variant="outline" onclick={() => openSettings(key)}>
          {guideText.changeShortcut}
        </Button>
      </div>
    {/each}
  {:else}
    <Onboarding
      {shortcutFailed}
      onChangeShortcut={() => openSettings('globalShortcut')}
      onDone={() => void tick().then(focusSearch)}
    />
  {/if}

  <header class="qb-header flex flex-none items-center gap-2 px-3 py-1.5" inert={onboardingOpen}>
    <div class="min-w-0 flex-1">
      <SearchBar
        activeId={selectedVisible ? selectedItem?.id : undefined}
        expanded={displayItems.length > 0}
      />
    </div>
    <div class="qb-tabs flex h-8 flex-none gap-0.5 rounded-lg p-0.5" aria-label={t.switchPanel}>
      <button
        type="button"
        class="rounded-md px-2.5 text-xs font-medium"
        aria-pressed={selectionStore.panel === 'recent'}
        onclick={() => resetPanel('recent')}
      >
        {t.history}
      </button>
      <button
        type="button"
        class="flex items-center gap-1.5 rounded-md px-2.5 text-xs font-medium"
        aria-pressed={selectionStore.panel === 'pinned'}
        onclick={() => resetPanel('pinned')}
      >
        <span>{t.pinned}</span>
        {#if clipboardStore.pinnedItems.length > 0}
          <span
            class="text-[11px] font-normal tabular-nums text-muted-foreground"
            data-pinned-count
          >
            {clipboardStore.pinnedItems.length}
          </span>
        {/if}
      </button>
    </div>
  </header>

  <QuickBarToolbar
    {displayItems}
    {mergeCount}
    {openNewPinned}
    onLearn={tips.learn}
    onFilter={(filter) => {
      clipboardStore.setFilter(filter);
      list?.scrollToTop();
    }}
  />

  {#if !onboardingOpen && !clipboardStore.capturePaused}
    <Announcement
      quickbar
      active={quickbarOpen && !menu && !actionsOpen && !newsOpen && !confirmStore.open}
      notices={clipboardStore.update?.config?.announcements}
    />
  {/if}
  {#if clipboardStore.capturePaused}
    <div
      class="flex items-center justify-between border-b px-4 py-1 text-xs"
      inert={onboardingOpen}
      role="status"
    >
      {t.capturePausedNotice}
      <button
        type="button"
        class="px-2 py-1 font-medium text-primary hover:underline"
        disabled={recordingBusy}
        onclick={() => changeRecording(false)}
      >
        {labels.resume}
      </button>
    </div>
  {/if}
  {#if clipActions.useNotice}
    <p
      class="border-b border-border px-4 py-1.5 text-xs text-muted-foreground"
      role="status"
      inert={onboardingOpen}
    >
      {clipActions.useNotice}
    </p>
  {/if}

  <div
    class="qb-body relative grid min-h-0 flex-1"
    class:resizing
    class:split={showPreview && !narrow}
    inert={onboardingOpen}
  >
    <main inert={narrow && showPreview} class="flex min-w-0 flex-1 flex-col py-1.5">
      <ClipList
        bind:this={list}
        {displayItems}
        {selectedIndex}
        {canReorder}
        {shortcutFailed}
        {focusSearch}
        {openNewPinned}
        onShowRecent={() => resetPanel('recent')}
        onScroll={hover.cancel}
      />
    </main>

    {#if showPreview}
      <aside class="qb-preview min-w-0 overflow-hidden {narrow ? 'absolute inset-0 z-10' : ''}">
        <ClipPreview
          bind:this={preview}
          {narrow}
          {multiCount}
          {mergeCount}
          {activeTip}
          onLearn={tips.learn}
          onTip={tips.suggestPreview}
          onBack={togglePreview}
          onUseSelection={() => void useSelection()}
          item={selectedItem}
          onFilterSource={(app) => {
            clipboardStore.setFilter(clipboardStore.filter, app);
            list?.scrollToTop();
            focusSearch();
          }}
        />
      </aside>
    {/if}
  </div>

  {#if menu && menu.id === selectedItem?.id && !clipboardStore.interactionPending}
    <button
      type="button"
      class="fixed inset-0 z-40"
      tabindex="-1"
      aria-label={t.close}
      onmousedown={(event) => event.preventDefault()}
      onclick={closeMenu}
    ></button>
    <ClipMenu
      item={selectedItem}
      x={menu.x}
      y={menu.y}
      close={closeMenu}
      preview={showDetail}
      onEditLabel={editLabel}
      learn={tips.learn}
    />
  {/if}
  {#if newsOpen}<WhatsNew onClose={acknowledgeNews} />{/if}
  <footer
    class="qb-footer relative flex flex-none items-center justify-between gap-3 px-3.5 py-2 text-[11px] text-muted-foreground"
    inert={onboardingOpen}
  >
    <QuickBarHints
      {activeTip}
      onLearn={tips.learn}
      {editing}
      {labelEditorVisible}
      {selectedItem}
      counts={{ selected: multiCount, mergeable: mergeCount, images: selectedImageCount }}
      backToList={narrow && showPreview}
    />

    <div class="flex flex-none items-center gap-1">
      {#if clipboardStore.update?.latestVersion}
        <button
          type="button"
          class="rounded-md px-1.5 py-0.5 font-medium text-primary hover:bg-accent"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => openSettings('about')}
        >
          {clipboardStore.update.readyToRestart
            ? labels.restart
            : clipboardStore.update.progress != null
              ? t.installing
              : i18n.format(t.newVersionBadge, { version: clipboardStore.update.latestVersion })}
        </button>
      {:else if showNews}
        <button
          type="button"
          class="px-1.5 py-1 font-medium text-primary hover:underline"
          onclick={() => (newsOpen = true)}
        >
          {guideText.whatsNew}
        </button>
      {/if}
      <span class="px-1.5 tabular-nums">
        {displayItems.length}{clipboardStore.searchHasMore ||
        (!clipboardStore.activeSearchQuery &&
          selectionStore.panel === 'recent' &&
          clipboardStore.hasMoreRecent)
          ? '+'
          : ''}
      </span>
      <button
        type="button"
        class="qb-footer-icon flex h-7 w-7 items-center justify-center rounded-md"
        title={t.previewToggle}
        aria-label={t.previewToggle}
        disabled={!selectedItem}
        aria-pressed={showPreview}
        onmousedown={(event) => event.preventDefault()}
        onclick={togglePreview}
      >
        <PanelRight class="h-4 w-4" />
      </button>

      <div bind:this={actionsContainer} data-actions class="relative">
        <button
          type="button"
          class="qb-footer-icon flex h-7 w-7 items-center justify-center rounded-md"
          title={t.actions}
          aria-label={t.actions}
          aria-expanded={actionsOpen}
          aria-haspopup="menu"
          onclick={() => {
            actionsOpen = !actionsOpen;
            if (actionsOpen)
              void tick().then(() =>
                actionsContainer?.querySelector<HTMLButtonElement>('[role=menuitem]')?.focus()
              );
          }}
        >
          <MoreHorizontal class="h-4 w-4" />
        </button>

        {#if actionsOpen}
          <QuickBarMenu {openNewPinned} {changeRecording} {clearHistory} {recordingBusy} />
        {/if}
      </div>

      <button
        type="button"
        class="qb-footer-icon flex h-7 w-7 items-center justify-center rounded-md"
        title={t.settings}
        aria-label={t.settings}
        onclick={() => openSettings()}
      >
        <Settings class="h-4 w-4" />
      </button>
    </div>
  </footer>
</div>
