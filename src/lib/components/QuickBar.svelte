<script lang="ts">
  import { fade } from 'svelte/transition';
  import Toast from './Toast.svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { guide } from '$lib/i18n/guide';
  import WhatsNew from './WhatsNew.svelte';
  import PhoneLinkDialog from './PhoneLinkDialog.svelte';
  import { phoneLink } from '$lib/stores/phone.svelte';
  import { phoneText } from '$lib/i18n/phone';
  import ItemMenu from './quickbar/ItemMenu.svelte';
  import SplitEditor from '$lib/split/SplitEditor.svelte';
  import AnnotationEditor from '$lib/annotation/AnnotationEditor.svelte';
  import { flushSync, getAbortSignal, onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { listen } from '@tauri-apps/api/event';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import { clipDetails, isRemoteFileClip, trackSplitTable } from '$lib/stores/clip-details.svelte';
  import { selectionStore, type QuickBarPanel } from '$lib/stores/selection.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { quickbarAction } from '$lib/utils/quickbar-shortcuts';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { isWindows } from '$lib/utils/platform';
  import {
    selectionActions,
    contentActions,
    featuredActions,
    runQuickAction,
    type Action,
    type ActionDetail,
  } from '$lib/actions';
  import { createQuickbarTips, finishTip } from '$lib/utils/quickbar-tips.svelte';
  import { acknowledgeFeatures, recordLaunch } from '$lib/utils/feature-history';
  import { SEARCH_INPUT_ID, ONBOARDING_START_ID } from '$lib/constants';
  import type { ClipDetail, ClipItem, PasteMode, RemoteFilesProgress } from '$lib/types';
  import { createQuickbarHover } from '$lib/utils/quickbar-hover';
  import QuickBarToolbar from './quickbar/QuickBarToolbar.svelte';
  import QuickBarHints from './quickbar/QuickBarHints.svelte';
  import QuickBarMenu, { type FooterMenu } from './quickbar/QuickBarMenu.svelte';
  import TemplateEditor from './quickbar/TemplateEditor.svelte';
  import ActionResult from './quickbar/ActionResult.svelte';
  import ClipList from './quickbar/ClipList.svelte';
  import SearchBar from '$lib/components/SearchBar.svelte';
  import ClipPreview from '$lib/components/ClipPreview.svelte';
  import PermissionCheck from '$lib/components/PermissionCheck.svelte';
  import Onboarding from '$lib/components/Onboarding.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import { PanelRight, Pin, Settings, Smartphone } from 'lucide-svelte';

  const t = $derived(i18n.t);
  const onboardingOpen = $derived(!clipboardStore.onboardingCompleted);
  const history = $derived(clipboardStore.copyHistory);
  const displayItems = $derived(history?.items ?? clipboardStore.panelItems);
  const selectedIndex = $derived(selectionStore.index(displayItems));
  const selectedItem = $derived(history?.loading ? history.anchor : displayItems[selectedIndex]);
  let list: ClipList | undefined = $state();
  let resultView = $state<ActionResult>();
  let result = $state.raw<{
    id: string;
    selection: string;
    action: Action;
    original: string;
  } | null>(null);
  const selectionKey = $derived(JSON.stringify([...selectionStore.selectedIds]));
  let annotation = $state.raw<ClipItem>();
  let splitting = $state.raw<{ full: ClipDetail; hasHtml: boolean }>();
  let editor = $state<AnnotationEditor>();
  let splitEditor = $state<SplitEditor>();
  const editorOpen = $derived(!!annotation || !!splitting || !!editor || !!splitEditor);
  const selectedClips = $derived(selectionStore.selectedItems(displayItems));
  let footerMenu = $state.raw<FooterMenu>();
  const actionsOpen = $derived(!!footerMenu);

  let viewportWidth = $state(window.innerWidth);
  let resizing = $state(false);
  let previewTimer: ReturnType<typeof setTimeout>;
  let previewEnabled = $state(localStorage.getItem('preview-enabled') !== 'false');
  let narrowOpen = $state(false);
  const narrow = $derived(viewportWidth < 620);
  const form = $derived(clipActions.form);
  let templateEditor = $state<TemplateEditor>();
  const showPreview = $derived(
    !!form || !!result || (!!selectedItem && (narrow ? narrowOpen : previewEnabled))
  );
  const labelEditorVisible = $derived(list?.isVisible(clipboardStore.editingLabelId) ?? false);
  const editing = $derived(
    !!form ||
      labelEditorVisible ||
      clipboardStore.newFavoriteOpen ||
      (showPreview && selectedItem?.id === clipboardStore.editingClipId)
  );
  const selectedVisible = $derived(list?.isVisible(selectedItem?.id));
  const multiCount = $derived(selectionStore.selectedIds.size);
  const canReorder = $derived(
    !history &&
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
  const stitching = $derived(multiCount >= 2 && multiCount === selectedImageCount);
  const skippedImages = $derived(stitching ? 0 : selectedImageCount);
  const mergeCount = $derived(multiCount - skippedImages);
  const mergeAction = $derived(
    multiCount >= 2 && selectedClips.length === multiCount
      ? selectionActions(selectedClips)[0][0]
      : undefined
  );
  const mergeLabel = $derived(mergeAction?.label ?? '');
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

  function requestQuickbarFocus() {
    if (!isWindows || document.hasFocus()) return;
    void invoke('request_quickbar_focus').catch((error) => toastStore.add(userError(error), 'error'));
  }

  type BackendKeyEvent = {
    key: string;
    ctrlKey?: boolean;
    altKey?: boolean;
    shiftKey?: boolean;
    repeat?: boolean;
  };

  function handleBackendKey(payload: BackendKeyEvent) {
    const target = document.getElementById(SEARCH_INPUT_ID) ?? document.body;
    target.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: payload.key,
        ctrlKey: payload.ctrlKey ?? false,
        altKey: payload.altKey ?? false,
        shiftKey: payload.shiftKey ?? false,
        repeat: payload.repeat ?? false,
        bubbles: true,
        cancelable: true,
      })
    );
  }

  function openSettings(tab?: string) {
    invoke('open_settings_window', { tab }).catch((error) =>
      toastStore.add(userError(error), 'error')
    );
  }

  function resetPanel(panel: QuickBarPanel, unfocused = false) {
    clipActions.form = null;
    clipboardStore.leaveCopyHistory();
    result = null;
    hover.disarm();
    narrowOpen = false;
    const changed = selectionStore.panel !== panel;
    selectionStore.reset(panel);
    clipboardStore.syncQuickbarPanel(panel);
    clipboardStore.setFilter('all', null, changed);
    footerMenu = undefined;
    if (panel === 'recent') clipboardStore.resetRecentPagination();
    list?.scrollToTop();
    if (unfocused) (document.activeElement as HTMLElement | null)?.blur();
    else focusSearch();
  }

  const labels = $derived(quickbarLabels[i18n.locale]);
  const guideText = $derived(guide[i18n.locale]);
  const phoneTitle = $derived(
    i18n.format(phoneText[i18n.locale][phoneLink.sending ? 'sending' : 'connected'], {
      phone: phoneLink.status.phone ?? '',
    })
  );
  let preview = $state<ClipPreview>();
  let menu = $state<{
    id: string;
    x: number;
    y: number;
    anchor?: 'row' | 'preview' | 'selection';
    search?: boolean;
    keyboard?: boolean;
  } | null>(null);
  const menuShown = $derived(
    actionsOpen || (!!menu && menu.id === selectedItem?.id && !clipboardStore.interactionPending)
  );
  let menuLayer: HTMLElement | undefined;
  let quickbar: HTMLDivElement;
  let newsOpen = $state(false);
  let showNews = $state(false);
  let shortcutFailures = $state.raw<string[]>([]);
  const shortcutFailed = $derived(shortcutFailures.includes('globalShortcut'));
  let recordingBusy = $state(false);
  const quickbarOpen = $derived(clipboardStore.quickbarOpen);
  let targetRevision = $state(0);
  let pasteTarget = $state<string | null>(null);

  $effect(() => {
    if (
      form ||
      annotation ||
      splitting ||
      confirmStore.open ||
      phoneLink.dialog ||
      newsOpen
    )
      requestQuickbarFocus();
  });

  $effect(() => {
    if (!clipboardStore.keepOpen || !clipboardStore.autoPaste) {
      pasteTarget = null;
      return;
    }
    void targetRevision;
    const signal = getAbortSignal();
    void invoke<string | null>('quickbar_target_name')
      .then((name) => {
        if (!signal.aborted) pasteTarget = name;
      })
      .catch((error) => {
        if (!signal.aborted) toastStore.add(userError(error), 'error');
      });
  });

  let openAnimation: Animation | undefined;

  function finishHiddenAnimations() {
    for (const animation of document.getAnimations()) {
      if (Number.isFinite(animation.effect?.getComputedTiming().endTime)) animation.finish();
    }
  }

  let hiddenDetail = $state.raw<ActionDetail | null>(null);
  $effect(() => {
    hiddenDetail = null;
    if (
      !quickbarOpen ||
      showPreview ||
      multiCount ||
      !selectedItem ||
      clipDetails.needsDownload(selectedItem) ||
      clipboardStore.interactionPending
    )
      return;
    const id = selectedItem.id;
    const image = selectedItem.contentType === 'image';
    if (image) void clipboardStore.imageRevision;
    const cached = clipDetails.getCachedFullClip(id);
    hiddenDetail = cached ?? null;
    if (cached && !image) return;
    const signal = getAbortSignal();
    let stop: (() => void) | undefined;
    const timer = setTimeout(
      () => {
        if (image) {
          stop = clipDetails.watchImageText(id, !cached, (imageText) => {
            hiddenDetail = { id, contentType: 'image', imageText };
          });
        } else {
          void clipDetails.fetchFullClip(id).then((detail) => {
            if (!signal.aborted) hiddenDetail = detail;
          });
        }
      },
      cached ? 0 : 150
    );
    return () => {
      clearTimeout(timer);
      stop?.();
    };
  });
  const rowVisible = $derived(!!list?.rowInView(selectedIndex) && !(narrow && showPreview));
  const tips = createQuickbarTips(() => ({
    enabled:
      quickbarOpen &&
      !clipboardStore.keepOpen &&
      !history &&
      !form &&
      clipboardStore.settingsLoaded &&
      !onboardingOpen &&
      !confirmStore.open &&
      !clipActions.isUsing &&
      !clipboardStore.interactionPending &&
      !!selectedItem &&
      !menu &&
      !actionsOpen &&
      !result &&
      !editorOpen &&
      !labelEditorVisible &&
      !clipboardStore.newFavoriteOpen &&
      !newsOpen &&
      !phoneLink.dialog,
    drag:
      !!selectedItem &&
      rowVisible &&
      !editing &&
      selectedItem.contentType !== 'text' &&
      !clipDetails.needsDownload(selectedItem) &&
      !clipDetails.fileMissing(selectedItem.id),
    menu:
      !!selectedItem &&
      !editing &&
      (showPreview ? !!preview?.hasContent() : rowVisible && rowContent.length > 0),
    reorder: canReorder && rowVisible && !editing && displayItems.length >= 2,
    multiCount,
    firstUse:
      rowVisible &&
      !clipActions.useCount &&
      !editing &&
      (clipboardStore.firstLaunch || localStorage.getItem('learned-firstUse') !== null),
    favorite: !!selectedItem?.isPinned && !editing,
  }));
  const activeTip = $derived(tips.active);
  let completedUses = clipActions.useCount;
  $effect(() => {
    if (completedUses === clipActions.useCount) return;
    completedUses = clipActions.useCount;
    if (completedUses === 1) finishTip('firstUse');
    if (!clipboardStore.keepOpen) return;
    hover.disarm();
    if (result || splitting) {
      narrowOpen = false;
      splitting = undefined;
      closeResult();
    }
    if (form) closeTemplate();
  });

  let fileRefresh = $state(0);
  const previewTransfer = $derived.by(() => {
    if (!showPreview || !selectedItem || result) return;
    const current = clipDetails.progress.get(selectedItem.id);
    if (current) return current;
    for (const id of selectionStore.selectedIds) {
      const progress = clipDetails.progress.get(id);
      if (progress) return progress;
    }
  });
  const fileItem = $derived(
    quickbarOpen && !clipboardStore.interactionPending && selectedItem?.contentType === 'files'
      ? selectedItem
      : null
  );
  $effect(() => {
    if (!fileItem) return clipDetails.clearFileStatus();
    const item = fileItem;
    void fileRefresh;
    const signal = getAbortSignal();
    const timer = setTimeout(() => void clipDetails.checkFiles(item, signal), 80);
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
    footerMenu = undefined;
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

  $effect(() => {
    if (footerMenu?.kind === 'phone' && !phoneLink.connected) closeMenu();
  });

  function retireMenu(layer: HTMLElement) {
    for (const panel of layer.querySelectorAll('.qb-popover-panel')) {
      panel.setAttribute('aria-hidden', 'true');
    }
    for (const node of layer.querySelectorAll(
      '.qb-popover-panel [id], .qb-popover-panel[id], [data-active]'
    )) {
      node.removeAttribute('id');
      node.removeAttribute('data-active');
    }
  }

  function fadeMenu(layer: HTMLElement) {
    return fade(layer, { duration: prefersReducedMotion.current ? 0 : 80 });
  }

  $effect.pre(() => {
    if (!menuShown && menuLayer) retireMenu(menuLayer);
  });

  function closeMenu() {
    hover.disarm();
    menu = null;
    footerMenu = undefined;
    focusSearch();
  }

  function toggleFooterMenu(
    kind: FooterMenu['kind'],
    event: MouseEvent & { currentTarget: HTMLButtonElement }
  ) {
    if (footerMenu?.kind === kind) return closeMenu();
    requestQuickbarFocus();
    if (result) closeResult();
    hover.disarm();
    menu = null;
    footerMenu = { kind, button: event.currentTarget, keyboard: event.detail === 0 };
  }

  async function openRowMenu(search: boolean) {
    if (!selectedItem || editing || clipboardStore.interactionPending || clipActions.isUsing)
      return;
    if (!list?.rowInView(selectedIndex)) {
      list?.revealSelection();
      await tick();
    }
    const bounds = document
      .getElementById('clip-item-' + selectedItem?.id)
      ?.getBoundingClientRect();
    openMenu(selectedIndex, bounds?.left ?? 16, bounds?.bottom ?? 90, undefined, search, true);
  }

  async function showResult(action: Action, original: string) {
    hover.disarm();
    const revision = selectionStore.beginUse();
    if (selectedClips.some((item) => clipDetails.needsDownload(item))) {
      if (
        !(await clipActions.ensureRemoteFiles(selectedClips, revision)) ||
        !selectionStore.isCurrentUse(revision)
      )
        return;
    }
    selectionStore.selectedId = selectedItem.id;
    result = { id: selectedItem.id, selection: selectionKey, action, original };
    focusSearch();
  }

  $effect(() => {
    if (history) narrowOpen = false;
  });

  function closeTemplate() {
    clipActions.form = null;
    narrowOpen = false;
    hover.disarm();
    void tick().then(focusSearch);
  }

  $effect(() => {
    if (!form) return;
    hover.disarm();
    result = null;
    menu = null;
    if (!displayItems.some((item) => item.id === form.item.id && item.isPinned)) closeTemplate();
  });

  $effect(() => {
    if (!editorOpen) return;
    return () => {
      hover.disarm();
      void tick().then(focusSearch);
    };
  });

  function closeEditor() {
    splitting = undefined;
    annotation = undefined;
  }

  function closeResult() {
    hover.disarm();
    if (selectedItem?.id === result?.id) selectionStore.cancelUse();
    result = null;
    void tick().then(() => {
      if (
        !editorOpen &&
        !menu &&
        !actionsOpen &&
        !editing &&
        !document.activeElement?.closest('[data-row-editor]')
      )
        focusSearch();
    });
  }

  const host = {
    detail: showDetail,
    editLabel,
    preview: showResult,
    selectMultiple() {
      narrowOpen = false;
      selectionStore.toggleSelected(selectedItem.id);
      list?.revealSelection();
    },
    filter(app: string) {
      clipboardStore.leaveCopyHistory();
      clipboardStore.setFilter(clipboardStore.filter, app);
      list?.scrollToTop();
      focusSearch();
    },
  };

  const rowTable = trackSplitTable(
    () => (hiddenDetail?.contentType === 'text' ? hiddenDetail : null),
    () => !!selectedItem?.hasHtml
  );
  const rowContent = $derived(
    !showPreview && selectedItem && hiddenDetail?.id === selectedItem.id && rowTable() != null
      ? contentActions(selectedItem, hiddenDetail, host, {
          table: !!rowTable(),
        })
      : []
  );
  const rowFeatured = $derived(
    selectedItem ? featuredActions(selectedItem, hiddenDetail, host, rowContent, !!rowTable()) : []
  );

  $effect(() => {
    if (
      result &&
      (selectedItem?.id !== result.id ||
        selectionKey !== result.selection ||
        editing ||
        clipboardStore.interactionPending)
    )
      closeResult();
  });

  function contextMenu(event: MouseEvent) {
    const target = event.target as HTMLElement;
    const row = target.closest<HTMLElement>('.clip-row');
    if (multiCount || !row || target.closest('[data-row-editor]')) return;
    event.preventDefault();
    const idx = Number(row.getAttribute('aria-rowindex')) - 1;
    openMenu(idx, event.clientX, event.clientY);
  }

  function openButtonMenu(index: number, button: HTMLButtonElement) {
    const bounds = button.getBoundingClientRect();
    openMenu(
      index,
      multiCount ? bounds.left : bounds.right,
      bounds.bottom + 4,
      multiCount ? 'selection' : button.closest('.clip-row') ? 'row' : 'preview',
      false,
      document.activeElement === button
    );
  }

  function openMenu(
    index: number,
    x: number,
    y: number,
    anchor?: 'row' | 'preview' | 'selection',
    search = false,
    keyboard = false
  ) {
    if (clipboardStore.interactionPending || editing || clipActions.isUsing) return;
    requestQuickbarFocus();
    const item = displayItems[index];
    if (!item) return;
    footerMenu = undefined;
    hover.disarm();
    selectionStore.setSelectedIndex(index, displayItems);
    if (result) closeResult();
    if (!multiCount) tips.learn('menu');
    menu = { id: item.id, x, y, anchor, search, keyboard };
    fileRefresh++;
  }

  function editLabel() {
    requestQuickbarFocus();
    narrowOpen = false;
    list?.revealSelection();
    clipboardStore.startLabelEdit(selectedItem);
  }

  async function showDetail(action: 'edit' | 'split', full?: ClipDetail) {
    requestQuickbarFocus();
    const id = selectedItem?.id;
    if (
      (action === 'edit' && selectedItem?.contentType === 'image') ||
      (action === 'split' && full && selectedItem?.contentType === 'text')
    ) {
      if (multiCount || clipboardStore.interactionPending || clipActions.isUsing) return;
      hover.disarm();
      selectionStore.cancelUse();
      selectionStore.selectedId = id;
      narrowOpen = false;
      if (action === 'split' && full) splitting = { full, hasHtml: selectedItem.hasHtml };
      else annotation = selectedItem;
      return;
    }
    if (narrow) narrowOpen = true;
    else {
      previewEnabled = true;
      localStorage.setItem('preview-enabled', 'true');
    }
    await tick();
    if (selectedItem?.id !== id || !preview) return;
    if (action === 'edit') await preview.startEditContent();
  }

  function togglePreview() {
    hover.disarm();
    if (result) return closeResult();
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
      blocked:
        clipboardStore.interactionPending ||
        editing ||
        editorOpen ||
        clipActions.dragging ||
        !!list?.isReordering(),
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

  async function useSelection(mode: PasteMode = 'default', alternate = false, slot?: number) {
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
      if (mergeAction) await runQuickAction(mergeAction, host);
    } else {
      const item =
        slot === undefined && selected.length === 1
          ? displayItems.find((clip) => clip.id === selected[0])
          : displayItems[slot ?? selectionStore.index(displayItems)];
      if (slot !== undefined && item && isRemoteFileClip(item))
        selectionStore.setSelectedIndex(slot, displayItems);
      if (item && (!clipDetails.fileMissing(item.id) || clipDetails.needsDownload(item)))
        await clipActions.useClip(
          item,
          mode,
          alternate ? { plain: !clipActions.takesPlainText, literal: true } : {}
        );
    }
  }

  async function clearHistory() {
    footerMenu = undefined;
    await clipboardStore.clearNonPinned();
    focusSearch();
  }

  function openNewPinned() {
    requestQuickbarFocus();
    footerMenu = undefined;
    if (clipboardStore.searchQuery) void clipboardStore.clearSearch({ resetFilter: true });
    resetPanel('pinned');
    clipboardStore.newFavoriteOpen = true;
  }

  function handleWindowPointerDown(event: PointerEvent) {
    hover.pointerDown(event);
    const target = event.target as Element;
    if (
      clipboardStore.keepOpen &&
      event.button === 0 &&
      target.closest('.qb-header, .qb-footer') &&
      !target.closest('button, input, [role=menu], kbd, span')
    ) {
      event.preventDefault();
      void getCurrentWindow()
        .startDragging()
        .catch((error) => toastStore.add(userError(error), 'error'));
    }
  }

  function handleWindowFocusIn(event: FocusEvent) {
    if (!menu && !actionsOpen) return;
    const target = event.target as HTMLElement;
    if (target.closest('[role=menu], .qb-footer [aria-haspopup="menu"]')) return;
    menu = null;
    footerMenu = undefined;
  }

  function handleEscape() {
    if (
      preview?.clearImageSelection() ||
      clipDetails.cancelActive(previewTransfer?.id ?? selectedItem?.id)
    )
      return;
    hover.disarm();
    selectionStore.cancelUse();
    if (narrow && narrowOpen) togglePreview();
    else if (clipboardStore.newFavoriteOpen) {
      clipboardStore.resetNewFavoriteDraft();
      focusSearch();
    } else if (multiCount) {
      selectionStore.clearSelection();
    } else if (history) {
      clipboardStore.leaveCopyHistory();
    } else if (clipboardStore.searchQuery.trim() || clipboardStore.hasFilter) {
      void clipboardStore.clearSearch({ resetFilter: true });
      focusSearch();
    } else {
      void clipboardStore.hideQuickbar();
    }
  }

  function handleKey(event: KeyboardEvent) {
    if (editorOpen || clipActions.dragging || phoneLink.dialog) return;
    if (form) return templateEditor?.handleKey(event);
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
    if (list?.isReordering()) {
      event.preventDefault();
      if (event.key === 'Escape') list.cancelReorder();
      return;
    }
    if (menu || actionsOpen) return;
    if (
      event.key === 'Escape' &&
      (preview?.clearImageSelection() ||
        clipDetails.cancelActive(previewTransfer?.id ?? selectedItem?.id))
    ) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    if (confirmStore.open) return;
    if (!clipboardStore.onboardingCompleted) {
      if (event.key === 'Escape') {
        event.preventDefault();
        void clipboardStore.hideQuickbar();
      }
      return;
    }
    const target = event.target as HTMLElement;
    if (target.closest('dialog,[data-row-editor]')) return;
    const mod = event.metaKey || event.ctrlKey;
    const action = quickbarAction(event);
    if (action === 'settings') {
      event.preventDefault();
      openSettings();
      return;
    }
    if (action === 'pause') {
      event.preventDefault();
      if (!event.repeat) void changeRecording(!clipboardStore.capturePaused);
      return;
    }
    if (action === 'previewShortcut') {
      event.preventDefault();
      if (!event.repeat && selectedItem) togglePreview();
      return;
    }
    if (action === 'moreActions') {
      event.preventDefault();
      if (!event.repeat) openRowMenu(true);
      return;
    }
    if (
      action === 'editContent' &&
      !editing &&
      !multiCount &&
      selectedItem &&
      selectedItem.contentType !== 'files'
    ) {
      event.preventDefault();
      if (!event.repeat && !clipboardStore.interactionPending && !clipActions.isUsing) {
        if (result) closeResult();
        void showDetail('edit');
      }
      return;
    }
    if (event.key === 'ContextMenu' || action === 'actions') {
      event.preventDefault();
      openRowMenu(false);
      return;
    }
    if (result) {
      resultView?.handleKey(event);
      if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
    }
    if (
      action === 'copy' &&
      selectedItem?.contentType === 'image' &&
      !clipboardStore.interactionPending &&
      !editing
    ) {
      if (event.repeat || preview?.copyImage()) event.preventDefault();
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      handleEscape();
      return;
    }
    const input = target.id === SEARCH_INPUT_ID;
    if (!input && target.closest('button, a, summary, input, textarea, select')) return;
    if (clipboardStore.interactionPending && event.key !== 'Enter' && action !== 'slot') return;
    if (action === 'switchPanel' && !(event.altKey && clipboardStore.searchQuery)) {
      event.preventDefault();
      resetPanel(selectionStore.panel === 'recent' ? 'pinned' : 'recent');
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      hover.disarm();
      if (action === 'reorder' && selectionStore.panel === 'pinned' && selectedItem) {
        if (!canReorder) return;
        void clipboardStore
          .reorderPinned(selectedItem.id, event.key === 'ArrowUp' ? 'up' : 'down')
          .then(() => list?.revealSelection())
          .catch((error) => toastStore.add(userError(error), 'error'));
      } else {
        const delta = event.key === 'ArrowDown' ? 1 : -1;
        list?.move(delta, action === 'multiSelectHint');
      }
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (event.repeat) return;
      const opposite = action === 'oppositeAction';
      void useSelection(
        opposite ? 'opposite' : 'default',
        action === 'pasteFormat' || (opposite && event.altKey)
      );
    } else if (action === 'slot' && !multiCount) {
      event.preventDefault();
      if (!event.repeat) void useSelection('default', false, Number(event.key) - 1);
    } else if (action === 'pin') {
      event.preventDefault();
      if (multiCount) {
        void clipboardStore.batchTogglePin([...selectionStore.selectedIds]);
      } else if (selectedItem) {
        void clipboardStore.togglePin(selectedItem.id);
      }
    } else if (
      action === 'delete' &&
      !event.repeat &&
      !(input && !history && clipboardStore.searchQuery.length)
    ) {
      event.preventDefault();
      if (multiCount) {
        void clipboardStore.batchDeleteItems([...selectionStore.selectedIds]);
      } else if (selectedItem) {
        void clipboardStore.deleteItem(selectedItem.id);
      }
    } else if (!history && !input && !mod && !event.altKey && event.key.length === 1) {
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
    void phoneLink.initialize();
    const unlisteners: (() => void)[] = [];
    let disposed = false;
    for (const subscription of [
      listen<RemoteFilesProgress>('remote-files-progress', ({ payload }) =>
        clipDetails.updateProgress(payload)
      ),
      listen('received-moved', () => {
        clipDetails.clear();
        fileRefresh++;
      }),
      listen<{ item: ClipItem; error: string }>(
        'remote-files-failed',
        async ({ payload: { item, error } }) => {
          const panel = item.isPinned ? 'pinned' : 'recent';
          resetPanel(panel);
          await clipboardStore.clearSearch({ resetFilter: true });
          if (!quickbarOpen) return;
          if (clipboardStore.panelItems.some((row) => row.id === item.id))
            selectionStore.selectedId = item.id;
          else await clipboardStore.showInHistory(item);
          clipDetails.remoteError(item, error);
          if (narrow) narrowOpen = true;
          else previewEnabled = true;
          await tick();
          list?.revealSelection();
        }
      ),
      listen('sync-status', () => {
        if (fileItem?.sourceDevice) fileRefresh++;
      }),
      listen('shortcut-failed', () => void checkShortcuts(true)),
      listen<{ panel?: QuickBarPanel; unfocused?: boolean }>('quickbar-opened', (event) => {
        if (!quickbarOpen) finishHiddenAnimations();
        clipboardStore.leaveCopyHistory();
        clipActions.form = null;
        clipboardStore.quickbarOpen = true;
        result = null;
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
        const unfocused = event.payload?.unfocused === true;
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
            footerMenu = undefined;
            return;
          }
        }
        if (clipboardStore.newFavoriteOpen && panel === 'pinned') {
          selectionStore.panel = 'pinned';
          clipboardStore.syncQuickbarPanel('pinned');
          footerMenu = undefined;
          return;
        }
        resetPanel(panel, unfocused);
      }),
      listen('confirm-clear-history', () => void clearHistory(), { target: 'main' }),
      listen<string>('app-icon-saved', (event) => appIconStore.invalidate(event.payload)),
      listen('quickbar-focus-search', focusSearch),
      listen<BackendKeyEvent>('quickbar-key', ({ payload }) => handleBackendKey(payload)),
      listen('quickbar-target-changed', () => targetRevision++, { target: 'main' }),
      listen('quickbar-hidden', () => {
        clipboardStore.quickbarOpen = false;
        openAnimation?.cancel();
        clearTimeout(previewTimer);
        resizing = false;
        if (clipboardStore.keepOpen) clipActions.useNotice = '';
        clipActions.form = null;
        splitting = undefined;
        editor?.hide();
        preview?.clearImageSelection();
        selectionStore.cancelUse();
        confirmStore.cancel();
        hover.disarm();
        list?.cancelReorder();
        result = null;
        tips.reset();
        menu = null;
        newsOpen = false;
        phoneLink.closeDialog();
        narrowOpen = false;
        list?.scrollToTop();
        footerMenu = undefined;
        flushSync();
        finishHiddenAnimations();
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
  onpointermove={hover.pointerMove}
  onpointerdowncapture={(event) => {
    const target = event.target as Element | null;
    if (target?.closest('input, textarea, select, [contenteditable], dialog'))
      requestQuickbarFocus();
  }}
  onpointerdown={handleWindowPointerDown}
  onfocus={() => {
    fileRefresh++;
    targetRevision++;
  }}
  onblur={() => {
    if (!clipboardStore.keepOpen) selectionStore.cancelUse();
  }}
  onfocusin={handleWindowFocusIn}
/>

<div
  bind:this={quickbar}
  inert={editorOpen}
  class="quickbar-panel relative flex h-screen flex-col overflow-hidden rounded-xl"
>
  <div class="contents" inert={!!form}>
    {#if clipboardStore.onboardingCompleted}
      <PermissionCheck />
      {#each shortcutFailures as key (key)}
        <div class="mx-3 mt-2 flex items-center justify-between text-xs" role="alert">
          {i18n.format(labels.shortcutProblem, {
            shortcut: shortcutLabel(
              key === 'globalShortcut'
                ? clipboardStore.globalShortcut
                : key === 'previousShortcut'
                  ? (clipboardStore.previousShortcut ?? '')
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

    <SearchBar
      {resetPanel}
      activeId={selectedVisible ? selectedItem?.id : undefined}
      expanded={displayItems.length > 0}
    />
    {#if !history}
      <QuickBarToolbar
        {displayItems}
        {mergeLabel}
        {openNewPinned}
        onMoreActions={(button) => openButtonMenu(selectedIndex, button)}
        onMerge={() => void useSelection()}
        onFilter={(filter) => {
          clipboardStore.setFilter(filter);
          list?.scrollToTop();
        }}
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
    {#if clipActions.useNotice && !clipboardStore.keepOpen}
      <p
        class="border-b border-border px-4 py-1.5 text-xs text-muted-foreground"
        role="status"
        inert={onboardingOpen}
      >
        {clipActions.useNotice}
      </p>
    {/if}
  </div>
  <div
    class="qb-body relative grid min-h-0 flex-1"
    class:resizing
    class:split={showPreview && !narrow}
    inert={onboardingOpen}
  >
    <main inert={!!form || (narrow && showPreview)} class="flex min-w-0 flex-1 flex-col py-1.5">
      <ClipList
        bind:this={list}
        {displayItems}
        {selectedIndex}
        previewTransferId={previewTransfer?.id}
        {canReorder}
        {shortcutFailed}
        {focusSearch}
        {openNewPinned}
        onShowRecent={() => resetPanel('recent')}
        onScroll={hover.cancel}
        {showPreview}
        featured={rowFeatured}
        onAction={(action) =>
          runQuickAction(
            action,
            host,
            hiddenDetail?.contentType === 'text' ? hiddenDetail.text : ''
          )}
        onDragEnd={hover.disarm}
        onReordered={() => tips.learn('reorder')}
        suggestMenu={!showPreview && activeTip === 'menu'}
        menuId={menu?.anchor === 'row' ? menu.id : undefined}
        onMenu={openButtonMenu}
      />
    </main>

    {#if showPreview}
      <aside
        class="qb-preview min-w-0 overflow-hidden {narrow
          ? 'absolute inset-0 z-10 col-start-1 col-end-2 row-start-1 row-end-2'
          : 'col-start-2 row-span-2'}"
      >
        {#if form}
          <TemplateEditor bind:this={templateEditor} {form} close={closeTemplate} />
        {:else if result}
          {#key result}<ActionResult
              bind:this={resultView}
              current={result.action}
              original={result.original}
              {narrow}
              close={closeResult}
            />{/key}
        {:else}
          <ClipPreview
            bind:this={preview}
            {narrow}
            {multiCount}
            {mergeCount}
            {mergeLabel}
            {activeTip}
            {previewTransfer}
            onLearn={tips.learn}
            onTip={tips.suggestPreview}
            onBack={togglePreview}
            onUseSelection={() => void useSelection()}
            item={selectedItem}
            {host}
            menuOpen={menu?.anchor === 'preview'}
            onMenu={(button) => openButtonMenu(selectedIndex, button)}
          />
        {/if}
      </aside>
    {/if}
    {#if quickbarOpen && !editorOpen}<Toast inline />{/if}
  </div>

  {#key quickbarOpen}
    {#if menuShown}
      <div
        class="fixed inset-0 z-40"
        out:fadeMenu
        {@attach (node) => {
          menuLayer = node;
        }}
      >
        <button
          type="button"
          class="absolute inset-0"
          tabindex="-1"
          aria-label={t.close}
          onmousedown={(event) => event.preventDefault()}
          onclick={closeMenu}
        ></button>
        {#key footerMenu ?? menu}
          {#if footerMenu}
            <QuickBarMenu
              trigger={footerMenu}
              close={closeMenu}
              openSettings={() => openSettings()}
              {openNewPinned}
              {changeRecording}
              {clearHistory}
              {recordingBusy}
            />
          {:else if menu && selectedItem}
            <ItemMenu
              selected={selectedClips}
              item={selectedItem}
              position={menu}
              close={closeMenu}
              {host}
            />
          {/if}
        {/key}
      </div>
    {/if}
  {/key}
  {#if newsOpen}<WhatsNew onClose={acknowledgeNews} />{/if}
  {#if phoneLink.dialog}<PhoneLinkDialog restoreFocus={focusSearch} />{/if}
  <footer
    class="qb-footer relative flex flex-none items-center justify-between gap-3 px-3.5 py-2 text-[11px] text-muted-foreground"
    inert={onboardingOpen}
  >
    <QuickBarHints
      {pasteTarget}
      template={!!preview?.isTemplate()}
      action={result?.action}
      {activeTip}
      onLearn={tips.learn}
      {editing}
      {labelEditorVisible}
      {selectedItem}
      counts={{ selected: multiCount, skippedImages }}
      stitchLabel={stitching ? mergeLabel : undefined}
      backToList={narrow && showPreview}
    />

    <div class="flex flex-none items-center gap-1" inert={!!form}>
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
      {:else if showNews && !clipboardStore.keepOpen}
        <button
          type="button"
          class="px-1.5 py-1 font-medium text-primary hover:underline"
          onclick={() => (newsOpen = true)}
        >
          {guideText.whatsNew}
        </button>
      {/if}
      <span class="px-1.5 tabular-nums">
        {i18n.format(labels.count, {
          n: displayItems.length + (clipboardStore.hasMoreDisplayItems ? '+' : ''),
        })}
      </span>
      {#if phoneLink.connected}
        <button
          type="button"
          class="qb-footer-icon relative flex h-7 w-7 items-center justify-center rounded-md"
          class:z-40={actionsOpen}
          title={phoneTitle}
          aria-label={phoneTitle}
          aria-expanded={footerMenu?.kind === 'phone'}
          aria-haspopup="menu"
          onclick={(event) => toggleFooterMenu('phone', event)}
        >
          <Smartphone class="h-4 w-4" />
          <span
            class={[
              'qb-phone-dot absolute top-[5px] right-[7px] h-[7px] w-[7px] rounded-full bg-[var(--success-accent)]',
              phoneLink.sending && 'qb-pulse',
            ]}
            aria-hidden="true"
          ></span>
        </button>
      {/if}
      {#if clipboardStore.keepOpen}
        <button
          type="button"
          class="qb-footer-icon flex h-7 w-7 items-center justify-center rounded-md"
          title={labels.unpinWindow}
          aria-label={labels.unpinWindow}
          aria-pressed="true"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => clipboardStore.setKeepOpen(false)}
        >
          <Pin class="h-4 w-4" />
        </button>
      {/if}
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

      <div data-actions>
        <button
          type="button"
          class="qb-footer-icon relative flex h-7 w-7 items-center justify-center rounded-md"
          class:z-40={actionsOpen}
          title={labels.more}
          aria-label={labels.more}
          aria-expanded={footerMenu?.kind === 'gear'}
          aria-haspopup="menu"
          onclick={(event) => toggleFooterMenu('gear', event)}
        >
          <Settings class="h-4 w-4" />
        </button>
      </div>
    </div>
  </footer>
</div>
{#key quickbarOpen || !!annotation}
  {#if splitting}
    <SplitEditor bind:this={splitEditor} {...splitting} close={closeEditor} />
  {:else if annotation}
    <AnnotationEditor bind:this={editor} item={annotation} close={closeEditor} />
  {/if}
{/key}
