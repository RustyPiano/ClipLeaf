import { getAbortSignal } from 'svelte';
import { splitContent, type Content } from '$lib/split/model';
import { SvelteMap } from 'svelte/reactivity';
import { invoke } from '@tauri-apps/api/core';
import { toastStore } from './toast.svelte';
import { userError } from '$lib/utils/user-error';
import { RequestSequencer } from '$lib/utils/request-sequencer';
import { i18n } from '$lib/i18n';
import { previewLabels } from '$lib/i18n/preview';
import type {
  ClipDetail,
  ClipItem,
  ImageTextLine,
  RemoteFileStatus,
  RemoteFilesProgress,
} from '$lib/types';

const FULL_CLIP_CACHE_LIMIT = 16;
const IMAGE_DETAIL_CACHE_LIMIT = 4;
const MAX_CACHEABLE_CONTENT_LENGTH = 256 * 1024;

export function isRemoteFileClip(item: ClipItem) {
  return item.contentType === 'files' && !!item.sourceDevice && !item.localFiles;
}

type Transfer = {
  controller: AbortController;
  done: Promise<boolean | null>;
};

class ClipDetails {
  readonly remote = new SvelteMap<string, RemoteFileStatus>();
  readonly progress = new SvelteMap<string, RemoteFilesProgress>();
  private errors = new SvelteMap<string, string>();
  private transfers = new SvelteMap<string, Transfer>();
  private missingFiles = new SvelteMap<string, ReadonlySet<number>>();
  private qrWaiters = new Map<string, () => void>();
  private pendingDetails = new Map<string, Promise<ClipDetail | null>>();
  private fullClipCache = new Map<string, ClipDetail>();
  private imageDetailCache = new Map<string, ClipDetail>();
  private imageTextListeners = new Set<(id: string) => void>();

  fileMissing(id: string) {
    const status = this.remote.get(id);
    const error = this.errors.get(id);
    return (
      this.missingFiles.has(id) ||
      (status && !status.ready && !status.online) ||
      error === 'remote_file_missing' ||
      error === 'remote_device_offline'
    );
  }

  needsDownload(item: ClipItem) {
    return isRemoteFileClip(item) && !this.remote.get(item.id)?.ready;
  }

  resumable(id: string) {
    const status = this.remote.get(id);
    return (
      !this.transfers.has(id) &&
      !status?.ready &&
      (!!status?.received ||
        this.errors.get(id) === 'remote_cancelled' ||
        this.errors.get(id) === 'remote_transfer_interrupted')
    );
  }

  message(item: ClipItem) {
    const labels = previewLabels[i18n.locale];
    const status = this.remote.get(item.id);
    const error = this.errors.get(item.id);
    if (error === 'remote_file_missing') return labels.deleted;
    if (error === 'remote_device_offline' || (status && !status.ready && !status.online))
      return i18n.format(labels.offline, { name: item.sourceDevice! });
    if (error === 'remote_no_space') return labels.noSpace;
    if (error === 'remote_cancelled') return labels.paused;
    if (error && error !== 'remote_transfer_interrupted') return error;
    if (this.resumable(item.id)) return labels.interrupted;
    return '';
  }

  remoteError(item: ClipItem, error: unknown) {
    const code = error instanceof Error ? error.message : String(error);
    if (code === 'remote_cancelled') return;
    if (this.remote.get(item.id)?.ready) {
      this.remote.delete(item.id);
      this.invalidate(item.id);
    }
    const known = [
      'remote_device_offline',
      'remote_file_missing',
      'remote_no_space',
      'remote_transfer_interrupted',
    ];
    this.errors.set(item.id, known.includes(code) ? code : userError(error));
  }

  private setStatus(id: string, status: RemoteFileStatus) {
    if (!!this.remote.get(id)?.ready !== status.ready) {
      this.invalidate(id);
      this.missingFiles.delete(id);
    }
    this.remote.set(id, status);
    if (
      status.ready ||
      !['remote_cancelled', 'remote_no_space', 'remote_transfer_interrupted'].includes(
        this.errors.get(id) ?? ''
      )
    )
      this.errors.delete(id);
  }

  ensureFiles(item: ClipItem) {
    const id = item.id;
    const active = this.transfers.get(id);
    if (active) return active.done;
    this.errors.delete(id);
    const controller = new AbortController();
    const done = this.download(item, controller.signal).finally(() => {
      this.transfers.delete(id);
      this.progress.delete(id);
    });
    this.transfers.set(id, { controller, done });
    return done;
  }

