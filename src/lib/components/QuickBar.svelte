<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { guide } from '$lib/i18n/guide';
  import WhatsNew from './WhatsNew.svelte';
  import ClipMenu from './ClipMenu.svelte';
  import { getAbortSignal, onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { selectionStore, type QuickBarPanel } from '$lib/stores/selection.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { handleMenuKey } from '$lib/utils/menu-keyboard';
  import { createQuickbarTips, finishTip } from '$lib/utils/quickbar-tips.svelte';
  import { acknowledgeFeatures, recordLaunch } from '$lib/utils/feature-history';
  import { SEARCH_INPUT_ID, ONBOARDING_START_ID, ROW_HEIGHT_REM } from '$lib/constants';
  import type { ClipFilter, PasteMode } from '$lib/types';
  import SearchBar from '$lib/components/SearchBar.svelte';
  import ClipboardItem from '$lib/components/ClipboardItem.svelte';
  import ClipPreview from '$lib/components/ClipPreview.svelte';
  import NewFavoriteForm from '$lib/components/NewFavoriteForm.svelte';
  import PermissionCheck from '$lib/components/PermissionCheck.svelte';
  import Onboarding from '$lib/components/Onboarding.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import {
    ClipboardList,
    Lightbulb,
    Loader2,
    MoreHorizontal,
    PanelRight,
    Star,
    Plus,
    Search,
    Settings,
    Trash2,
    X,
  } from 'lucide-svelte';

  const t = $derived(i18n.t);
  const onboardingOpen = $derived(!clipboardStore.onboardingCompleted);
  const enterKey = shortcutLabel('Enter');
  const displayItems = $derived(
    selectionStore.panel === 'pinned'
      ? clipboardStore.pinnedDisplayItems
      : clipboardStore.recentDisplayItems
  );
  const selectedIndex = $derived(selectionStore.index(displayItems));
  const selectedItem = $derived(displayItems[selectedIndex]);
  const displayError = $derived(
    clipboardStore.activeSearchQuery.trim()
      ? clipboardStore.searchError
      : clipboardStore.historyError
  );

  const filterOptions = $derived<{ id: ClipFilter; label: string }[]>([
    { id: 'all', label: t.filterAll },
    { id: 'text', label: t.filterText },
    { id: 'image', label: t.filterImage },
    { id: 'files', label: t.filterFiles },
    { id: 'link', label: t.filterLink },
  ]);

  let resultsScroller: HTMLDivElement | undefined = $state();
  let actionsOpen = $state(false);
  let actionsContainer: HTMLDivElement | undefined = $state();

  let hoverSelectArmed = false;
  let directionX = 0;
  let directionY = 0;
  let lastMove = 0;
  let pointerX = 0;
  let pointerY = 0;
  let disarmedX = 0;
  let disarmedY = 0;

  let scrollTop = $state(0);
  let viewportHeight = $state(440);
  let viewportWidth = $state(window.innerWidth);
  let resizing = $state(false);
  let previewTimer: ReturnType<typeof setTimeout>;
  let previewEnabled = $state(localStorage.getItem('preview-enabled') !== 'false');
  let narrowOpen = $state(false);
  const narrow = $derived(viewportWidth < 620);
  const showPreview = $derived(!!selectedItem && (narrow ? narrowOpen : previewEnabled));
  let rowHeight = $state(ROW_HEIGHT_REM * 16);
  const OVERSCAN = 5;
  const startIndex = $derived(
    Math.max(0, Math.min(displayItems.length - 1, Math.floor(scrollTop / rowHeight) - OVERSCAN))
  );
  const endIndex = $derived(
    Math.min(displayItems.length, Math.ceil((scrollTop + viewportHeight) / rowHeight) + OVERSCAN)
  );
  const visibleItems = $derived(displayItems.slice(startIndex, endIndex));
  const labelEditorVisible = $derived(
    !!clipboardStore.editingLabelId &&
      visibleItems.some((item) => item.id === clipboardStore.editingLabelId)
  );
  const editing = $derived(
    labelEditorVisible ||
      clipboardStore.newFavoriteOpen ||
      (showPreview && selectedItem?.id === clipboardStore.editingClipId)
  );
  const selectedVisible = $derived(selectedIndex >= startIndex && selectedIndex < endIndex);
  const multiCount = $derived(selectionStore.selectedIds.size);
  const selectedImageCount = $derived(
    displayItems.filter(
      (item) => item.contentType === 'image' && selectionStore.selectedIds.has(item.id)
    ).length
  );
  const mergeCount = $derived(multiCount - selectedImageCount);
  const selectionOrder = $derived.by(() => {
    const positions = new Map<string, number>();
    if (multiCount > 1) {
      for (const id of selectionStore.selectedIds) {
        positions.set(id, positions.size + 1);
      }
    }
    return positions;
  });
  $effect(() => {
    if (clipboardStore.interactionPending || !multiCount) return;
    const available = new Set(displayItems.map((item) => item.id));
    for (const id of selectionStore.selectedIds) {
      if (!available.has(id)) selectionStore.selectedIds.delete(id);
    }
  });
  const selectedAllPinned = $derived(
    multiCount > 0 &&
      displayItems.every((item) => item.isPinned || !selectionStore.selectedIds.has(item.id))
  );

  let lastQuery = clipboardStore.activeSearchQuery;
  $effect(() => {
    const query = clipboardStore.activeSearchQuery;
    if (query !== lastQuery) {
      lastQuery = query;
      disarmHover();
      scrollTop = 0;
      if (resultsScroller) resultsScroller.scrollTop = 0;
    }
  });

  $effect.pre(() => {
    const removed = clipboardStore.lastDeleted;
    if (!removed || prefersReducedMotion.current || !resultsScroller) return;
    const row = document.getElementById('clip-item-' + removed.id);
    if (!row) return;
    const following: Element[] = [];
    for (
      let node = row.nextElementSibling;
      node?.matches('.clip-row');
      node = node.nextElementSibling
    )
      following.push(node);
    const height = row.offsetHeight;
    void tick().then(() => {
      for (const node of following) {
        if (!node.isConnected) continue;
        node.getAnimations().forEach((animation) => animation.cancel());
        node.animate([{ transform: `translateY(${height}px)` }, { transform: 'translateY(0)' }], {
          duration: 130,
          easing: 'ease-out',
        });
      }
    });
  });

  let lastSelectedIndex = 0;
  $effect(() => {
    if (selectedItem?.id === selectionStore.selectedId) lastSelectedIndex = selectedIndex;
  });
  $effect(() => {
    if (selectionStore.selectedId && selectedItem?.id !== selectionStore.selectedId) {
      selectionStore.setSelectedIndex(lastSelectedIndex, displayItems);
      revealSelection();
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
    disarmHover();
    narrowOpen = false;
    const changed = selectionStore.panel !== panel;
    selectionStore.reset(panel);
    clipboardStore.syncQuickbarPanel(panel);
    clipboardStore.setFilter('all', null, changed);
    actionsOpen = false;
    if (panel === 'recent') clipboardStore.resetRecentPagination();
    if (resultsScroller) resultsScroller.scrollTop = 0;
    scrollTop = 0;
    focusSearch();
  }

  function revealSelection() {
    if (!resultsScroller) return;
    const top = selectionStore.index(displayItems) * rowHeight;
    const next = Math.max(top + rowHeight - viewportHeight, Math.min(scrollTop, top));
    resultsScroller.scrollTop = next;
    scrollTop = next;
  }

  function select(index: number) {
    selectionStore.setSelectedIndex(index, displayItems);
  }

  function observeScroller(element: HTMLDivElement) {
    const observer = new ResizeObserver(() => {
      viewportHeight = element.clientHeight;
      rowHeight = parseFloat(getComputedStyle(document.documentElement).fontSize) * ROW_HEIGHT_REM;
    });
    observer.observe(element);
    observer.observe(document.documentElement);
    return () => observer.disconnect();
  }

  function handleScroll() {
    clearTimeout(hoverTimer);
    if (!resultsScroller) return;
    scrollTop = resultsScroller.scrollTop;
    if (
      selectionStore.panel === 'recent' &&
      resultsScroller.scrollHeight - scrollTop < viewportHeight * 3
    ) {
      void clipboardStore.loadMoreRecent();
    }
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
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;
  let openAnimation: Animation | undefined;
  const tips = createQuickbarTips(() => ({
    enabled:
      quickbarOpen &&
      clipboardStore.settingsLoaded &&
      !onboardingOpen &&
      !confirmStore.open &&
      !clipboardStore.isUsing &&
      !clipboardStore.interactionPending &&
      !!selectedItem &&
      !menu &&
      !actionsOpen &&
      !newsOpen,
    multiCount,
    firstUse:
      !clipboardStore.used &&
      !editing &&
      (clipboardStore.firstLaunch || localStorage.getItem('learned-firstUse') !== null),
    favorite: !!selectedItem?.isPinned && !editing,
    richText: !!selectedItem?.hasHtml && !editing,
  }));
  const activeTip = $derived(tips.active);
  const tipText = $derived.by(() => {
    if (activeTip === 'firstUse')
      return clipboardStore.autoPaste ? labels.firstPaste : labels.firstCopy;
    if (activeTip === 'format')
      return shortcutLabel('Alt+Enter') + ' ' + clipboardStore.alternateFormatLabel;
    if (activeTip === 'sequence')
      return i18n.format(labels.sequence, { key: shortcutLabel('CommandOrControl+V') });
    return activeTip ? labels[activeTip] : '';
  });
  $effect(() => {
    if (clipboardStore.used) finishTip('firstUse');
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
    if (!showPreview && !menu) clipboardStore.clearFileStatus();
    if (!fileItem) return;
    const id = fileItem.id;
    void fileRefresh;
    const signal = getAbortSignal();
    const timer = setTimeout(() => void clipboardStore.checkFiles(id, signal), 80);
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

  async function copyExample() {
    try {
      await invoke('copy_example');
      focusSearch();
    } catch (error) {
      toastStore.add(userError(error, 'copyFailed'), 'error');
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
    disarmHover();
    select(index);
    menu = { id: item.id, x, y };
    fileRefresh++;
  }

  function editLabel() {
    narrowOpen = false;
    revealSelection();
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
    disarmHover();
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

  function handlePointerMove(event: PointerEvent) {
    if (event.timeStamp - lastMove > 90) {
      directionX = 0;
      directionY = 0;
    }
    lastMove = event.timeStamp;
    directionX = directionX * 0.6 + event.clientX - pointerX;
    directionY = directionY * 0.6 + event.clientY - pointerY;
    pointerX = event.clientX;
    pointerY = event.clientY;
    clearTimeout(hoverTimer);
    if (
      event.pointerType !== 'mouse' ||
      actionsOpen ||
      menu ||
      clipboardStore.interactionPending ||
      editing
    )
      return;
    if (!hoverSelectArmed) {
      if (Math.hypot(pointerX - disarmedX, pointerY - disarmedY) <= 6) return;
      hoverSelectArmed = true;
    }
    const row = (event.target as HTMLElement).closest<HTMLElement>('.clip-row');
    if (!row) return;
    const index = Number(row.getAttribute('aria-rowindex')) - 1;
    if (index === selectedIndex) return;
    if (showPreview && directionX > 0 && directionX >= Math.abs(directionY) * 0.3) {
      const id = displayItems[index]?.id;
      hoverTimer = setTimeout(() => {
        if (
          row.matches(':hover') &&
          id === displayItems[index]?.id &&
          !clipboardStore.interactionPending &&
          !editing
        )
          select(index);
      }, 140);
    } else select(index);
  }

  function disarmHover() {
    clearTimeout(hoverTimer);
    lastMove = 0;
    hoverSelectArmed = false;
    disarmedX = pointerX;
    disarmedY = pointerY;
  }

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
    if (clipboardStore.isUsing) return;
    disarmHover();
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
      if (mergeCount) await clipboardStore.useSelectedClips(mode);
    } else {
      const item =
        slot === undefined && selected.length === 1
          ? displayItems.find((clip) => clip.id === selected[0])
          : displayItems[slot ?? selectionStore.index(displayItems)];
      if (item && !clipboardStore.fileMissing(item.id))
        await clipboardStore.useClip(item, mode, { plain });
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

  function handleWindowPointerDown(event: PointerEvent) {
    clearTimeout(hoverTimer);
    pointerX = event.clientX;
    pointerY = event.clientY;
    if (actionsOpen && actionsContainer && !actionsContainer.contains(event.target as Node)) {
      actionsOpen = false;
    }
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
      disarmHover();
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
      disarmHover();
      if (mod && event.shiftKey && selectionStore.panel === 'pinned' && selectedItem) {
        void clipboardStore
          .reorderPinned(selectedItem.id, event.key === 'ArrowUp' ? 'up' : 'down')
          .then(revealSelection)
          .catch((error) => toastStore.add(userError(error), 'error'));
      } else {
        const delta = event.key === 'ArrowDown' ? 1 : -1;
        if (event.shiftKey && !mod) selectionStore.extendSelection(delta, displayItems);
        else selectionStore.move(delta, displayItems);
        revealSelection();
        if (selectionStore.panel === 'recent' && selectedIndex >= displayItems.length - 10) {
          void clipboardStore.loadMoreRecent();
        }
      }
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (!event.repeat)
        void useSelection(
          mod ? 'opposite' : 'default',
          event.altKey ? !clipboardStore.takesPlainText : undefined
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
        disarmHover();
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
        confirmStore.cancel();
        disarmHover();
        quickbarOpen = false;
        tips.reset();
        menu = null;
        newsOpen = false;
        narrowOpen = false;
        scrollTop = 0;
        actionsOpen = false;
      }),
    ])
      void subscription.then((stop) => (disposed ? stop() : unlisteners.push(stop)));
    return () => {
      clearTimeout(hoverTimer);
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
  onpointermove={handlePointerMove}
  onpointerdown={handleWindowPointerDown}
  onfocus={() => fileRefresh++}
  onfocusin={handleWindowFocusIn}
/>

<div
  bind:this={quickbar}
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

  <div
    class="qb-filter-bar flex flex-none items-center justify-between gap-2 px-3 py-1.5"
    inert={onboardingOpen}
  >
    {#if multiCount}
      <div class="flex min-w-0 flex-1 flex-wrap items-center gap-1 text-xs">
        <span class="font-medium text-foreground">
          {i18n.format(t.selectedCount, { n: multiCount })}
        </span>
        {#if multiCount >= 2}
          <button
            type="button"
            class="rounded-md bg-primary px-2 py-0.5 text-[11px] font-medium text-primary-foreground hover:opacity-90 disabled:opacity-45"
            disabled={!mergeCount || clipboardStore.interactionPending || clipboardStore.isUsing}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => void clipboardStore.useSelectedClips('default')}
          >
            {clipboardStore.autoPaste ? t.mergePaste : t.mergeCopy}
          </button>
          <button
            type="button"
            class="rounded-md px-2 py-0.5 text-[11px] font-medium hover:bg-accent disabled:opacity-45"
            disabled={clipboardStore.interactionPending || clipboardStore.isUsing}
            aria-label={t.sequence}
            title={i18n.format(t.sequenceHint, { key: shortcutLabel('CommandOrControl+V') })}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => {
              void clipboardStore.startSequence().then((started) => {
                if (started) tips.learn('sequence');
              });
            }}
          >
            {t.sequence}
          </button>
        {/if}
        <button
          type="button"
          class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium text-muted-foreground hover:bg-accent hover:text-foreground"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => void clipboardStore.batchTogglePin([...selectionStore.selectedIds])}
        >
          <Star class="h-3 w-3 {selectedAllPinned ? 'qb-pin-text fill-current' : ''}" />
          {selectedAllPinned ? t.batchUnpin : t.batchPin}
        </button>
        <button
          type="button"
          class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium text-destructive hover:bg-destructive/10"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => void clipboardStore.batchDeleteItems([...selectionStore.selectedIds])}
        >
          <Trash2 class="h-3 w-3" />
          {t.deleteSelected}
        </button>
      </div>
      <button
        type="button"
        class="rounded-md px-2 py-0.5 text-[11px] text-muted-foreground hover:bg-accent hover:text-foreground"
        onmousedown={(event) => event.preventDefault()}
        onclick={() => selectionStore.clearSelection()}
      >
        {t.cancel}
      </button>
    {:else}
      <div class="flex min-w-0 items-center gap-2" role="group" aria-label={t.filterByType}>
        {#each filterOptions as opt (opt.id)}
          <button
            type="button"
            class="qb-filter-pill px-1.5 py-0.5 text-[11px] font-medium"
            aria-pressed={clipboardStore.filter === opt.id}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => {
              clipboardStore.setFilter(opt.id);
              scrollTop = 0;
              if (resultsScroller) resultsScroller.scrollTop = 0;
            }}
          >
            {opt.label}
          </button>
        {/each}
        {#if clipboardStore.sourceApp}
          <button
            type="button"
            class="qb-filter-pill inline-flex min-w-0 items-center gap-1 px-1.5 py-0.5 text-[11px] font-medium"
            aria-label={i18n.format(t.clearSourceFilter, { app: clipboardStore.sourceApp })}
            title={i18n.format(t.clearSourceFilter, { app: clipboardStore.sourceApp })}
            onmousedown={(event) => event.preventDefault()}
            onclick={() => clipboardStore.setFilter(clipboardStore.filter, null)}
          >
            <span class="truncate">{clipboardStore.sourceApp}</span><X class="h-3 w-3 flex-none" />
          </button>
        {/if}
      </div>
      {#if selectionStore.panel === 'pinned' && !clipboardStore.newFavoriteOpen && (displayItems.length || clipboardStore.hasFilter)}
        <button
          type="button"
          class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium text-muted-foreground hover:bg-accent hover:text-foreground"
          onmousedown={(event) => event.preventDefault()}
          onclick={openNewPinned}
        >
          <Plus class="h-3 w-3" />
          {t.newPinned}
        </button>
      {/if}
    {/if}
  </div>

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
  {#if clipboardStore.useNotice}
    <p
      class="border-b border-border px-4 py-1.5 text-xs text-muted-foreground"
      role="status"
      inert={onboardingOpen}
    >
      {clipboardStore.useNotice}
    </p>
  {/if}

  <div
    class="qb-body relative grid min-h-0 flex-1"
    class:resizing
    class:split={showPreview && !narrow}
    inert={onboardingOpen}
  >
    <main inert={narrow && showPreview} class="flex min-w-0 flex-1 flex-col py-1.5">
      {#if clipboardStore.newFavoriteOpen}
        <NewFavoriteForm
          onCreated={(id) => {
            selectionStore.selectedId = id;
            focusSearch();
          }}
          onCancel={focusSearch}
        />
      {/if}

      {#if (clipboardStore.isLoading || clipboardStore.interactionPending) && !displayItems.length}
        <div class="flex flex-1 items-center justify-center gap-2 text-sm text-muted-foreground">
          <span class="qb-wait inline-flex items-center gap-2">
            <Loader2 class="h-4 w-4 animate-spin" />{t.loading}
          </span>
        </div>
      {:else if !displayItems.length && !clipboardStore.newFavoriteOpen}
        <div
          class="flex flex-1 flex-col items-center justify-center gap-2.5 p-5 text-center text-sm text-muted-foreground"
        >
          {#if !displayError && !clipboardStore.hasFilter && !clipboardStore.activeSearchQuery && selectionStore.panel === 'recent'}
            <ClipboardList class="h-7 w-7 opacity-60" />
          {:else}
            <Search class="h-7 w-7 opacity-60" />
          {/if}
          {#if displayError}
            <p role="alert" class="cursor-text select-text">{displayError}</p>
            <Button
              variant="outline"
              size="sm"
              onclick={() =>
                clipboardStore.activeSearchQuery
                  ? clipboardStore.search(clipboardStore.activeSearchQuery)
                  : clipboardStore.loadHistory()}
            >
              {t.recheck}
            </Button>
          {:else if clipboardStore.hasFilter}
            <p>{t.noFilterResults}</p>
            <Button variant="ghost" size="sm" onclick={() => clipboardStore.setFilter('all', null)}>
              {t.showAll}
            </Button>
          {:else if !clipboardStore.activeSearchQuery && selectionStore.panel === 'recent'}
            <p class="font-medium text-foreground">{t.noClipboardHistory}</p>
            {#if clipboardStore.firstLaunch && !clipboardStore.used && !clipboardStore.capturePaused}
              <p>{labels.first}</p>
              {#if !shortcutFailed}<p class="-mt-1 text-xs">
                  {i18n.format(labels.back, {
                    shortcut: shortcutLabel(clipboardStore.globalShortcut),
                  })}
                </p>{/if}
              <Button variant="outline" size="sm" onclick={copyExample}>{labels.sample}</Button>
            {:else if !clipboardStore.capturePaused}
              <p class="-mt-1 text-xs">{t.emptyHistoryHint}</p>
            {/if}
          {:else}
            <p>
              {clipboardStore.activeSearchQuery ? t.noSearchResults : t.noPinnedItems}
            </p>
            {#if selectionStore.panel === 'pinned'}
              <div class="flex items-center gap-2">
                <Button variant="outline" size="sm" onclick={openNewPinned}>
                  <Plus class="mr-1 h-3.5 w-3.5" />{t.newPinned}
                </Button>
                {#if clipboardStore.recentDisplayItems.length}
                  <Button variant="ghost" size="sm" onclick={() => resetPanel('recent')}>
                    {t.history}
                  </Button>
                {/if}
              </div>
            {/if}
          {/if}
        </div>
      {:else if displayItems.length}
        <div
          id="clipboard-results"
          role="grid"
          aria-rowcount={displayItems.length}
          aria-colcount={multiCount ? 2 : 3}
          aria-label={selectionStore.panel === 'pinned' ? t.pinned : t.history}
          aria-multiselectable="true"
          aria-busy={clipboardStore.interactionPending}
          bind:this={resultsScroller}
          {@attach observeScroller}
          class="min-h-0 flex-1 overflow-y-auto px-2"
          onscroll={handleScroll}
        >
          <div style:height={`${startIndex * rowHeight}px`} aria-hidden="true"></div>
          {#each visibleItems as item, index (item.id)}
            {@const position = startIndex + index}
            <ClipboardItem
              {item}
              selected={position === selectedIndex}
              multiSelected={selectionStore.selectedIds.has(item.id)}
              multiSelecting={multiCount > 0}
              selectionPosition={selectionOrder.get(item.id)}
              showReorder={selectionStore.panel === 'pinned' && !clipboardStore.activeSearchQuery}
              canMoveUp={position > 0}
              canMoveDown={position < displayItems.length - 1}
              searchQuery={clipboardStore.activeSearchQuery}
              slotLabel={!multiCount && position < 9
                ? shortcutLabel(`CommandOrControl+${position + 1}`)
                : null}
              {position}
              onSelect={() => select(position)}
              onToggleSelect={() => selectionStore.toggleSelected(item.id)}
              onExtendSelect={() => selectionStore.extendTo(item.id, displayItems)}
              onUse={() => clipboardStore.useClip(item)}
              onReorder={(direction) =>
                void clipboardStore
                  .reorderPinned(item.id, direction)
                  .catch((error) => toastStore.add(userError(error), 'error'))}
            />
          {/each}
          <div
            style:height={`${(displayItems.length - endIndex) * rowHeight}px`}
            aria-hidden="true"
          ></div>
        </div>
      {/if}
      {#if clipboardStore.searchHasMore}
        <p class="px-3 py-1 text-xs text-muted-foreground" role="status">{t.searchLimit}</p>
      {/if}
    </main>

    {#if showPreview}
      <aside class="qb-preview min-w-0 overflow-hidden {narrow ? 'absolute inset-0 z-10' : ''}">
        <ClipPreview
          bind:this={preview}
          {narrow}
          {multiCount}
          {mergeCount}
          {activeTip}
          missingFiles={clipboardStore.missingIndices(selectedItem.id)}
          onLearn={tips.learn}
          onTip={tips.suggestPreview}
          onBack={togglePreview}
          onUseSelection={() => void useSelection()}
          item={selectedItem}
          onFilterSource={(app) => {
            clipboardStore.setFilter(clipboardStore.filter, app);
            if (resultsScroller) resultsScroller.scrollTop = 0;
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
    <div class="min-w-0" class:truncate={!activeTip} aria-live="polite">
      {#if clipboardStore.isUsing}
        {t.loading}
      {:else if activeTip}
        {@const tip = activeTip}
        <div class="flex items-center gap-2 text-xs text-foreground">
          <Lightbulb class="h-4 w-4 shrink-0 text-[var(--pin-accent)]" />
          <span>
            {tipText}
            {#if tip === 'sequence' && selectedImageCount}
              · {i18n.format(t.mergeImagesSkipped, { n: selectedImageCount })}
            {/if}
          </span>
          <button
            type="button"
            class="shrink-0 rounded px-1.5 py-1 font-medium text-primary hover:bg-accent"
            onmousedown={(event) => event.preventDefault()}
            onclick={() => tips.learn(tip)}
          >
            {guideText.gotIt}
          </button>
        </div>
      {:else if editing}
        {#if !labelEditorVisible}<kbd class="kbd-keycap">
            {shortcutLabel('CommandOrControl+Enter')}
          </kbd>{:else}<kbd class="kbd-keycap">{enterKey}</kbd>{/if}
        {t.save} <kbd class="kbd-keycap">Esc</kbd>
        {t.cancel}
      {:else if multiCount === 1}
        {i18n.format(t.selectedCount, { n: 1 })} · {enterKey}
        {clipboardStore.autoPaste ? t.paste : t.copy}
      {:else if multiCount >= 2}
        {i18n.format(t.selectedCount, { n: multiCount })}
        {#if mergeCount}
          · {enterKey} {clipboardStore.autoPaste ? t.mergePasteHint : t.mergeCopyHint}
        {/if}
        {#if selectedImageCount}
          · {i18n.format(t.mergeImagesSkipped, { n: selectedImageCount })}
        {/if}
        · Esc {narrow && showPreview ? labels.backToList : t.cancel}
      {:else}
        <span class="inline-flex items-center gap-3">
          {#if clipboardStore.searchQuery || clipboardStore.hasFilter}<span>
              ↑↓ {labels.select}
            </span>{/if}
          {#if selectedItem}
            <span>
              <kbd class="kbd-keycap">{enterKey}</kbd>
              {clipboardStore.autoPaste ? t.paste : t.copy}
            </span>
            {#if selectedItem.hasHtml}
              <span>
                <kbd class="kbd-keycap">{shortcutLabel('Alt+Enter')}</kbd>
                {clipboardStore.alternateFormatLabel}
              </span>
            {:else}
              <span>
                <kbd class="kbd-keycap">{shortcutLabel('CommandOrControl+Enter')}</kbd>
                {clipboardStore.autoPaste ? t.copy : t.paste}
              </span>
            {/if}
            {#if !clipboardStore.searchQuery && !clipboardStore.hasFilter}<span>
                <kbd class="kbd-keycap">{shortcutLabel('CommandOrControl+P')}</kbd>
                {selectedItem.isPinned ? t.unpin : t.pin}
              </span>{/if}
          {/if}
          <span>
            <kbd class="kbd-keycap">Esc</kbd>
            {narrow && showPreview
              ? labels.backToList
              : clipboardStore.searchQuery || clipboardStore.hasFilter
                ? labels.clearSearch
                : t.close}
          </span>
        </span>
      {/if}
    </div>

    <div class="flex flex-none items-center gap-1">
      {#if clipboardStore.updateVersion}
        <button
          type="button"
          class="rounded-md px-1.5 py-0.5 font-medium text-primary hover:bg-accent"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => openSettings('about')}
        >
          {clipboardStore.updateReady
            ? labels.restart
            : clipboardStore.installing
              ? t.installing
              : i18n.format(t.newVersionBadge, { version: clipboardStore.updateVersion })}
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
          <div
            role="menu"
            class="qb-popover-panel absolute max-h-[calc(100vh-4rem)] overflow-auto bottom-9 right-0 z-30 flex w-64 flex-col gap-1 rounded-xl border border-border bg-card p-2 text-card-foreground shadow-xl"
          >
            <button
              type="button"
              role="menuitem"
              class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium text-foreground transition-colors hover:bg-accent"
              onclick={openNewPinned}
            >
              <Plus class="h-3.5 w-3.5 text-primary" />
              {t.newPinnedTitle}
            </button>
            <button
              type="button"
              role="menuitem"
              class="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-xs font-medium hover:bg-accent"
              disabled={recordingBusy}
              onclick={() => changeRecording(!clipboardStore.capturePaused)}
            >
              {clipboardStore.capturePaused ? labels.resume : labels.pause}
              <span class="text-muted-foreground">{shortcutLabel('CommandOrControl+Shift+P')}</span>
            </button>
            <button
              type="button"
              role="menuitem"
              class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium text-destructive transition-colors hover:bg-destructive/10"
              disabled={clipboardStore.isUsing || clipboardStore.isSearchPending}
              onclick={clearHistory}
            >
              <Trash2 class="h-3.5 w-3.5" />
              {t.clearNonPinned}
            </button>
            <div
              class="mt-1 border-t border-border px-2 pt-2 text-[11px] leading-relaxed text-muted-foreground"
            >
              <div
                class="mb-1 text-[10px] font-semibold uppercase tracking-wide text-foreground/70"
              >
                {t.shortcutsTitle}
              </div>
              <div class="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5">
                <span class="font-mono text-foreground/80">
                  {shortcutLabel('CommandOrControl+1–9')}
                </span><span>{t.slot}</span>
                <span class="font-mono text-foreground/80">
                  {shortcutLabel('CommandOrControl+Shift+I')}
                </span><span>{labels.previewShortcut}</span>
                <span class="font-mono text-foreground/80">{shortcutLabel('Alt+Enter')}</span><span>
                  {clipboardStore.alternateFormatLabel}
                </span>
                <span class="font-mono text-foreground/80">
                  {shortcutLabel('CommandOrControl+[ / ]')}
                </span><span>
                  {t.switchPanel}
                </span>
                <span class="font-mono text-foreground/80">{shortcutLabel('Shift+↑↓')}</span><span>
                  {t.multiSelectHint}
                </span>
                <span class="font-mono text-foreground/80">
                  {shortcutLabel('CommandOrControl+Shift+↑↓')}
                </span><span>
                  {t.reorder}
                </span>
                <span class="font-mono text-foreground/80">
                  {shortcutLabel('CommandOrControl+Backspace')}
                </span><span>{t.delete}</span>
              </div>
            </div>
          </div>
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
