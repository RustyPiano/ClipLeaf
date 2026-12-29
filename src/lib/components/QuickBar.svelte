<script lang="ts">
  import { recordUsage } from '$lib/usage';
  import { practice } from '$lib/stores/practice.svelte';
  import { trackSelectionOutput } from '$lib/stores/selection-output.svelte';
  import Toast from './Toast.svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { expand, fade, motionDuration, motionEasing, pauseMotion } from '$lib/motion';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { guide, type FeatureId } from '$lib/i18n/guide';
  import WhatsNew from './WhatsNew.svelte';
  import Announcement from './Announcement.svelte';
  import PhoneLinkDialog from './PhoneLinkDialog.svelte';
  import { phoneLink } from '$lib/stores/phone.svelte';
  import ItemMenu from './quickbar/ItemMenu.svelte';
  import SplitEditor from '$lib/split/SplitEditor.svelte';
  import AnnotationEditor from '$lib/annotation/AnnotationEditor.svelte';
  import { flushSync, getAbortSignal, onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { clipActions, type TemplateForm } from '$lib/stores/clip-actions.svelte';
  import { MAX_TEXT_DETAIL_BYTES } from '$lib/utils/template';
  import {
    AUTO_LOAD_IMAGE_BYTES,
    clipDetails,
    isRemoteFileClip,
    trackSplitTable,
  } from '$lib/stores/clip-details.svelte';
  import { selectionStore, type QuickBarPanel } from '$lib/stores/selection.svelte';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { userError } from '$lib/utils/user-error';
  import { RequestSequencer } from '$lib/utils/request-sequencer';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { i18n } from '$lib/i18n';
  import { quickbarAction, quickbarLabel } from '$lib/utils/quickbar-shortcuts';
  import { shortcutLabel } from '$lib/utils/shortcut';
  import { isWindows, isLinux, isMac } from '$lib/utils/platform';
  import {
    primarySelectionAction,
    contentActions,
    featuredActions,
    runQuickAction,
    type Action,
  } from '$lib/actions';
  import { createQuickbarTips, finishTip } from '$lib/utils/quickbar-tips.svelte';
  import { acknowledgeFeatures, recordLaunch } from '$lib/utils/feature-history';
  import { SEARCH_INPUT_ID, ONBOARDING_START_ID } from '$lib/constants';
  import type {
    AccessibilityInfo,
    ClipDetail,
    ClipItem,
    PasteMode,
    RemoteFilesProgress,
  } from '$lib/types';
  import { createQuickbarHover } from '$lib/utils/quickbar-hover.svelte';
  import QuickBarToolbar from './quickbar/QuickBarToolbar.svelte';
  import QuickBarHints from './quickbar/QuickBarHints.svelte';
  import TemplateEditor from './quickbar/TemplateEditor.svelte';
  import ActionResult from './quickbar/ActionResult.svelte';
  import ClipList from './quickbar/ClipList.svelte';
  import SearchBar from '$lib/components/SearchBar.svelte';
  import ClipPreview from '$lib/components/ClipPreview.svelte';
  import { HeldView } from './preview/hold-view';
  import PermissionCheck, {
    accessibility,
    permissionText,
  } from '$lib/components/PermissionCheck.svelte';
  import Onboarding from '$lib/components/Onboarding.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import SettingsPage from './settings/SettingsPage.svelte';
  import SelectionPreview from './quickbar/SelectionPreview.svelte';
  import { ArrowDownCircle, PanelRight, Pin, Settings, Smartphone, Sparkles } from 'lucide-svelte';

  const t = $derived(i18n.t);
  const onboardingOpen = $derived(!clipboardStore.onboardingCompleted && !practice.open);
  const history = $derived(clipboardStore.copyHistory);
  const displayItems = $derived(clipboardStore.displayItems);
  const selectedIndex = $derived(selectionStore.index(displayItems));
  const selectedItem = $derived(history?.loading ? history.anchor : displayItems[selectedIndex]);
  let list: ClipList | undefined = $state();
  let resultView = $state<ActionResult>();
  let editor = $state<AnnotationEditor>();

  type Content =
    | { kind: 'list' }
    | { kind: 'menu'; id: string; anchor?: 'row' | 'preview' }
    | {
        kind: 'result';
        id: string;
        selection: string;
        imageVersion?: string;
        action: Action;
        original: string;
        query?: string;
      }
    | { kind: 'template'; form: TemplateForm }
    | { kind: 'split'; full: ClipDetail; hasHtml: boolean }
    | { kind: 'annotate'; item: ClipItem; selectText: boolean };
  type View =
    | Content
    | { kind: 'settings'; tab: string; content: Content }
    | { kind: 'news'; content: Content };
  let view = $state.raw<View>({ kind: 'list' });
  const content = $derived('content' in view ? view.content : view);
  const menu = $derived(content.kind === 'menu' ? content : undefined);
  const result = $derived(content.kind === 'result' ? content : undefined);
  const form = $derived(content.kind === 'template' ? content.form : undefined);
  const layer = $derived.by(() => {
    if (confirmStore.open) return 'confirm';
    if (phoneLink.dialog) return 'phone';
    if (content.kind === 'annotate' || content.kind === 'split') return content.kind;
    if (view.kind === 'list' && onboardingOpen) return 'onboarding';
    return view.kind;
  });
  const editorOpen = $derived(layer === 'annotate' || layer === 'split');
  const listActive = $derived(layer === 'list' || layer === 'result');
  const bodyInert = $derived(layer === 'onboarding' || layer === 'settings' || layer === 'menu');
  const selectedClips = $derived(selectionStore.selectedItems(displayItems));

  let viewportWidth = $state(window.innerWidth);
  let resizing = $state(false);
  let previewEnabled = $state(localStorage.getItem('preview-enabled') !== 'false');
  let narrowOpen = $state(false);
  const narrow = $derived(viewportWidth < 620);
  const previewVisible = $derived(
    narrow ? narrowOpen && !!(selectedItem || selectedClips.length) : previewEnabled
  );
  const showPreview = $derived(
    !!form || !!result || !!selectionStore.pendingSelection || previewVisible
  );
  const listInert = $derived(layer === 'template' || (narrow && showPreview));
  $effect(() => {
    if (listInert) return;
    void tick().then(() => {
      if (!listInert && document.activeElement === document.body) focusSearch();
    });
  });
  $effect.pre(() => {
    if (!onboardingOpen || view.kind === 'list' || view.kind === 'settings') return;
    if (view.kind === 'annotate' && untrack(() => !quickbarOpen || editor?.hasDraft())) {
      practice.open = true;
      return;
    }
    view = { kind: 'list' };
  });
  $effect.pre(() => {
    const pending = selectionStore.pendingTake;
    if (!pending) return;
    if ('template' in pending) {
      view = { kind: 'template', form: pending };
      selectionStore.pendingTake = undefined;
    } else if (untrack(() => view.kind === 'menu' || view.kind === 'result')) {
      view = { kind: 'list' };
    }
  });
  const labelEditorVisible = $derived(list?.isVisible(clipboardStore.editingLabelId) ?? false);
  const editing = $derived(
    labelEditorVisible ||
      clipboardStore.newFavoriteVisible ||
      (showPreview && selectedItem?.id === clipboardStore.editingClipId)
  );
  const busy = $derived(clipboardStore.interactionPending || clipActions.isUsing);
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

  $effect(() => {
    void clipboardStore.activeSearchQuery;
    void clipboardStore.activeFilter;
    void clipboardStore.displayPanel;
    untrack(() => list?.scrollToTop());
  });

  let lastSelectedIndex = 0;
  $effect(() => {
    if (selectedItem?.id === selectionStore.selectedId) lastSelectedIndex = selectedIndex;
    else if (selectionStore.selectedId) {
      selectionStore.setSelectedIndex(lastSelectedIndex, displayItems);
      list?.revealSelection();
    }
  });

  function focusSearch() {
    if (!listActive && layer !== 'onboarding') return;
    const target = layer === 'onboarding' ? ONBOARDING_START_ID : SEARCH_INPUT_ID;
    document.getElementById(target)?.focus({ preventScroll: true });
  }

  function reportError(error: unknown) {
    if (error === 'use_cancelled') return;
    toastStore.add(userError(error), 'error');
  }

  function requestQuickbarFocus() {
    if (!isWindows || document.hasFocus()) return;
    void invoke('request_quickbar_focus').catch(reportError);
  }

  let settingsPage = $state<ReturnType<typeof SettingsPage>>();
  let settingsReturnFocus: HTMLElement | null = null;
  let selectionView = $state<SelectionPreview>();

  let captureFailed = $state(false);
  let dismissSequence: (() => void) | undefined;

  function leaveSettings() {
    view = content;
    if (selectionStore.panel !== 'recent') clipboardStore.syncQuickbarPanel(selectionStore.panel);
    void checkShortcuts();
  }

  function openSettings(tab = 'general') {
    if (view.kind === 'settings' && settingsPage) return settingsPage.openTab(tab);
    const current = document.activeElement;
    settingsReturnFocus =
      current instanceof HTMLElement && current.closest('[data-row-editor]') ? current : null;
    selectionStore.cancelUse();
    view = { kind: 'settings', tab, content: menu ? { kind: 'list' } : content };
    if (selectionStore.panel !== 'recent') clipboardStore.syncQuickbarPanel('recent');
  }

  function closeNews() {
    acknowledgeFeatures();
    showNews = false;
    view = content;
  }

  async function openFeature(feature: FeatureId) {
    if (view.kind === 'news') closeNews();
    if (feature === 'image' && view.kind === 'settings') leaveSettings();
    await tick();
    if (feature === 'sync') openSettings('devices');
    else if (feature === 'previous') openSettings('previousShortcut');
    else if (feature === 'image') {
      if (clipboardStore.searchQuery) void clipboardStore.clearSearch({ resetFilter: true });
      resetPanel('recent');
      clipboardStore.setFilter('image');
    } else if (!phoneLink.available || phoneLink.connected || phoneLink.reconnecting)
      openSettings('phone');
    else {
      focusSearch();
      phoneLink.openDialog();
    }
  }

  function closeContent() {
    if (result && selectedItem?.id === result.id) selectionStore.cancelUse();
    if (form) narrowOpen = false;
    view = 'content' in view ? { ...view, content: { kind: 'list' } } : { kind: 'list' };
  }

  function resetPanel(panel: QuickBarPanel, unfocused = false, preserveFilter = false) {
    if (result || form) closeContent();
    clipboardStore.leaveCopyHistory();
    narrowOpen = false;
    const changed = selectionStore.panel !== panel;
    const searching = preserveFilter && changed && !!clipboardStore.searchQuery.trim();
    if (preserveFilter) {
      selectionStore.cancelUse();
      selectionStore.retain(displayItems);
      selectionStore.panel = panel;
      if (!searching) selectionStore.resetCursor();
    } else selectionStore.reset(panel);
    clipboardStore.syncQuickbarPanel(panel);
    if (preserveFilter)
      clipboardStore.setFilter(clipboardStore.filter, clipboardStore.sourceApp, changed);
    else clipboardStore.setFilter('all', null, changed);
    if (panel === 'recent') clipboardStore.resetRecentPagination();
    if (!searching) list?.scrollToTop();
    if (unfocused) (document.activeElement as HTMLElement | null)?.blur();
    else focusSearch();
  }

  const labels = $derived(quickbarLabels[i18n.locale]);
  const guideText = $derived(guide[i18n.locale]);
  let preview = $state<ClipPreview>();
  const selectionKey = trackSelectionOutput(
    () => selectedClips,
    () => showPreview || !!menu
  );
  let quickbar: HTMLDivElement;
  let showNews = $state(false);
  type Shortcut = 'globalShortcut' | 'previousShortcut' | 'pinnedShortcut';
  type BackendKey = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'repeat'>;
  let shortcutFailures = $state.raw<Shortcut[]>([]);
  const shortcutFailed = $derived(shortcutFailures.includes('globalShortcut'));
  let recordingBusy = $state(false);
  const quickbarOpen = $derived(clipboardStore.quickbarOpen);
  let targetRevision = $state(0);
  let pasteTarget = $state<string | null>(null);

  $effect(() => {
    const current = layer;
    if (current !== 'list') cancelHold();
    if (!listActive && current !== 'onboarding') return requestQuickbarFocus();
    void tick().then(() => {
      if (layer !== current) return;
      const target = settingsReturnFocus;
      settingsReturnFocus = null;
      if (target?.isConnected && !target.closest('[inert], :disabled')) {
        target.focus({ preventScroll: true });
      } else if (
        current === 'onboarding' ||
        (!editing && selectionStore.pendingSelection?.missing === undefined)
      )
        focusSearch();
    });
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
        if (!signal.aborted) reportError(error);
      });
  });

  let openAnimation: Animation | undefined;

  function finishHiddenAnimations() {
    for (const animation of document.getAnimations()) {
      if (Number.isFinite(animation.effect?.getComputedTiming().endTime)) animation.finish();
    }
  }

  let lastPreviewAt = -Infinity;
  $effect.pre(() => {
    const item = selectedItem;
    const visible = showPreview;
    void clipDetails.revision;
    const stale = untrack(() => clipDetails.stale);
    if (stale && (item?.id !== stale.id || multiCount || !visible)) clipDetails.stale = null;
    clipDetails.loading = false;
    if (
      !item ||
      multiCount ||
      result ||
      form ||
      (!visible && (!quickbarOpen || clipboardStore.interactionPending))
    ) {
      clipDetails.current = null;
      return;
    }
    const { id, contentType, contentBytes } = item;
    const image = contentType === 'image';
    const now = performance.now();
    const browsing = now - lastPreviewAt < 100;
    if (visible) lastPreviewAt = now;
    const download = clipDetails.needsDownload(item);
    const edited = contentType === 'text' && clipboardStore.textRevision?.id === id;
    void item.content;
    void item.timestamp;
    if (image) void clipboardStore.imageRevision;
    let cached = clipDetails.getCachedFullClip(id);
    if (image && cached && cached.imageVersion !== item.imageVersion) {
      clipDetails.invalidate(id);
      cached = undefined;
    }
    clipDetails.current = cached ?? null;
    if (cached && stale?.id === id) clipDetails.stale = null;
    if (!visible && download) return;
    const textOnly = !visible && image;
    if (cached && !textOnly) return;
    const autoLoad =
      !visible ||
      edited ||
      isRemoteFileClip(item) ||
      (contentType === 'text' && item.isPinned && contentBytes <= MAX_TEXT_DETAIL_BYTES) ||
      contentBytes <= (image ? AUTO_LOAD_IMAGE_BYTES : 256 * 1024);
    let stop: (() => void) | undefined;
    if (visible && (stale?.id === id || (autoLoad && !browsing))) {
      void clipDetails.load(id);
    } else if (autoLoad) {
      clipDetails.loading = !textOnly;
      const delay = visible ? 40 : cached ? 0 : 150;
      clipDetails.autoLoadTimer = setTimeout(() => {
        if (textOnly) {
          stop = clipDetails.watchImageText(id, !cached, (imageText) => {
            clipDetails.current = { id, contentType: 'image', imageText };
          });
        } else void clipDetails.load(id);
      }, delay);
    }
    return () => {
      clearTimeout(clipDetails.autoLoadTimer);
      clipDetails.request = undefined;
      stop?.();
    };
  });
  const rowDetail = $derived(showPreview ? null : clipDetails.current);
  const rowVisible = $derived(!!list?.rowInView(selectedIndex) && !(narrow && showPreview));
  const listReady = $derived(
    layer === 'list' && quickbarOpen && !!selectedItem && !editing && !busy
  );
  const tips = createQuickbarTips(() => ({
    newFavorite: clipboardStore.newFavoriteVisible,
    enabled: listReady && !clipboardStore.keepOpen && !history && clipboardStore.settingsLoaded,
    drag:
      rowVisible &&
      !!selectedItem &&
      selectedItem.contentType !== 'text' &&
      !clipDetails.needsDownload(selectedItem) &&
      !clipDetails.fileMissing(selectedItem.id),
    menu: showPreview ? !!preview?.hasContent() : rowVisible && rowContent.length > 0,
    reorder: canReorder && rowVisible && displayItems.length >= 2,
    multiCount,
    firstUse:
      rowVisible &&
      !clipActions.useCount &&
      (clipboardStore.firstLaunch || localStorage.getItem('learned-firstUse') !== null),
    favorite: !!selectedItem?.isPinned,
  }));
  const activeTip = $derived(tips.active);
  $effect(() => {
    if (!clipActions.useCount) return;
    if (clipActions.useCount === 1) finishTip('firstUse');
    untrack(() => {
      if (!clipboardStore.keepOpen || (!result && content.kind !== 'split')) return;
      narrowOpen = false;
      closeContent();
    });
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

  async function checkShortcuts(startup = false) {
    try {
      shortcutFailures = await invoke<Shortcut[]>('shortcut_failures');
      if (startup && shortcutFailures.length && clipboardStore.onboardingCompleted)
        await invoke('show_quickbar');
    } catch (error) {
      reportError(error);
    }
  }

  async function changeRecording(paused: boolean) {
    if (recordingBusy) return;
    recordingBusy = true;
    try {
      await invoke('set_capture_paused', { paused });
    } catch (error) {
      reportError(error);
    } finally {
      recordingBusy = false;
      focusSearch();
    }
  }

  $effect.pre(() => {
    const edit = clipboardStore.textRevision;
    if (edit)
      untrack(() => {
        if (edit.id === (menu?.id ?? result?.id ?? form?.item.id)) closeContent();
      });
  });

  $effect(() => {
    if (
      form &&
      ![...selectedClips, ...displayItems].some((item) => item.id === form.item.id && item.isPinned)
    )
      return closeContent();
    if (content.kind !== 'menu' && content.kind !== 'result') return;
    if (
      clipboardStore.interactionPending ||
      (selectedItem ?? selectedClips[0])?.id !== content.id ||
      (result &&
        (selectionKey() !== result.selection ||
          selectedItem?.imageVersion !== result.imageVersion ||
          editing))
    )
      closeContent();
  });

  async function showResult(action: Action, original: string, query?: string) {
    const revision = selectionStore.beginUse();
    if (
      (action.id === 'paths' || action.tablePreview) &&
      selectedClips.some((item) => clipDetails.needsDownload(item)) &&
      !(await clipActions.ensureRemoteFiles(selectedClips, revision))
    )
      return;
    if (!selectionStore.isCurrentUse(revision)) return;
    const target = selectedItem ?? selectedClips[0];
    if (!target) return;
    if (selectedItem) selectionStore.selectedId = selectedItem.id;
    view = {
      kind: 'result',
      id: target.id,
      imageVersion: selectedItem?.imageVersion,
      selection: selectionKey(),
      action,
      original,
      query,
    };
  }

  $effect(() => {
    if (history) narrowOpen = false;
  });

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
    },
  };

  const rowTable = trackSplitTable(
    () => (rowDetail?.contentType === 'text' ? rowDetail : null),
    () => !!selectedItem?.hasHtml
  );
  const rowContent = $derived(
    selectedItem && rowDetail?.id === selectedItem.id && rowTable() != null
      ? contentActions(selectedItem, rowDetail, host, {
          table: !!rowTable(),
        })
      : []
  );
  const rowFeatured = $derived(
    selectedItem ? featuredActions(selectedItem, rowDetail, host, rowContent, !!rowTable()) : []
  );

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
    if (busy || editing) return;
    if (multiCount === 1) {
      const checked = displayItems.findIndex((entry) => selectionStore.selectedIds.has(entry.id));
      const original = selectedClips[0];
      selectionStore.clearSelection();
      if (checked >= 0) index = checked;
      else {
        await clipboardStore.showInHistory(original);
        if (!quickbarOpen || !listActive || selectedItem?.id !== original.id) return;
        index = selectedIndex;
      }
    }
    const item = displayItems[index] ?? selectedClips[0];
    if (!item) return;
    selectionStore.setSelectedIndex(index, displayItems);
    preview?.clearSelection();
    if (!multiCount) tips.learn('menu');
    view = { kind: 'menu', id: item.id, anchor };
    fileRefresh++;
  }

  function editLabel() {
    requestQuickbarFocus();
    narrowOpen = false;
    list?.revealSelection();
    clipboardStore.startLabelEdit(selectedItem);
  }

  async function showDetail(action: 'edit' | 'split' | 'view', full?: ClipDetail) {
    const id = selectedItem?.id;
    if (
      ((action === 'edit' || action === 'view') && selectedItem?.contentType === 'image') ||
      (action === 'split' && full && selectedItem?.contentType === 'text')
    ) {
      if (multiCount || busy) return;
      selectionStore.cancelUse();
      selectionStore.selectedId = id;
      view =
        action === 'split' && full
          ? { kind: 'split', full, hasHtml: selectedItem.hasHtml }
          : { kind: 'annotate', item: selectedItem, selectText: action === 'view' };
      return;
    }
    requestQuickbarFocus();
    if (narrow) narrowOpen = true;
    else {
      previewEnabled = true;
      localStorage.setItem('preview-enabled', 'true');
    }
    await tick();
    if (selectedItem?.id !== id || !preview) return;
    if (action === 'edit') await preview.startEditContent();
  }

  let pane = $state<HTMLDivElement>();
  const heldPreview = new HeldView();
  let placePreview: ((parent: HTMLElement) => void) | undefined;
  let hadResult = false;
  $effect.pre(() => {
    const opening = !!result && !hadResult;
    hadResult = !!result;
    placePreview = undefined;
    const current = untrack(() => pane?.firstElementChild);
    if (opening && current instanceof HTMLElement) placePreview = heldPreview.keep(current);
    else heldPreview.release();
  });
  $effect(() => {
    if (!result || !pane || !placePreview) return;
    placePreview(pane);
    void heldPreview.releaseAfter(pane.lastElementChild!);
  });

  function previewFade(node: HTMLElement) {
    return narrow && quickbarOpen ? fade(node, { speed: 'fast' }) : { duration: 0 };
  }

  function finishResize(body: HTMLElement) {
    if (!resizing) return;
    const signal = getAbortSignal();
    const pane = showPreview ? body.querySelector('.qb-preview') : null;
    const animations = [...body.getAnimations(), ...(pane?.getAnimations() ?? [])];
    void Promise.allSettled(animations.map((animation) => animation.finished)).then(() => {
      if (!signal.aborted) resizing = false;
    });
  }

  function togglePreview() {
    if (result) return closeContent();
    viewportWidth = window.innerWidth;
    const temporary = !previewVisible && selectionStore.pendingSelection;
    selectionStore.cancelUse();
    if (temporary) return void tick().then(focusSearch);
    if (narrow) {
      narrowOpen = !narrowOpen;
    } else {
      resizing = true;
      previewEnabled = !previewEnabled;
      localStorage.setItem('preview-enabled', String(previewEnabled));
    }
    void tick().then(focusSearch);
  }

  const hover = createQuickbarHover(
    () => ({
      displayItems,
      showPreview,
      layer,
      multiCount,
      blocked:
        !quickbarOpen ||
        !listActive ||
        !!cyclingId ||
        busy ||
        editing ||
        clipActions.dragging ||
        !!list?.isReordering(),
    }),
    () => selectedIndex,
    () => list?.scrollTop,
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

  let queuedMoves: { delta: number; extend: boolean }[] = [];
  let waitingUse = 0;

  function runQueuedMoves() {
    for (const { delta, extend } of queuedMoves.splice(0)) list?.move(delta, extend);
  }

  $effect(() => {
    void clipboardStore.searchQuery;
    void clipboardStore.filter;
    void clipboardStore.sourceApp;
    void selectionStore.panel;
    void quickbarOpen;
    queuedMoves = [];
  });
  $effect(() => {
    if (clipboardStore.interactionPending || waitingUse) return;
    if (clipboardStore.searchError) queuedMoves = [];
    untrack(runQueuedMoves);
  });

  async function useSelection(
    mode: PasteMode = clipActions.selectionMode(),
    alternate = false,
    slot?: number
  ) {
    if (clipActions.isUsing) return;
    if (clipboardStore.interactionPending) {
      const revision = selectionStore.beginUse();
      waitingUse = revision;
      let timer: ReturnType<typeof setTimeout>;
      const ready = await Promise.race([
        waitForResults(),
        new Promise<null>((resolve) => {
          timer = setTimeout(() => resolve(null), 1500);
        }),
      ]).finally(() => {
        clearTimeout(timer);
        if (waitingUse === revision) waitingUse = 0;
      });
      const current = selectionStore.isCurrentUse(revision);
      if (current && ready === null) toastStore.add(t.searchPendingHint, 'info');
      if (!current || !ready) {
        if (!clipboardStore.interactionPending) queuedMoves = [];
        return;
      }
      runQueuedMoves();
    }
    if (slot === undefined && multiCount && (!alternate || multiCount > 1)) {
      if (selectionView) return selectionView.take(mode);
      await clipActions.submitSelection(mode);
    } else {
      const item =
        slot === undefined && multiCount === 1
          ? selectedClips[0]
          : displayItems[slot ?? selectedIndex];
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
    if (mergeAction?.id === 'sequence' && !selectionStore.pendingSelection?.options)
      void clipActions.copySelectedClips();
    else void useSelection('copy');
  }

  let dismissFavoriteDiscard: (() => void) | undefined;

  function openNewPinned() {
    dismissFavoriteDiscard?.();
    dismissFavoriteDiscard = undefined;
    requestQuickbarFocus();
    if (clipboardStore.searchQuery) void clipboardStore.clearSearch({ resetFilter: true });
    resetPanel('pinned');
    clipboardStore.newFavoriteOpen = true;
  }

  function cancelNewPinned() {
    if (clipboardStore.newFavoriteSaving) return;
    const { newFavoriteLabel: label, newFavoriteContent: content } = clipboardStore;
    clipboardStore.resetNewFavoriteDraft();
    focusSearch();
    if (!label && !content) return;
    dismissFavoriteDiscard = toastStore.add(
      i18n.locale === 'zh-CN' ? '已放弃新建收藏' : 'Favorite draft discarded',
      'info',
      () => {
        clipboardStore.newFavoriteLabel = label;
        clipboardStore.newFavoriteContent = content;
        openNewPinned();
      },
      () => (dismissFavoriteDiscard = undefined)
    );
  }

  const quickbarHeader = '.qb-header, .qb-filter-bar, .qb-preview header';
  const headerControls = 'button, input, textarea, select, a, [contenteditable], [role=menu], kbd';
  let windowPress: PointerEvent | undefined;

  function handleWindowPointerDown(event: PointerEvent) {
    hover.pointerDown(event);
    const target = event.target as Element;
    if (event.button !== 0 || target.closest(headerControls)) return;
    if (target.closest(quickbarHeader)) {
      event.preventDefault();
      target.setPointerCapture(event.pointerId);
      windowPress = event;
    } else if (!isLinux && target.closest('.settings-sheet h2, .settings-shell .search')) {
      event.preventDefault();
      void invoke('start_quickbar_drag').catch(reportError);
    }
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
    void invoke('start_quickbar_drag').catch(reportError);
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
    void invoke('reset_quickbar_position').catch(reportError);
  }

  function keepSearchFocus(event: MouseEvent) {
    const target = event.target as Element;
    if (target.closest('a, input, textarea, select')) return;
    const button = target.closest('button');
    if (!button && getComputedStyle(target).getPropertyValue('-webkit-user-select') !== 'none')
      return;
    if (document.activeElement?.id === SEARCH_INPUT_ID) event.preventDefault();
    else if (!button && listActive && document.activeElement === document.body) {
      event.preventDefault();
      focusSearch();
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
        duration: motionDuration('fast'),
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
    if ((!previewVisible && selectionStore.pendingSelection) || (narrow && narrowOpen))
      return togglePreview();
    selectionStore.cancelUse();
    if (clipboardStore.newFavoriteVisible) return cancelNewPinned();
    if (multiCount) selectionStore.clearSelection();
    else if (history) clipboardStore.leaveCopyHistory();
    else if (clipboardStore.searchQuery.trim()) {
      void clipboardStore.clearSearch();
      focusSearch();
    } else if (clipboardStore.hasFilter || selectionStore.panel === 'pinned') resetPanel('recent');
    else void dismiss();
  }

  let holdId = $state(0);
  let cyclingId = $state<string>();
  const cyclingLabel = $derived.by(() => {
    if (!cyclingId) return null;
    if (i18n.locale === 'zh-CN') return clipboardStore.autoPaste ? '松开粘贴' : '松开复制';
    return clipboardStore.autoPaste ? 'Release to paste' : 'Release to copy';
  });

  function cancelHold() {
    holdId = 0;
    cyclingId = undefined;
  }

  const canCycle = $derived(listReady && !multiCount);

  function cycle(delta: number) {
    if (!canCycle) return cancelHold();
    selectionStore.move(delta, displayItems);
    cyclingId = selectionStore.selectedId ?? undefined;
    list?.revealSelection();
  }

  function handleHold([phase, id]: [string, number]) {
    if (phase === 'start') {
      if (canCycle) holdId = id;
      return;
    }
    if (id !== holdId) return;
    if (phase === 'next') return cycle(1);
    const take =
      phase === 'release' && cyclingId !== undefined && cyclingId === selectedItem?.id && canCycle;
    cancelHold();
    if (take) void useSelection();
  }

  function handleKey(event: KeyboardEvent) {
    if (closing) return event.preventDefault();
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return cancelHold();
    const { key, repeat, altKey, shiftKey } = event;
    if (!listActive) {
      if (key !== 'Escape') return;
      if (layer === 'onboarding') {
        event.preventDefault();
        void clipboardStore.hideQuickbar();
      } else if (layer === 'template') {
        event.preventDefault();
        if (!clipActions.isUsing) closeContent();
      }
      return;
    }
    if (clipActions.dragging) return;
    const mod = event.metaKey || event.ctrlKey;
    const plain = !mod && !altKey;
    const vertical = key === 'ArrowUp' || key === 'ArrowDown';
    if (holdId && !['Shift', 'Meta', 'Control', 'Alt'].includes(key)) {
      const keys = clipboardStore.globalShortcut.toLowerCase().split('+');
      const step = keys.at(-1) === key.toLowerCase() && !plain;
      if (step || vertical) {
        event.preventDefault();
        cycle(key === 'ArrowUp' || (step && shiftKey && !keys.includes('shift')) ? -1 : 1);
        return;
      }
      if (key === 'Enter' || /^[1-9]$/.test(key)) {
        event.preventDefault();
        cancelHold();
        if (!repeat && canCycle)
          void useSelection(
            clipActions.mode(),
            false,
            key === 'Enter' ? undefined : Number(key) - 1
          );
        return;
      }
      cancelHold();
    }
    if (list?.isReordering()) {
      event.preventDefault();
      if (key === 'Escape') list.cancelReorder();
      return;
    }
    if (
      key === 'Escape' &&
      (preview?.escapeSelection() ||
        clipDetails.cancelActive(previewTransfer?.id ?? selectedItem?.id))
    ) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    const target = event.target as HTMLElement;
    if (target.closest('dialog,[data-row-editor]')) return;
    const input = target.id === SEARCH_INPUT_ID;
    const query = clipboardStore.searchQuery;
    const action = quickbarAction(event);
    if (
      action === 'undo' &&
      !editing &&
      !repeat &&
      !target.closest('textarea,[contenteditable=true]') &&
      clipboardStore.undo()
    )
      return event.preventDefault();
    if (action === 'settings') {
      event.preventDefault();
      return openSettings();
    }
    if (action === 'pause' || action === 'previewShortcut') {
      event.preventDefault();
      if (repeat) return;
      if (action === 'pause') void changeRecording(!clipboardStore.capturePaused);
      else if (selectedItem || multiCount) togglePreview();
      return;
    }
    if (key === 'ContextMenu' || action === 'actions' || action === 'moreActions') {
      event.preventDefault();
      if (!repeat || action !== 'moreActions') void openMenu(selectedIndex);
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
      if (repeat || busy) return;
      if (result) closeContent();
      return void showDetail('edit');
    }
    if (layer === 'result' && !vertical) return resultView?.handleKey(event);
    if (
      plain &&
      !shiftKey &&
      input &&
      !query &&
      !editing &&
      !clipboardStore.interactionPending &&
      (key === 'ArrowRight' || key === 'ArrowLeft') &&
      !preview?.hasSelection()
    ) {
      const delta = key === 'ArrowRight' ? 1 : -1;
      if (selectionView?.cycle(delta) || list?.moveHorizontal(delta)) return event.preventDefault();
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
      if (repeat) return;
      copySelection();
      return;
    }
    if (key === 'Escape') {
      event.preventDefault();
      handleEscape();
      return;
    }
    if (!input && target.closest('button, a, input, textarea, select')) return;
    if (clipboardStore.interactionPending && key !== 'Enter' && action !== 'slot') {
      if (!vertical || action === 'reorder') return;
      event.preventDefault();
      if (!waitingUse)
        queuedMoves.push({
          delta: key === 'ArrowDown' ? 1 : -1,
          extend: action === 'multiSelectHint',
        });
      return;
    }
    if (
      plain &&
      !shiftKey &&
      (!query || key.startsWith('Page')) &&
      ['PageUp', 'PageDown', 'Home', 'End'].includes(key)
    ) {
      event.preventDefault();
      list?.jump(key);
    } else if (plain && !query && key === ' ') {
      event.preventDefault();
      if (multiCount && selectedItem && !repeat) selectionStore.toggleSelected(selectedItem.id);
      else if (!multiCount && selectedItem?.contentType === 'image' && !repeat)
        void showDetail('view');
    } else if (
      plain &&
      !repeat &&
      !history &&
      key === 'Backspace' &&
      !query &&
      clipboardStore.sourceApp
    ) {
      event.preventDefault();
      clipboardStore.setFilter(clipboardStore.filter, null);
    } else if (action === 'switchPanel' && !(altKey && query)) {
      event.preventDefault();
      if (repeat) return;
      resetPanel(selectionStore.panel === 'recent' ? 'pinned' : 'recent', false, true);
    } else if (vertical) {
      event.preventDefault();
      if (action === 'reorder' && selectionStore.panel === 'pinned' && selectedItem) {
        if (!canReorder) return;
        selectionStore.selectedId = selectedItem.id;
        void clipboardStore
          .reorderPinned(selectedItem.id, key === 'ArrowUp' ? 'up' : 'down')
          .then(() => list?.revealSelection())
          .catch(reportError);
      } else {
        const delta = key === 'ArrowDown' ? 1 : -1;
        list?.move(delta, action === 'multiSelectHint');
      }
    } else if (key === 'Enter') {
      event.preventDefault();
      if (repeat) return;
      const opposite = action === 'oppositeAction';
      if (
        opposite &&
        clipboardStore.autoPaste &&
        mergeAction?.id === 'sequence' &&
        !selectionStore.pendingSelection
      )
        return copySelection();
      void useSelection(
        clipActions.selectionMode(opposite),
        action === 'pasteFormat' || (opposite && altKey)
      );
    } else if (action === 'slot') {
      event.preventDefault();
      if (!repeat && displayItems[Number(key) - 1]) {
        selectionStore.clearSelection();
        void useSelection(clipActions.mode(), false, Number(key) - 1);
      }
    } else if (action === 'pin') {
      event.preventDefault();
      if (repeat) return;
      if (multiCount) void clipboardStore.batchTogglePin([...selectionStore.selectedIds]);
      else if (selectedItem) void clipboardStore.togglePin(selectedItem.id);
    } else if (action === 'delete' && !repeat && !(input && !history && query)) {
      event.preventDefault();
      if (multiCount) void clipboardStore.batchDeleteItems([...selectionStore.selectedIds]);
      else if (selectedItem) void clipboardStore.deleteItem(selectedItem.id);
    } else if (!history && !input && plain && key.length === 1) {
      event.preventDefault();
      focusSearch();
      const search = document.getElementById(SEARCH_INPUT_ID) as HTMLInputElement;
      search.setRangeText(key, search.selectionStart ?? 0, search.selectionEnd ?? 0, 'end');
      search.dispatchEvent(new Event('input', { bubbles: true }));
    }
  }

  const accessibilityChecks = new RequestSequencer();
  const needsAccessibility = $derived(
    isMac &&
      clipboardStore.settingsLoaded &&
      (!clipboardStore.onboardingCompleted || clipboardStore.autoPaste || view.kind === 'settings')
  );
  async function checkAccessibility() {
    if (!needsAccessibility) return;
    const request = accessibilityChecks.next();
    try {
      const info = await invoke<AccessibilityInfo>('check_accessibility_permission');
      if (accessibilityChecks.isCurrent(request)) Object.assign(accessibility, info);
    } catch (error) {
      if (!accessibilityChecks.isCurrent(request)) return;
      if (!clipboardStore.onboardingCompleted) accessibility.level = 'missing';
      reportError(error);
    }
  }

  $effect(() => void checkAccessibility());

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
    void phoneLink.initialize();
    const unlisteners: (() => void)[] = [];
    let disposed = false;
    for (const subscription of [
      listen<RemoteFilesProgress>('remote-files-progress', ({ payload }) =>
        clipDetails.updateProgress(payload)
      ),
      listen<boolean>('capture-failed', ({ payload }) => (captureFailed = payload)),
      listen('accessibility-permission-required', () => {
        void checkAccessibility();
      }),
      listen('accessibility-permission-granted', () => {
        accessibilityChecks.next();
        accessibility.level = 'full';
        toastStore.add(
          clipboardStore.autoPaste ? t.autoPasteEnabled : permissionText(t.accessibilityGranted),
          'success'
        );
      }),
      listen('shortcuts-registered', () => void checkShortcuts()),
      listen<number>('sequence-paused', ({ payload: count }) => {
        if (!quickbarOpen) return;
        const chinese = i18n.locale === 'zh-CN';
        dismissSequence = toastStore.action(
          chinese
            ? '还有 ' + count + ' 条没粘贴'
            : count + (count === 1 ? ' item left to paste' : ' items left to paste'),
          chinese ? '继续' : 'Continue',
          () => void invoke('resume_paste_sequence').catch(reportError)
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
          const opening = !quickbarOpen;
          pauseMotion(false);
          if (opening) {
            practice.close();
            finishHiddenAnimations();
          }
          clipboardStore.leaveCopyHistory();
          clipboardStore.quickbarOpen = true;
          settingsReturnFocus = null;
          view =
            content.kind === 'annotate' || content.kind === 'split' ? content : { kind: 'list' };
          void checkShortcuts();
          if (opening && !isMac && !prefersReducedMotion.current) {
            openAnimation?.cancel();
            openAnimation = quickbar.animate([{ opacity: 0 }, { opacity: 1 }], {
              duration: motionDuration('base'),
              easing: motionEasing(),
            });
          }
          const { panel = 'recent', unfocused } = event.payload;
          if (selectionStore.panel !== panel) selectionStore.cancelUse();
          const id = clipboardStore.editingClipId;
          const restoreDraft =
            id &&
            (narrow || previewEnabled) &&
            (clipboardStore.pinnedItems.some((item) => item.id === id) ||
              (panel === 'recent' && clipboardStore.recentItems.some((item) => item.id === id)));
          if (!restoreDraft && !(clipboardStore.newFavoriteOpen && panel === 'pinned'))
            return resetPanel(panel, unfocused);
          selectionStore.panel = panel;
          if (restoreDraft) {
            if (narrow) narrowOpen = true;
            selectionStore.selectedId = id;
            list?.revealSelection();
          }
          clipboardStore.syncQuickbarPanel(panel);
        }
      ),
      listen<string>('settings-open-tab', ({ payload }) => openSettings(payload), {
        target: 'main',
      }),
      listen('confirm-clear-history', () => void clipboardStore.clearNonPinned(), {
        target: 'main',
      }),
      listen<string>('app-icon-saved', (event) => appIconStore.invalidate(event.payload)),
      listen('quickbar-focus-search', async () => {
        if (view.kind === 'settings') {
          settingsReturnFocus = null;
          leaveSettings();
          await tick();
        }
        focusSearch();
      }),
      listen<BackendKey>('quickbar-key', ({ payload }) => {
        const target = document.getElementById(SEARCH_INPUT_ID) ?? document.body;
        target.dispatchEvent(
          new KeyboardEvent('keydown', { ...payload, bubbles: true, cancelable: true })
        );
      }),
      listen('quickbar-target-changed', () => targetRevision++, { target: 'main' }),
      listen<[string, number]>('quickbar-hold', ({ payload }) => handleHold(payload)),
      listen('quickbar-hidden', () => {
        windowPress = undefined;
        pauseMotion(true);
        dismissSequence?.();
        dismissSequence = undefined;
        cancelHold();
        closing?.cancel();
        closing = undefined;
        practice.close();
        clipboardStore.quickbarOpen = false;
        settingsReturnFocus = null;
        openAnimation?.cancel();
        resizing = false;
        clipActions.feedback = '';
        if (clipboardStore.keepOpen) clipActions.useNotice = '';
        view = content.kind === 'annotate' ? content : { kind: 'list' };
        editor?.hide();
        preview?.clearSelection();
        selectionStore.cancelUse();
        confirmStore.cancel();
        list?.cancelReorder();
        tips.reset();
        phoneLink.closeDialog();
        narrowOpen = false;
        list?.scrollToTop();
        flushSync();
        finishHiddenAnimations();
        for (const dialog of document.querySelectorAll('dialog[data-leaving]'))
          dialog.removeAttribute('data-leaving');
      }),
    ])
      void subscription.then((stop) => (disposed ? stop() : unlisteners.push(stop)));
    return () => {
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
  onpointerdowncapture={(event) => {
    cancelHold();
    const target = event.target as Element | null;
    if (target?.closest('input, textarea, select, [contenteditable], dialog'))
      requestQuickbarFocus();
  }}
  onpointerdown={handleWindowPointerDown}
  onmousedown={keepSearchFocus}
  onfocus={() => {
    void checkAccessibility();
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
  inert={editorOpen || !!closing}
  role="presentation"
  onpointerenter={hover.pointerEnter}
  class="quickbar-panel relative flex h-screen flex-col overflow-hidden rounded-xl"
>
  <div class="contents" inert={layer === 'template' || layer === 'settings'}>
    {#if clipboardStore.onboardingCompleted}
      <PermissionCheck />
      {#each shortcutFailures as key (key)}
        <div out:expand class="mx-3 mt-2 flex items-center justify-between text-xs" role="alert">
          {i18n.format(labels.shortcutProblem, {
            shortcut: shortcutLabel(clipboardStore[key] ?? ''),
          })}
          <Button size="sm" variant="outline" onclick={() => openSettings(key)}>
            {guideText.changeShortcut}
          </Button>
        </div>
      {/each}
    {:else}
      <Onboarding {shortcutFailed} onChangeShortcut={() => openSettings('globalShortcut')} />
    {/if}
  </div>
  {#snippet controls()}
    {#if (displayItems.length || clipboardStore.searchQuery) && !history && !clipboardStore.sourceApp}
      <span
        class="qb-count shrink-0 text-right text-[11.5px] tabular-nums text-muted-foreground"
        class:invisible={!displayItems.length}
        style:min-width={clipboardStore.searchQuery
          ? i18n.locale === 'zh-CN'
            ? '5em'
            : '6.5em'
          : undefined}
      >
        {clipboardStore.displayCount}{clipboardStore.searchHasMore ? '+' : ''}
        {i18n.locale === 'zh-CN' ? '条' : clipboardStore.displayCount === 1 ? 'item' : 'items'}
      </span>
    {/if}
    <div class="flex shrink-0 items-center text-[12px]">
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
          data-tip={guideText.whatsNew}
          onclick={() => (view = { kind: 'news', content })}
        >
          <Sparkles class="size-4" />
        </button>
      {/if}
      {#if phoneLink.connected || phoneLink.reconnecting}
        <button
          type="button"
          class="qb-control relative"
          data-tip={phoneLink.title}
          aria-label={phoneLink.title}
          onclick={() => openSettings('phone')}
        >
          <Smartphone class="h-4 w-4" />
          <span
            class={[
              'qb-phone-dot absolute top-[5px] right-[7px] h-[7px] w-[7px] rounded-full',
              phoneLink.reconnecting ? 'bg-muted-foreground' : 'bg-[var(--success-accent)]',
              phoneLink.connected && phoneLink.progress.size > 0 && 'sending',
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
          data-tip={clipboardStore.keepOpen ? labels.unpinWindow : labels.keepOpen}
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
        data-tip={t.settings}
        data-tip-keys={quickbarLabel('settings')}
        aria-label={t.settings}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => openSettings()}
      >
        <Settings class="size-4" />
      </button>
      <button
        type="button"
        class="qb-control"
        data-tip={t.previewToggle}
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
    {@attach finishResize}
    class="qb-body relative grid min-h-0 flex-1"
    class:side={!!menu}
    class:resizing
    class:split={showPreview && !narrow}
    class:covered={showPreview && narrow}
    aria-hidden={bodyInert}
    inert={bodyInert}
  >
    <main inert={listInert} class="flex min-w-0 min-h-0 flex-1 flex-col">
      <SearchBar
        {controls}
        activeId={list?.isVisible(selectedItem?.id) ? selectedItem?.id : undefined}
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
            if (filter === clipboardStore.filter) list?.scrollToTop();
            else clipboardStore.setFilter(filter);
          }}
        />
      {/if}
      {#if !onboardingOpen && !history && !captureFailed && !clipboardStore.capturePaused}
        <Announcement
          quickbar
          active={quickbarOpen && listActive && !listInert}
          notices={clipboardStore.update?.config?.announcements}
        />
      {/if}
      {#if captureFailed}
        <div
          out:expand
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
          transition:expand
          class="mx-2 mt-0.5 mb-1 flex h-9 shrink-0 items-center justify-between rounded-[9px] bg-[var(--qb-pick)] pl-3 pr-1.5 text-[13px]"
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
          transition:expand
          class="border-b border-border px-4 py-1.5 text-xs text-muted-foreground"
          role="status"
        >
          {clipActions.useNotice}
        </p>
      {/if}
      <ClipList
        bind:this={list}
        {displayItems}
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
        {cancelNewPinned}
        onShowRecent={() => resetPanel('recent')}
        {showPreview}
        featured={rowFeatured}
        onAction={(action) =>
          runQuickAction(action, host, rowDetail?.contentType === 'text' ? rowDetail.text : '')}
        onReordered={() => tips.learn('reorder')}
        suggestMenu={!showPreview && activeTip === 'menu'}
        menuId={menu?.anchor === 'row' ? menu.id : undefined}
        onMenu={(index) => openMenu(index, 'row')}
      />
    </main>
    {#snippet hints()}
      <QuickBarHints
        holding={!!holdId}
        {cyclingLabel}
        {pasteTarget}
        {activeTip}
        onLearn={tips.learn}
        editing={!!form || editing}
        {labelEditorVisible}
        {selectedItem}
        counts={{ selected: multiCount, skippedImages, skippedFiles }}
        primaryLabel={mergeLabel}
        backToList={narrow && showPreview}
      />
    {/snippet}
    <div
      class="qb-hint-slot col-start-1 row-start-2 grid min-w-0"
      class:collapsed={showPreview && !history && !narrow}
      inert={listInert || (showPreview && !history)}
    >
      {#if !showPreview || history || narrow || resizing}
        <div class="min-h-0 overflow-clip">
          <div class="px-3 py-1.5 text-[11px] text-muted-foreground">
            {@render hints()}
          </div>
        </div>
      {/if}
    </div>
    {#if showPreview && !history && !narrow && (activeTip || (clipboardStore.keepOpen && clipActions.useNotice))}
      <div
        transition:expand
        inert={listInert}
        class="col-start-1 row-start-2 min-w-0 px-3 py-1.5 text-[11px] text-muted-foreground"
      >
        {@render hints()}
      </div>
    {/if}

    {#key narrow && !quickbarOpen}
      {#if showPreview}
        <aside
          transition:previewFade
          class="qb-preview min-w-0 overflow-hidden {narrow
            ? 'absolute inset-0 z-10 col-start-1 col-end-2 row-start-1 row-end-3'
            : 'col-start-2 row-span-2'}"
        >
          <div bind:this={pane} class="relative h-full">
            {#if form}
              <TemplateEditor {form} close={closeContent} />
            {:else if result}
              {#key result}<ActionResult
                  bind:this={resultView}
                  current={result.action}
                  original={result.original}
                  query={result.query}
                  {narrow}
                  close={closeContent}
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
                item={selectedItem}
                {host}
                menuOpen={menu?.anchor === 'preview'}
                onMenu={() => openMenu(selectedIndex, 'preview')}
              />
            {/if}
          </div>
        </aside>
      {/if}
    {/key}
    {#if quickbarOpen && !editorOpen && view.kind !== 'settings' && !onboardingOpen}<Toast
        inline
      />{/if}
  </div>

  {#key quickbarOpen}
    {#if menu && (selectedItem || selectedClips.length)}
      <div class="pointer-events-none absolute inset-0 overflow-clip">
        <ItemMenu
          selected={selectedClips}
          item={selectedItem ?? selectedClips[0]}
          close={closeContent}
          {copySelection}
          {host}
          {narrow}
        />
      </div>
    {/if}
    {#if view.kind === 'settings'}
      <SettingsPage
        bind:this={settingsPage}
        initialTab={view.tab}
        onBack={leaveSettings}
        onOpenFeature={openFeature}
      />
    {/if}
  {/key}
  {#if onboardingOpen || view.kind === 'settings'}<Toast />{/if}
  {#if view.kind === 'news'}<WhatsNew onOpen={openFeature} onClose={closeNews} />{/if}
  {#each phoneLink.dialog ? [phoneLink.dialog] : [] as { id, pending } (id)}
    <PhoneLinkDialog {pending} />
  {/each}
</div>
{#key quickbarOpen || content.kind === 'annotate'}
  {#if content.kind === 'split'}
    <SplitEditor full={content.full} hasHtml={content.hasHtml} close={closeContent} />
  {:else if content.kind === 'annotate'}
    <AnnotationEditor
      initialSelection={preview?.imageSelection()}
      selectText={content.selectText}
      bind:this={editor}
      item={content.item}
      close={closeContent}
    />
  {/if}
{/key}
