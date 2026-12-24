<script lang="ts">
  import { practice } from '$lib/stores/practice.svelte';
  import { selectionOutput, trackSelectionOutput } from '$lib/stores/selection-output.svelte';
  import Toast from './Toast.svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { guide } from '$lib/i18n/guide';
  import WhatsNew from './WhatsNew.svelte';
  import PhoneLinkDialog from './PhoneLinkDialog.svelte';
  import { phoneLink } from '$lib/stores/phone.svelte';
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
  import { isWindows, isLinux, isMac } from '$lib/utils/platform';
  import {
    primarySelectionAction,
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
  import TemplateEditor from './quickbar/TemplateEditor.svelte';
  import ActionResult from './quickbar/ActionResult.svelte';
  import ClipList from './quickbar/ClipList.svelte';
  import SearchBar from '$lib/components/SearchBar.svelte';
  import ClipPreview from '$lib/components/ClipPreview.svelte';
  import PermissionCheck from '$lib/components/PermissionCheck.svelte';
  import Onboarding from '$lib/components/Onboarding.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import SettingsPage from './settings/SettingsPage.svelte';
  import SelectionPreview from './quickbar/SelectionPreview.svelte';
  import { ArrowDownCircle, PanelRight, Pin, Settings, Smartphone, Sparkles } from 'lucide-svelte';

  const t = $derived(i18n.t);
  const onboardingOpen = $derived(!clipboardStore.onboardingCompleted && !practice.open);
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
    query?: string;
  } | null>(null);
  let selectText = $state(false);
  let repeating = $state(false);
  let annotation = $state.raw<ClipItem>();
  let splitting = $state.raw<{ full: ClipDetail; hasHtml: boolean }>();
  let editor = $state<AnnotationEditor>();
  let splitEditor = $state<SplitEditor>();
  const editorOpen = $derived(!!annotation || !!splitting || !!editor || !!splitEditor);
  const selectedClips = $derived(selectionStore.selectedItems(displayItems));

  let viewportWidth = $state(window.innerWidth);
  let resizing = $state(false);
  let previewTimer: ReturnType<typeof setTimeout>;
  let previewEnabled = $state(localStorage.getItem('preview-enabled') !== 'false');
  let narrowOpen = $state(false);
  const narrow = $derived(viewportWidth < 620);
  const form = $derived(clipActions.form);
  let templateEditor = $state<TemplateEditor>();
  const showPreview = $derived(
    !!form ||
      !!result ||
      selectionOutput.needsInput ||
      (narrow ? narrowOpen && !!(selectedItem || selectedClips.length) : previewEnabled)
  );
  const labelEditorVisible = $derived(list?.isVisible(clipboardStore.editingLabelId) ?? false);
  const editing = $derived(
    !!form ||
      labelEditorVisible ||
      clipboardStore.newFavoriteVisible ||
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
  const mergeAction = $derived(
    selectedClips.length >= 2 ? primarySelectionAction(selectedClips) : undefined
  );
  const skipOthers = $derived(mergeAction?.id === 'merge' && !!mergeAction.preview);
  const skippedImages = $derived(
    skipOthers ? selectedClips.filter((item) => item.contentType === 'image').length : 0
  );
  const skippedFiles = $derived(
    skipOthers ? selectedClips.reduce((n, item) => n + item.fileCount, 0) : 0
  );
  const mergeLabel = $derived(mergeAction?.label ?? '');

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
    const target = onboardingOpen ? ONBOARDING_START_ID : SEARCH_INPUT_ID;
    document.getElementById(target)?.focus({ preventScroll: true });
  }

  function requestQuickbarFocus() {
    if (!isWindows || document.hasFocus()) return;
    void invoke('request_quickbar_focus').catch((error) =>
      toastStore.add(userError(error), 'error')
    );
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

  let settingsTab = $state<string>();
  let settingsPage = $state<ReturnType<typeof SettingsPage>>();
  let settingsReturnFocus: HTMLElement | null = null;
  let selectionView = $state<SelectionPreview>();

  let captureFailed = $state(false);
  let dismissSequence: (() => void) | undefined;

  function setSettingsTab(tab?: string) {
    settingsTab = tab;
    void invoke('set_settings_open', { open: tab !== undefined }).catch((error) =>
      toastStore.add(userError(error), 'error')
    );
  }

  function closeSettings() {
    const target = settingsReturnFocus;
    settingsReturnFocus = null;
    setSettingsTab();
    void checkShortcuts();
    hover.disarm();
    void tick().then(() => {
      if (target?.isConnected && !target.closest('[inert], :disabled')) {
        target.focus({ preventScroll: true });
      } else focusSearch();
    });
  }

  function openSettings(tab = 'general') {
    if (settingsTab !== undefined && settingsPage) return settingsPage.openTab(tab);
    const current = document.activeElement;
    settingsReturnFocus =
      current instanceof HTMLElement && current.closest('[data-row-editor]') ? current : null;
    requestQuickbarFocus();
    hover.disarm();
    menu = undefined;
    selectionStore.cancelUse();
    setSettingsTab(tab);
  }

  function resetPanel(panel: QuickBarPanel, unfocused = false, preserveFilter = false) {
    clipActions.form = null;
    clipboardStore.leaveCopyHistory();
    result = null;
    hover.disarm();
    narrowOpen = false;
    const changed = selectionStore.panel !== panel;
    if (preserveFilter) {
      selectionStore.cancelUse();
      selectionStore.retain(displayItems);
      selectionStore.panel = panel;
      selectionStore.resetCursor();
    } else selectionStore.reset(panel);
    clipboardStore.syncQuickbarPanel(panel);
    if (preserveFilter)
      clipboardStore.setFilter(clipboardStore.filter, clipboardStore.sourceApp, changed);
    else clipboardStore.setFilter('all', null, changed);
    if (panel === 'recent') clipboardStore.resetRecentPagination();
    list?.scrollToTop();
    if (unfocused) (document.activeElement as HTMLElement | null)?.blur();
    else focusSearch();
  }

  const labels = $derived(quickbarLabels[i18n.locale]);
  const guideText = $derived(guide[i18n.locale]);
  let preview = $state<ClipPreview>();
  let menu = $state<{ id: string; anchor?: 'row' | 'preview' }>();
  const selectionKey = trackSelectionOutput(
    () => selectedClips,
    () => showPreview || !!menu
  );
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
    if (form || annotation || splitting || confirmStore.open || phoneLink.dialog || newsOpen)
      requestQuickbarFocus();
  });

  $effect(() => {
    if (!quickbarOpen || !clipboardStore.autoPaste || isLinux) {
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
      settingsTab === undefined &&
      !result &&
      !editorOpen &&
      !labelEditorVisible &&
      !clipboardStore.newFavoriteVisible &&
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
    if (!showPreview || result) return;
    if (!multiCount && selectedItem) return clipDetails.progress.get(selectedItem.id);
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
  const remoteReady = $derived(fileItem && clipDetails.remote.get(fileItem.id)?.ready === true);
  $effect(() => {
    if (!fileItem) return clipDetails.clearFileStatus();
    const item = fileItem;
    void fileRefresh;
    void remoteReady;
    const signal = getAbortSignal();
    const previewFile = showPreview && !multiCount && !result;
    const timer = setTimeout(() => void clipDetails.checkFiles(item, signal, previewFile), 80);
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
    if (
      menu &&
      (clipboardStore.interactionPending || (selectedItem ?? selectedClips[0])?.id !== menu.id)
    )
      menu = undefined;
  });

  let lastEdit = clipboardStore.textRevision;
  $effect.pre(() => {
    const edit = clipboardStore.textRevision;
    if (!edit || edit === lastEdit) return;
    lastEdit = edit;
    if (menu?.id === edit.id) closeMenu();
    if (result?.id === edit.id) closeResult();
    if (form?.item.id === edit.id) closeTemplate();
  });

  function closeMenu() {
    hover.disarm();
    menu = undefined;
    void tick().then(() => {
      if (!editing && !editorOpen && !phoneLink.dialog && !confirmStore.open) focusSearch();
    });
  }

  async function showResult(action: Action, original: string, query?: string) {
    hover.disarm();
    const revision = selectionStore.beginUse();
    if (
      (action.id === 'paths' || action.tablePreview) &&
      selectedClips.some((item) => clipDetails.needsDownload(item))
    ) {
      if (
        !(await clipActions.ensureRemoteFiles(selectedClips, revision)) ||
        !selectionStore.isCurrentUse(revision)
      )
        return;
    }
    const target = selectedItem ?? selectedClips[0];
    if (!target) return;
    if (selectedItem) selectionStore.selectedId = selectedItem.id;
    result = { id: target.id, selection: selectionKey(), action, original, query };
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
    menu = undefined;
    if (
      ![...selectedClips, ...displayItems].some((item) => item.id === form.item.id && item.isPinned)
    )
      closeTemplate();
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
      if (!editorOpen && !menu && !editing && !document.activeElement?.closest('[data-row-editor]'))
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
      ((selectedItem ?? selectedClips[0])?.id !== result.id ||
        selectionKey() !== result.selection ||
        editing ||
        clipboardStore.interactionPending)
    )
      closeResult();
  });

  function contextMenu(event: MouseEvent) {
    const target = event.target as HTMLElement;
    const row = target.closest<HTMLElement>('.clip-row');
    if (!row || target.closest('[data-row-editor]')) return;
    event.preventDefault();
    const idx = Number(row.getAttribute('aria-rowindex')) - 1;
    if (!selectionStore.selectedIds.has(displayItems[idx].id)) selectionStore.clearSelection();
    openMenu(idx);
  }

  async function openMenu(index: number, anchor?: 'row' | 'preview') {
    if (clipboardStore.interactionPending || editing || clipActions.isUsing) return;
    requestQuickbarFocus();
    if (multiCount === 1) {
      const checked = displayItems.findIndex((entry) => selectionStore.selectedIds.has(entry.id));
      const original = selectedClips[0];
      selectionStore.clearSelection();
      if (checked >= 0) index = checked;
      else {
        await clipboardStore.showInHistory(original);
        if (!quickbarOpen || selectedItem?.id !== original.id) return;
        index = selectedIndex;
      }
    }
    const item = displayItems[index] ?? selectedClips[0];
    if (!item) return;
    hover.disarm();
    selectionStore.setSelectedIndex(index, displayItems);
    if (result) closeResult();
    preview?.clearSelection();
    if (!multiCount) tips.learn('menu');
    menu = { id: item.id, anchor };
    fileRefresh++;
  }

  function editLabel() {
    requestQuickbarFocus();
    narrowOpen = false;
    list?.revealSelection();
    clipboardStore.startLabelEdit(selectedItem);
  }

  async function showDetail(action: 'edit' | 'split' | 'view', full?: ClipDetail) {
    requestQuickbarFocus();
    const id = selectedItem?.id;
    if (
      ((action === 'edit' || action === 'view') && selectedItem?.contentType === 'image') ||
      (action === 'split' && full && selectedItem?.contentType === 'text')
    ) {
      if (multiCount || clipboardStore.interactionPending || clipActions.isUsing) return;
      hover.disarm();
      selectionStore.cancelUse();
      selectionStore.selectedId = id;
      if (action === 'split' && full) splitting = { full, hasHtml: selectedItem.hasHtml };
      else {
        selectText = action === 'view';
        annotation = selectedItem;
      }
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
    selectionStore.cancelUse();
    viewportWidth = window.innerWidth;
    if (selectionOutput.needsInput) {
      selectionOutput.needsInput = false;
    } else if (narrow) {
      narrowOpen = !narrowOpen;
    } else {
      resizing = true;
      clearTimeout(previewTimer);
      previewTimer = setTimeout(() => (resizing = false), 180);
      previewEnabled = !previewEnabled;
      localStorage.setItem('preview-enabled', String(previewEnabled));
    }
    void tick().then(focusSearch);
  }

  const hover = createQuickbarHover(
    () => ({
      displayItems,
      selectedIndex,
      showPreview,
      menuOpen: settingsTab !== undefined || !!menu,
      blocked:
        !!cyclingId ||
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
    const checked = selectionStore.selectedIds.size;
    if (slot === undefined && checked && (!alternate || checked > 1)) {
      if (selectionView) return selectionView.take(mode);
      await clipActions.useSelectedClips(mode);
    } else {
      const item =
        slot === undefined && checked === 1
          ? selectedClips[0]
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

  function copySelection() {
    if (mergeAction?.id === 'sequence') void clipActions.copySelectedClips();
    else void useSelection(clipboardStore.autoPaste ? 'opposite' : 'default');
  }

  async function clearHistory() {
    await clipboardStore.clearNonPinned();
    focusSearch();
  }

  function openNewPinned() {
    requestQuickbarFocus();
    if (clipboardStore.searchQuery) void clipboardStore.clearSearch({ resetFilter: true });
    resetPanel('pinned');
    clipboardStore.newFavoriteOpen = true;
  }

  function handleWindowPointerDown(event: PointerEvent) {
    hover.pointerDown(event);
    const target = event.target as Element;
    if (
      event.button === 0 &&
      ((!isLinux && target.closest('.settings-sheet h2, .settings-shell .search')) ||
        (clipboardStore.keepOpen && target.closest('.qb-header, .qb-preview header'))) &&
      !target.closest('button, input, [role=menu], kbd, span')
    ) {
      event.preventDefault();
      void getCurrentWindow()
        .startDragging()
        .catch((error) => toastStore.add(userError(error), 'error'));
    }
  }

  let closing = $state.raw<Animation>();

  async function dismiss() {
    if (closing) return;
    if (practice.open) return practice.close();
    if (!prefersReducedMotion.current) {
      const opacity = getComputedStyle(quickbar).opacity;
      openAnimation?.cancel();
      closing = quickbar.animate([{ opacity }, { opacity: 0 }], {
        duration: 90,
        easing: 'ease-in',
        fill: 'forwards',
      });
      const finished = await closing.finished.then(
        () => true,
        () => false
      );
      if (!finished) return;
    }
    await clipboardStore.hideQuickbar();
    closing?.cancel();
    closing = undefined;
  }

  function handleEscape() {
    hover.disarm();
    selectionStore.cancelUse();
    if (selectionOutput.needsInput || (narrow && narrowOpen)) togglePreview();
    else if (clipboardStore.newFavoriteVisible) {
      if (clipboardStore.newFavoriteSaving) return;
      clipboardStore.resetNewFavoriteDraft();
      focusSearch();
    } else if (multiCount) {
      selectionStore.clearSelection();
    } else if (history) {
      clipboardStore.leaveCopyHistory();
    } else if (clipboardStore.searchQuery.trim()) {
      void clipboardStore.clearSearch();
      focusSearch();
    } else if (clipboardStore.hasFilter || selectionStore.panel === 'pinned') {
      resetPanel('recent');
    } else void dismiss();
  }

  let holdId = $state(0);
  let cyclingId = $state<string>();
  const cyclingLabel = $derived(
    cyclingId
      ? i18n.locale === 'zh-CN'
        ? clipboardStore.autoPaste
          ? '松开粘贴'
          : '松开复制'
        : clipboardStore.autoPaste
          ? 'Release to paste'
          : 'Release to copy'
      : null
  );

  function cancelHold() {
    holdId = 0;
    cyclingId = undefined;
  }

  function canCycle() {
    return (
      quickbarOpen &&
      !!selectedItem &&
      !editing &&
      !menu &&
      !form &&
      !multiCount &&
      !result &&
      !settingsTab &&
      !editorOpen &&
      !newsOpen &&
      !phoneLink.dialog &&
      !confirmStore.open &&
      !clipboardStore.interactionPending &&
      !clipActions.isUsing
    );
  }

  function cycle(delta: number) {
    if (!canCycle()) return cancelHold();
    hover.disarm();
    selectionStore.move(delta, displayItems);
    cyclingId = selectionStore.selectedId ?? undefined;
    list?.revealSelection();
  }

  function handleHold([phase, id]: [string, number]) {
    if (phase === 'start') {
      if (canCycle()) holdId = id;
      return;
    }
    if (id !== holdId) return;
    if (phase === 'next') return cycle(1);
    const take =
      phase === 'release' &&
      cyclingId !== undefined &&
      cyclingId === selectedItem?.id &&
      canCycle();
    cancelHold();
    if (take) void useSelection();
  }

  function handleKey(event: KeyboardEvent) {
    if (closing) {
      event.preventDefault();
      return;
    }
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229) {
      cancelHold();
      return;
    }
    repeating = event.repeat;
    if (holdId && !['Shift', 'Meta', 'Control', 'Alt'].includes(event.key)) {
      const keys = clipboardStore.globalShortcut.toLowerCase().split('+');
      const step =
        keys.at(-1) === event.key.toLowerCase() && (event.metaKey || event.ctrlKey || event.altKey);
      if (step || event.key === 'ArrowUp' || event.key === 'ArrowDown') {
        event.preventDefault();
        cycle(
          event.key === 'ArrowUp' || (step && event.shiftKey && !keys.includes('shift')) ? -1 : 1
        );
        return;
      }
      if (event.key === 'Enter' || /^[1-9]$/.test(event.key)) {
        event.preventDefault();
        cancelHold();
        if (!event.repeat && canCycle())
          void useSelection(
            'default',
            false,
            event.key === 'Enter' ? undefined : Number(event.key) - 1
          );
        return;
      }
      cancelHold();
    }
    if (settingsTab !== undefined || editorOpen || clipActions.dragging || phoneLink.dialog) return;
    if (form) return templateEditor?.handleKey(event);
    if (list?.isReordering()) {
      event.preventDefault();
      if (event.key === 'Escape') list.cancelReorder();
      return;
    }
    if (menu) return;
    if (
      event.key === 'Escape' &&
      (preview?.escapeSelection() ||
        clipDetails.cancelActive(previewTransfer?.id ?? selectedItem?.id))
    ) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    if (confirmStore.open) return;
    if (onboardingOpen) {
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
    if (
      action === 'undo' &&
      !editing &&
      !target.closest('textarea,[contenteditable=true]') &&
      !event.repeat &&
      toastStore.undo()
    ) {
      event.preventDefault();
      return;
    }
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
      if (!event.repeat && (selectedItem || multiCount)) togglePreview();
      return;
    }
    if (action === 'moreActions') {
      event.preventDefault();
      if (!event.repeat) openMenu(selectedIndex);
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
      openMenu(selectedIndex);
      return;
    }
    if (result) {
      resultView?.handleKey(event);
      if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
    }
    const horizontal = event.key === 'ArrowRight' || event.key === 'ArrowLeft';
    if (
      horizontal &&
      !event.shiftKey &&
      !mod &&
      !event.altKey &&
      !editing &&
      !clipboardStore.interactionPending &&
      target.id === SEARCH_INPUT_ID &&
      !clipboardStore.searchQuery &&
      !preview?.hasSelection() &&
      (selectionView?.cycle(event.key === 'ArrowRight' ? 1 : -1) ||
        list?.moveHorizontal(event.key === 'ArrowRight' ? 1 : -1))
    ) {
      hover.disarm();
      event.preventDefault();
      return;
    }
    if (preview?.handleKey(event)) return;
    if (
      action === 'copy' &&
      !(target instanceof HTMLTextAreaElement) &&
      !preview &&
      !editing &&
      !clipboardStore.interactionPending &&
      !window.getSelection()?.toString() &&
      (!(target instanceof HTMLInputElement) || target.selectionStart === target.selectionEnd)
    ) {
      event.preventDefault();
      if (event.repeat) return;
      copySelection();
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
    if (
      !mod &&
      !event.altKey &&
      !event.shiftKey &&
      (!clipboardStore.searchQuery || event.key.startsWith('Page')) &&
      ['PageUp', 'PageDown', 'Home', 'End'].includes(event.key)
    ) {
      event.preventDefault();
      hover.disarm();
      list?.jump(event.key);
    } else if (!mod && !event.altKey && !clipboardStore.searchQuery && event.key === ' ') {
      event.preventDefault();
      if (multiCount && selectedItem && !event.repeat)
        selectionStore.toggleSelected(selectedItem.id);
      else if (!multiCount && selectedItem?.contentType === 'image' && !event.repeat)
        void showDetail('view');
    } else if (
      !mod &&
      !event.altKey &&
      !event.repeat &&
      !history &&
      event.key === 'Backspace' &&
      !clipboardStore.searchQuery &&
      clipboardStore.sourceApp
    ) {
      event.preventDefault();
      clipboardStore.setFilter(clipboardStore.filter, null);
      list?.scrollToTop();
    } else if (action === 'switchPanel' && !(event.altKey && clipboardStore.searchQuery)) {
      event.preventDefault();
      if (event.repeat) return;
      resetPanel(selectionStore.panel === 'recent' ? 'pinned' : 'recent', false, true);
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      hover.disarm();
      if (action === 'reorder' && selectionStore.panel === 'pinned' && selectedItem) {
        if (!canReorder) return;
        selectionStore.selectedId = selectedItem.id;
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
    } else if (action === 'slot') {
      event.preventDefault();
      if (!event.repeat && displayItems[Number(event.key) - 1]) {
        selectionStore.clearSelection();
        void useSelection('default', false, Number(event.key) - 1);
      }
    } else if (action === 'pin') {
      event.preventDefault();
      if (event.repeat) return;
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
    selectionOutput.warnEmpty = async () => {
      menu = undefined;
      result = null;
      if (!showPreview) selectionOutput.needsInput = true;
      await tick();
      return !selectionView || selectionView.warnEmpty();
    };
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
      listen<boolean>('capture-failed', ({ payload }) => (captureFailed = payload)),
      listen('shortcuts-registered', () => void checkShortcuts()),
      listen<number>('sequence-paused', ({ payload: count }) => {
        if (!quickbarOpen) return;
        const chinese = i18n.locale === 'zh-CN';
        dismissSequence = toastStore.action(
          chinese
            ? '还有 ' + count + ' 条没粘贴'
            : count + (count === 1 ? ' item left to paste' : ' items left to paste'),
          chinese ? '继续' : 'Continue',
          () =>
            void invoke('resume_paste_sequence').catch((error) =>
              toastStore.add(userError(error), 'error')
            )
        );
      }),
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
      listen<{ panel?: QuickBarPanel; unfocused?: boolean; captureFailed: boolean }>(
        'quickbar-opened',
        (event) => {
          captureFailed = event.payload.captureFailed;
          cancelHold();
          closing?.cancel();
          closing = undefined;
          repeating = false;
          const opening = !quickbarOpen;
          if (opening) {
            practice.close();
            finishHiddenAnimations();
          }
          clipboardStore.leaveCopyHistory();
          clipActions.form = null;
          clipboardStore.quickbarOpen = true;
          settingsTab = undefined;
          settingsReturnFocus = null;
          result = null;
          menu = undefined;
          void checkShortcuts();
          hover.disarm();
          if (opening && !isMac && !prefersReducedMotion.current) {
            openAnimation?.cancel();
            openAnimation = quickbar.animate([{ opacity: 0 }, { opacity: 1 }], {
              duration: 130,
              easing: 'cubic-bezier(.2,.8,.2,1)',
            });
          }
          const panel = event.payload?.panel === 'pinned' ? 'pinned' : 'recent';
          const unfocused = event.payload?.unfocused === true;
          if (selectionStore.panel !== panel) selectionStore.cancelUse();
          if (clipboardStore.editingClipId && (narrow || previewEnabled)) {
            const targetId = clipboardStore.editingClipId;
            const inPinned = clipboardStore.pinnedItems.some((item) => item.id === targetId);
            const inRecent = clipboardStore.recentItems.some((item) => item.id === targetId);
            if (
              (panel === 'pinned' && inPinned) ||
              (panel === 'recent' && (inRecent || inPinned))
            ) {
              selectionStore.panel = panel;
              if (narrow) narrowOpen = true;
              selectionStore.selectedId = targetId;
              list?.revealSelection();
              clipboardStore.syncQuickbarPanel(panel);
              return;
            }
          }
          if (clipboardStore.newFavoriteOpen && panel === 'pinned') {
            selectionStore.panel = 'pinned';
            clipboardStore.syncQuickbarPanel('pinned');
            return;
          }
          resetPanel(panel, unfocused);
        }
      ),
      listen<string>('settings-open-tab', ({ payload }) => openSettings(payload), {
        target: 'main',
      }),
      listen('confirm-clear-history', () => void clearHistory(), { target: 'main' }),
      listen<string>('app-icon-saved', (event) => appIconStore.invalidate(event.payload)),
      listen('quickbar-focus-search', focusSearch),
      listen<BackendKeyEvent>('quickbar-key', ({ payload }) => handleBackendKey(payload)),
      listen('quickbar-target-changed', () => targetRevision++, { target: 'main' }),
      listen<[string, number]>('quickbar-hold', ({ payload }) => handleHold(payload)),
      listen('quickbar-hidden', () => {
        dismissSequence?.();
        dismissSequence = undefined;
        cancelHold();
        closing?.cancel();
        closing = undefined;
        practice.close();
        clipboardStore.quickbarOpen = false;
        settingsTab = undefined;
        settingsReturnFocus = null;
        openAnimation?.cancel();
        clearTimeout(previewTimer);
        resizing = false;
        clipActions.feedback = '';
        if (clipboardStore.keepOpen) clipActions.useNotice = '';
        clipActions.form = null;
        splitting = undefined;
        editor?.hide();
        preview?.clearSelection();
        selectionStore.cancelUse();
        confirmStore.cancel();
        hover.disarm();
        list?.cancelReorder();
        result = null;
        tips.reset();
        menu = undefined;
        newsOpen = false;
        phoneLink.closeDialog();
        narrowOpen = false;
        list?.scrollToTop();
        flushSync();
        finishHiddenAnimations();
      }),
    ])
      void subscription.then((stop) => (disposed ? stop() : unlisteners.push(stop)));
    return () => {
      selectionOutput.warnEmpty = undefined;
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
  onkeyup={() => (repeating = false)}
  onpointerdowncapture={(event) => {
    cancelHold();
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
    cancelHold();
    if (!clipboardStore.keepOpen) selectionStore.cancelUse();
  }}
/>

<div
  bind:this={quickbar}
  style:opacity={quickbarOpen || isMac ? undefined : 0}
  data-os={isWindows ? 'win' : isLinux ? 'linux' : 'mac'}
  inert={editorOpen || !!closing}
  class="quickbar-panel relative flex h-screen flex-col overflow-hidden rounded-xl"
>
  <div class="contents" inert={!!form || settingsTab !== undefined}>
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
  </div>
  {#snippet controls()}
    {#if displayItems.length && !clipboardStore.sourceApp}
      <span class="qb-count shrink-0 text-[11.5px] tabular-nums text-muted-foreground">
        {displayItems.length}{clipboardStore.hasMoreDisplayItems ? '+' : ''}
        {i18n.locale === 'zh-CN' ? '条' : displayItems.length === 1 ? 'item' : 'items'}
      </span>
    {/if}
    <div class="qb-controls flex shrink-0 items-center text-[12px]" inert={!!form}>
      {#if clipboardStore.update?.latestVersion}
        <button
          type="button"
          class="qb-control text-primary"
          onmousedown={(event) => event.preventDefault()}
          aria-label={clipboardStore.update.readyToRestart
            ? labels.restart
            : i18n.format(t.newVersionBadge, { version: clipboardStore.update.latestVersion })}
          onclick={() => openSettings('about')}
        >
          <ArrowDownCircle class="size-4" />
        </button>
      {:else if showNews && !clipboardStore.keepOpen}
        <button
          type="button"
          class="qb-control"
          aria-label={guideText.whatsNew}
          title={guideText.whatsNew}
          onclick={() => (newsOpen = true)}
        >
          <Sparkles class="size-4" />
        </button>
      {/if}
      {#if phoneLink.connected || phoneLink.reconnecting}
        <button
          type="button"
          class="qb-control relative"
          title={phoneLink.title}
          aria-label={phoneLink.title}
          onclick={() => openSettings('phone')}
        >
          <Smartphone class="h-4 w-4" />
          <span
            class={[
              'qb-phone-dot absolute top-[5px] right-[7px] h-[7px] w-[7px] rounded-full',
              phoneLink.reconnecting ? 'bg-muted-foreground' : 'bg-[var(--success-accent)]',
              phoneLink.connected && phoneLink.progress.size > 0 && 'qb-pulse',
            ]}
            aria-hidden="true"
          ></span>
        </button>
      {/if}

      {#if !isLinux}
        <button
          type="button"
          class="qb-control"
          aria-pressed={clipboardStore.keepOpen}
          title={clipboardStore.keepOpen ? labels.unpinWindow : labels.keepOpen}
          aria-label={clipboardStore.keepOpen ? labels.unpinWindow : labels.keepOpen}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => clipboardStore.setKeepOpen(!clipboardStore.keepOpen)}
        >
          <Pin class={clipboardStore.keepOpen ? 'size-4 fill-current' : 'size-4'} />
        </button>
      {/if}
      <button
        type="button"
        class="qb-control"
        title={t.settings}
        aria-label={t.settings}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => openSettings()}
      >
        <Settings class="size-4" />
      </button>
      <button
        type="button"
        class="qb-control"
        title={t.previewToggle}
        aria-label={t.previewToggle}
        disabled={!selectedItem && !multiCount}
        aria-pressed={showPreview}
        onmousedown={(event) => event.preventDefault()}
        onclick={togglePreview}
      >
        <PanelRight class="h-4 w-4" />
      </button>
    </div>
  {/snippet}
  <div
    class="qb-body relative grid min-h-0 flex-1"
    class:side={!!menu}
    class:resizing
    class:split={showPreview && !narrow}
    aria-hidden={onboardingOpen || settingsTab !== undefined || !!menu}
    inert={onboardingOpen || settingsTab !== undefined || !!menu}
  >
    <main inert={!!form || (narrow && showPreview)} class="flex min-w-0 min-h-0 flex-1 flex-col">
      <SearchBar
        {controls}
        activeId={selectedVisible ? selectedItem?.id : undefined}
        expanded={displayItems.length > 0}
      />
      {#if !history}
        <QuickBarToolbar
          {displayItems}
          {mergeLabel}
          sequential={mergeAction?.id === 'sequence'}
          {showPreview}
          resetPanel={(panel) => resetPanel(panel, false, true)}
          onMoreActions={() => openMenu(selectedIndex, 'preview')}
          onMerge={() => void useSelection()}
          onFilter={(filter) => {
            clipboardStore.setFilter(filter);
            list?.scrollToTop();
          }}
        />
      {/if}
      {#if captureFailed}
        <div
          class="mx-2 mb-1 flex items-center justify-between gap-1 rounded-lg bg-[var(--qb-pick)] px-3 py-1 text-xs"
          role="alert"
        >
          <span>
            {i18n.locale === 'zh-CN'
              ? '未能保存剪贴板记录，请检查存储空间'
              : 'Could not save clipboard history. Check available space.'}
          </span>
          <button type="button" class="qb-action shrink-0" onclick={() => openSettings('storage')}>
            {t.settingsStorage}
          </button>
        </div>
      {/if}
      {#if clipboardStore.capturePaused}
        <div
          class="mx-2 mt-0.5 mb-1 flex h-9 shrink-0 items-center justify-between rounded-[9px] bg-[var(--qb-pick)] pl-3 pr-1.5 text-[13px]"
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
      <ClipList
        bind:this={list}
        {displayItems}
        {repeating}
        onUse={(item, index) => {
          if (item.id === selectedItem?.id) {
            if (resultView) return void resultView.take();
            if (preview?.hasSelection()) return void preview.take();
          }
          selectionStore.setSelectedIndex(index, displayItems);
          void clipActions.useClip(item);
        }}
        {selectedIndex}
        previewTransferId={previewTransfer?.id}
        {canReorder}
        {shortcutFailed}
        {focusSearch}
        {openNewPinned}
        onShowRecent={() => resetPanel('recent')}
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
        onMenu={(index) => openMenu(index, 'row')}
      />
      {#if !showPreview || history || activeTip || (clipboardStore.keepOpen && clipActions.useNotice)}
        <div class="shrink-0 px-3 py-1.5 text-[11px] text-muted-foreground">
          <QuickBarHints
            holding={!!holdId}
            {cyclingLabel}
            {pasteTarget}
            {activeTip}
            onLearn={tips.learn}
            {editing}
            {labelEditorVisible}
            {selectedItem}
            counts={{ selected: multiCount, skippedImages, skippedFiles }}
            primaryLabel={mergeLabel}
            backToList={narrow && showPreview}
          />
        </div>
      {/if}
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
              query={result.query}
              {narrow}
              close={closeResult}
            />{/key}
        {:else if multiCount > 0 && selectedClips.length === multiCount}
          <SelectionPreview
            bind:this={selectionView}
            items={selectedClips}
            menuOpen={!!menu}
            {mergeAction}
            {previewTransfer}
            {narrow}
            onBack={togglePreview}
            onMenu={() => openMenu(selectedIndex, 'preview')}
          />
        {:else}
          <ClipPreview
            {repeating}
            onOpenImage={() => void showDetail('view')}
            {cyclingLabel}
            {pasteTarget}
            bind:this={preview}
            {narrow}
            {activeTip}
            {previewTransfer}
            onLearn={tips.learn}
            onTip={tips.suggestPreview}
            onBack={togglePreview}
            onUseSelection={() => void useSelection()}
            item={selectedItem}
            {host}
            menuOpen={menu?.anchor === 'preview'}
            onMenu={() => openMenu(selectedIndex, 'preview')}
          />
        {/if}
      </aside>
    {/if}
    {#if quickbarOpen && !editorOpen && settingsTab === undefined && !onboardingOpen}<Toast
        inline
      />{/if}
  </div>

  {#key quickbarOpen}
    {#if menu && (selectedItem || selectedClips.length)}
      <ItemMenu
        selected={selectedClips}
        item={selectedItem ?? selectedClips[0]}
        close={closeMenu}
        {copySelection}
        {host}
        {narrow}
      />
    {/if}
    {#if settingsTab !== undefined}
      <SettingsPage bind:this={settingsPage} initialTab={settingsTab} onBack={closeSettings} />
    {/if}
  {/key}
  {#if onboardingOpen || settingsTab !== undefined}<Toast />{/if}
  {#if newsOpen}<WhatsNew onClose={acknowledgeNews} />{/if}
  {#if phoneLink.dialog}<PhoneLinkDialog restoreFocus={focusSearch} />{/if}
</div>
{#key quickbarOpen || !!annotation}
  {#if splitting}
    <SplitEditor bind:this={splitEditor} {...splitting} close={closeEditor} />
  {:else if annotation}
    <AnnotationEditor
      initialSelection={preview?.imageSelection()}
      {selectText}
      bind:this={editor}
      item={annotation}
      close={closeEditor}
    />
  {/if}
{/key}