  private async download(item: ClipItem, signal: AbortSignal) {
    const id = item.id;
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      const status = await invoke<RemoteFileStatus>('get_remote_file_status', { id });
      if (signal.aborted) return null;
      this.setStatus(id, status);
      if (status.ready) return true;
      if (!status.online) return false;
      timer = setTimeout(() => {
        const latest = this.remote.get(id);
        if (latest && !signal.aborted)
          this.progress.set(id, { id, received: latest.received, total: latest.total });
      }, 300);
      await invoke('fetch_remote_files', { id });
      const latest = this.remote.get(id);
      if (!latest) return null;
      this.setStatus(id, { ...latest, ready: true, received: latest.total });
      return signal.aborted ? null : true;
    } catch (error) {
      if (signal.aborted || error === 'remote_cancelled') return null;
      this.remoteError(item, error);
      return false;
    } finally {
      clearTimeout(timer);
    }
  }

  updateProgress(event: RemoteFilesProgress) {
    const status = this.remote.get(event.id);
    if (!status || status.ready || !this.transfers.has(event.id)) return;
    this.remote.set(event.id, { ...status, received: event.received, total: event.total });
    if (this.progress.has(event.id)) this.progress.set(event.id, event);
  }

  cancelActive(preferred?: string) {
    const id =
      preferred && this.transfers.has(preferred) ? preferred : [...this.transfers.keys()].pop();
    if (!id) return false;
    this.cancel(id);
    return true;
  }

  cancel(id: string) {
    const transfer = this.transfers.get(id);
    if (!transfer) return;
    const { controller } = transfer;
    if (!controller.signal.aborted) {
      controller.abort();
      this.errors.set(id, 'remote_cancelled');
      void invoke('cancel_remote_files', { id }).catch((error) =>
        toastStore.add(userError(error), 'error')
      );
    }
  }

  missingIndices(id: string) {
    return this.missingFiles.get(id) ?? new Set<number>();
  }

  clearFileStatus() {
    this.missingFiles.clear();
  }

  async checkFiles(item: ClipItem, signal: AbortSignal) {
    const id = item.id;
    if (isRemoteFileClip(item)) {
      const transfer = this.transfers.get(id);
      const before = this.remote.get(id);
      const stale = () =>
        signal.aborted || transfer !== this.transfers.get(id) || before !== this.remote.get(id);
      try {
        const status = await invoke<RemoteFileStatus>('get_remote_file_status', { id });
        if (stale()) return;
        if (transfer) {
          if (before)
            this.remote.set(id, { ...before, online: status.online, changed: status.changed });
          return;
        }
        this.setStatus(id, status);
        if (!status.ready) return;
      } catch (error) {
        if (!stale()) this.remoteError(item, error);
        return;
      }
    }
    try {
      const indices = await invoke<number[]>('missing_file_indices', { id });
      if (signal.aborted) return;
      if (indices.length) this.missingFiles.set(id, new Set(indices));
      else this.missingFiles.delete(id);
    } catch (error) {
      if (!signal.aborted) toastStore.add(userError(error), 'error');
    }
  }

  getCachedFullClip(id: string): ClipDetail | undefined {
    return this.fullClipCache.get(id) ?? this.imageDetailCache.get(id);
  }

  clearImageCache() {
    this.imageDetailCache.clear();
  }

  qrReady(id: string) {
    this.qrWaiters.get(id)?.();
  }

  private async readDetail(id: string) {
    for (;;) {
      let notify!: () => void;
      const ready = new Promise<void>((resolve) => (notify = resolve));
      this.qrWaiters.set(id, notify);
      const detail = await invoke<ClipDetail | null>('get_clip', { id });
      if (!detail?.qrPending) return detail;
      await ready;
      if (this.qrWaiters.get(id) !== notify) return null;
    }
  }

  async fetchFullClip(id: string): Promise<ClipDetail | null> {
    const cached = this.getCachedFullClip(id);
    if (cached) return cached;

    const pending = this.pendingDetails.get(id);
    if (pending) return pending;
    const request: Promise<ClipDetail | null> = this.readDetail(id)
      .then((full) => {
        if (!full || this.pendingDetails.get(id) !== request) return null;
        const image = full.contentType === 'image';
        if (image ? !full.imageUrl : full.text.length > MAX_CACHEABLE_CONTENT_LENGTH) return full;
        const cache = image ? this.imageDetailCache : this.fullClipCache;
        const limit = image ? IMAGE_DETAIL_CACHE_LIMIT : FULL_CLIP_CACHE_LIMIT;
        cache.set(id, full);
        if (cache.size > limit) cache.delete(cache.keys().next().value!);
        return full;
      })
      .catch((error) => {
        if (this.pendingDetails.get(id) === request) toastStore.add(userError(error), 'error');
        return null;
      })
      .finally(() => {
        if (this.pendingDetails.get(id) === request) {
          this.pendingDetails.delete(id);
          this.qrWaiters.delete(id);
        }
      });
    this.pendingDetails.set(id, request);
    return request;
  }

  private splitTables = new WeakMap<ClipDetail, Promise<Content>>();

  forSplit(detail: ClipDetail, hasHtml: boolean) {
    const cached = this.splitTables.get(detail);
    if (cached) return cached;
    const html = hasHtml
      ? invoke<string | null>('get_clip_html', { id: detail.id })
      : Promise.resolve(null);
    const pending = html.then((value) => splitContent(detail.text, value));
    this.splitTables.set(detail, pending);
    void pending.catch(() => this.splitTables.delete(detail));
    return pending;
  }

  async forActions(
    id: string,
    signal: AbortSignal
  ): Promise<(ClipDetail & { previewTruncated?: boolean }) | null> {
    const detail = await this.fetchFullClip(id);
    if (!detail || signal.aborted) return null;
    if (!detail.truncated && !detail.originalText) return detail;
    const complete = await invoke<ClipDetail | null>('get_clip', { id, forActions: true });
    if (!complete || complete.truncated) throw new Error('Incomplete clip');
    return detail.truncated ? { ...complete, previewTruncated: true } : complete;
  }

  watchImageText(
    id: string,
    loadNow: boolean,
    update: (lines: ImageTextLine[]) => void,
    failed = (error: unknown) => {
      toastStore.add(userError(error), 'error');
    }
  ) {
    const requests = new RequestSequencer();
    const load = async (readyId: string) => {
      if (id !== readyId) return;
      const request = requests.next();
      try {
        const detail = await (this.imageDetailCache.get(id) ?? this.pendingDetails.get(id));
        if (!requests.isCurrent(request)) return;
        const lines =
          detail?.imageText ?? (await invoke<ImageTextLine[]>('get_image_text', { id }));
        if (requests.isCurrent(request)) update(lines);
      } catch (error) {
        if (requests.isCurrent(request)) failed(error);
      }
    };
    this.imageTextListeners.add(load);
    if (loadNow) void load(id);
    return () => {
      requests.next();
      this.imageTextListeners.delete(load);
    };
  }

  async imageTextReady(id: string) {
    await this.pendingDetails.get(id);
    if (!this.imageDetailCache.get(id)?.imageText.length) this.imageDetailCache.delete(id);
    for (const listener of this.imageTextListeners) listener(id);
  }

  invalidate(id: string) {
    this.qrReady(id);
    this.qrWaiters.delete(id);
    this.pendingDetails.delete(id);
    this.fullClipCache.delete(id);
  }

  remove(id: string) {
    this.transfers.get(id)?.controller.abort();
    this.remote.delete(id);
    this.errors.delete(id);
    this.invalidate(id);
    this.imageDetailCache.delete(id);
    this.missingFiles.delete(id);
  }

  clear(keepActive = false) {
    if (!keepActive) {
      for (const transfer of this.transfers.values()) transfer.controller.abort();
      this.errors.clear();
    }
    for (const id of this.remote.keys())
      if (!keepActive || !this.transfers.has(id)) this.remote.delete(id);
    for (const resolve of this.qrWaiters.values()) resolve();
    this.qrWaiters.clear();
    this.pendingDetails.clear();
    this.fullClipCache.clear();
    this.clearImageCache();
    this.clearFileStatus();
  }
}

export const clipDetails = new ClipDetails();

export function trackSplitTable(detail: () => ClipDetail | null, hasHtml: () => boolean) {
  let resolved = $state.raw<{ source: ClipDetail; table: boolean | null }>();
  const candidate = $derived.by(() => {
    const source = detail();
    if (
      !source ||
      source.contentType !== 'text' ||
      source.truncated ||
      (!hasHtml() && !source.text.includes('\t'))
    )
      return null;
    return source;
  });
  $effect(() => {
    const source = candidate;
    resolved = undefined;
    if (!source) return;
    const signal = getAbortSignal();
    void clipDetails
      .forSplit(source, hasHtml())
      .then((content) => {
        if (!signal.aborted) resolved = { source, table: !!content.columns };
      })
      .catch((error) => {
        if (signal.aborted) return;
        resolved = { source, table: null };
        toastStore.add(userError(error, 'loadContentFailed'), 'error');
      });
  });
  return () => (!candidate ? false : resolved?.source === candidate ? resolved.table : undefined);
}
