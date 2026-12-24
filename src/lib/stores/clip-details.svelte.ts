import { getAbortSignal, untrack } from 'svelte';
import type { ActionDetail } from '$lib/actions';
import { splitContent, type Content } from '$lib/split/model';
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { invoke } from '@tauri-apps/api/core';
import { toastStore } from './toast.svelte';
import { userError } from '$lib/utils/user-error';
import { RequestSequencer } from '$lib/utils/request-sequencer';
import type {
  ClipDetail,
  ClipItem,
  FileInfo,
  ImageQrState,
  ImageTextLine,
  RemoteFileStatus,
  RemoteFilesProgress,
} from '$lib/types';

export const AUTO_LOAD_IMAGE_BYTES = 4 * 1024 * 1024;
const FULL_CLIP_CACHE_LIMIT = 16;
const IMAGE_DETAIL_CACHE_LIMIT = 4;
const MAX_CACHEABLE_CONTENT_LENGTH = 256 * 1024;

export function isRemoteFileClip(item: ClipItem) {
  return item.contentType === 'files' && !!item.sourceDevice && !item.localFiles;
}

export type RemoteNotice =
  | { kind: 'deleted' | 'offline' | 'noSpace' | 'paused' | 'interrupted' }
  | { kind: 'error'; error: string };

type Transfer = {
  controller: AbortController;
  done: Promise<boolean | null>;
};

class ClipDetails {
  readonly remote = new SvelteMap<string, RemoteFileStatus>();
  readonly progress = new SvelteMap<string, RemoteFilesProgress>();
  private errors = new SvelteMap<string, string>();
  private transfers = new SvelteMap<string, Transfer>();
  readonly withoutLocation = new SvelteSet<string>();
  private checked = new SvelteMap<string, FileInfo[]>();
  current = $state.raw<ActionDetail | null>(null);
  stale = $state.raw<ClipDetail | null>(null);
  revision = $state(0);
  loading = $state(false);
  autoLoadTimer?: ReturnType<typeof setTimeout>;
  request?: Promise<ClipDetail | null>;
  private pendingDetails = new Map<
    string,
    { promise: Promise<ClipDetail | null>; cancel: () => void }
  >();
  private fullClipCache = new Map<string, ClipDetail>();
  private imageDetailCache = new Map<string, ClipDetail>();
  private imageTextListeners = new Set<(id: string) => void>();

  fileMissing(id: string) {
    const notice = this.remoteNotice(id);
    return (
      notice?.kind === 'deleted' ||
      notice?.kind === 'offline' ||
      !!this.checked.get(id)?.some((file) => file.missing)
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

  remoteNotice(id: string): RemoteNotice | undefined {
    const status = this.remote.get(id);
    const error = this.errors.get(id);
    if (error === 'remote_file_missing') return { kind: 'deleted' };
    if (error === 'remote_device_offline' || (status && !status.ready && !status.online))
      return { kind: 'offline' };
    if (error === 'remote_no_space') return { kind: 'noSpace' };
    if (error === 'remote_cancelled') return { kind: 'paused' };
    if (error && error !== 'remote_transfer_interrupted') return { kind: 'error', error };
    if (this.resumable(id)) return { kind: 'interrupted' };
  }

  remoteError(item: ClipItem, error: unknown) {
    const code = error instanceof Error ? error.message : String(error);
    if (code === 'remote_cancelled') return;
    if (this.remote.get(item.id)?.ready) {
      this.remote.delete(item.id);
      this.invalidate(item.id);
    }
    this.errors.set(item.id, code);
  }

  private setStatus(id: string, status: RemoteFileStatus) {
    if (!!this.remote.get(id)?.ready !== status.ready) this.invalidate(id);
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

  fileInfo(id: string) {
    return this.checked.get(id);
  }

  async toggleLocation(id: string) {
    const enabled = !this.withoutLocation.has(id);
    try {
      await invoke('set_without_location', { id, enabled });
      if (enabled) this.withoutLocation.add(id);
      else this.withoutLocation.delete(id);
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  clearFileStatus() {
    this.checked.clear();
  }

  async checkFiles(item: ClipItem, signal: AbortSignal, preview: boolean) {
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
      const files = await invoke<FileInfo[]>('file_info', { id, preview });
      if (signal.aborted) return;
      for (const [other, info] of this.checked)
        if (!info.some((file) => file.missing)) this.checked.delete(other);
      this.checked.set(id, files);
    } catch (error) {
      if (!signal.aborted) toastStore.add(userError(error), 'error');
    }
  }

  getCachedFullClip(id: string): ClipDetail | undefined {
    const current = untrack(() => this.current);
    if (current?.id === id && 'text' in current) return current;
    return this.fullClipCache.get(id) ?? this.imageDetailCache.get(id);
  }

  clearImageCache() {
    if (this.current?.contentType === 'image') this.current = null;
    this.imageDetailCache.clear();
  }

  async qrReady(id: string) {
    const detail = this.imageDetailCache.get(id) ?? (await this.pendingDetails.get(id)?.promise);
    if (!detail?.qrPending || this.imageDetailCache.get(id) !== detail) return;
    try {
      const result = await invoke<ImageQrState | null>('get_image_qr', { id });
      if (result && !result.qrPending && this.imageDetailCache.get(id) === detail)
        Object.assign(detail, result);
    } catch (error) {
      if (this.imageDetailCache.get(id) === detail) toastStore.add(userError(error), 'error');
    }
  }

  async ready(id: string) {
    if (this.current?.id !== id && !this.request) void this.load(id);
    while (this.request) await this.request;
    const detail = this.current;
    return detail?.id === id && 'text' in detail ? detail : null;
  }

  async load(id: string) {
    clearTimeout(this.autoLoadTimer);
    this.loading = true;
    const request = this.fetchFullClip(id);
    this.request = request;
    const detail = await request;
    if (this.request !== request) return null;
    this.request = undefined;
    this.loading = false;
    if (detail) this.stale = null;
    this.current = detail;
    return detail;
  }

  async fetchFullClip(id: string): Promise<ClipDetail | null> {
    const cached = this.getCachedFullClip(id);
    if (cached) return cached;

    const pending = this.pendingDetails.get(id);
    if (pending) return pending.promise;
    let cancel!: () => void;
    const cancelled = new Promise<null>((resolve) => {
      cancel = () => resolve(null);
    });
    const request: Promise<ClipDetail | null> = Promise.race([
      invoke<ClipDetail | null>('get_clip', { id }),
      cancelled,
    ])
      .then((full) => {
        if (!full || this.pendingDetails.get(id)?.promise !== request) return null;
        const image = full.contentType === 'image';
        if (image ? !full.imageVersion : full.text.length > MAX_CACHEABLE_CONTENT_LENGTH)
          return full;
        if (image) {
          const detail = $state(full);
          full = detail;
        }
        const cache = image ? this.imageDetailCache : this.fullClipCache;
        const limit = image ? IMAGE_DETAIL_CACHE_LIMIT : FULL_CLIP_CACHE_LIMIT;
        cache.set(id, full);
        if (cache.size > limit) cache.delete(cache.keys().next().value!);
        return full;
      })
      .catch((error) => {
        if (this.pendingDetails.get(id)?.promise === request)
          toastStore.add(userError(error), 'error');
        return null;
      })
      .finally(() => {
        if (this.pendingDetails.get(id)?.promise === request) {
          this.pendingDetails.delete(id);
        }
      });
    this.pendingDetails.set(id, { promise: request, cancel });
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
    signal?: AbortSignal
  ): Promise<(ClipDetail & { previewTruncated?: boolean }) | null> {
    const detail = await this.fetchFullClip(id);
    if (!detail || signal?.aborted) return null;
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
        const detail = await (this.imageDetailCache.get(id) ??
          this.pendingDetails.get(id)?.promise);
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
    const detail = this.imageDetailCache.get(id) ?? (await this.pendingDetails.get(id)?.promise);
    if (detail && !detail.imageText.length) {
      try {
        const lines = await invoke<ImageTextLine[]>('get_image_text', { id });
        if (this.imageDetailCache.get(id) !== detail) return;
        detail.imageText = lines;
      } catch (error) {
        if (this.imageDetailCache.get(id) !== detail) return;
        this.invalidate(id);
        toastStore.add(userError(error), 'error');
        return;
      }
    }
    for (const listener of this.imageTextListeners) listener(id);
  }

  refresh(id?: string) {
    const current = this.current;
    if (!id || current?.id === id || this.stale?.id === id || this.pendingDetails.has(id))
      this.revision++;
    if (current && 'text' in current && (!id || current.id === id)) this.stale = current;
    if (id) this.invalidate(id);
    else this.clear(true);
  }

  invalidate(id: string) {
    this.checked.delete(id);
    if (untrack(() => this.current?.id) === id) this.current = null;
    this.pendingDetails.get(id)?.cancel();
    this.pendingDetails.delete(id);
    this.fullClipCache.delete(id);
    this.imageDetailCache.delete(id);
  }

  remove(id: string) {
    if (this.stale?.id === id) this.stale = null;
    this.transfers.get(id)?.controller.abort();
    this.remote.delete(id);
    this.errors.delete(id);
    this.invalidate(id);
  }

  clear(keepActive = false) {
    if (!keepActive) {
      this.stale = null;
      for (const transfer of this.transfers.values()) transfer.controller.abort();
      this.errors.clear();
    }
    for (const id of this.remote.keys())
      if (!keepActive || !this.transfers.has(id)) this.remote.delete(id);
    this.current = null;
    for (const pending of this.pendingDetails.values()) pending.cancel();
    this.pendingDetails.clear();
    this.fullClipCache.clear();
    this.clearImageCache();
    this.clearFileStatus();
  }
}

export const clipDetails = new ClipDetails();

export function trackTransfer(itemId: () => string | null) {
  let receiving: string | undefined;
  let completed = $state(false);
  $effect(() => {
    const id = itemId();
    const previous = receiving;
    receiving = id && clipDetails.progress.has(id) ? id : undefined;
    if (!id || receiving || previous !== id || !untrack(() => clipDetails.remote.get(id)?.ready))
      return;
    completed = true;
    const timer = setTimeout(() => (completed = false), 1500);
    return () => {
      clearTimeout(timer);
      completed = false;
    };
  });
  return () => completed;
}

export function trackSplitTable(detail: () => ClipDetail | null, hasHtml: () => boolean) {
  const content = trackSplitContent(detail, hasHtml);
  return () => {
    const value = content();
    return value ? !!value.columns : value;
  };
}

export function trackSplitContent(detail: () => ClipDetail | null, hasHtml: () => boolean) {
  let resolved = $state.raw<{ source: ClipDetail; content: Content | null }>();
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
    if (!source) {
      resolved = undefined;
      return;
    }
    const signal = getAbortSignal();
    void clipDetails
      .forSplit(source, hasHtml())
      .then((content) => {
        if (!signal.aborted) resolved = { source, content };
      })
      .catch((error) => {
        if (signal.aborted) return;
        resolved = { source, content: null };
        toastStore.add(userError(error, 'loadContentFailed'), 'error');
      });
  });
  return () => {
    if (!candidate) return false;
    if (resolved?.source.id === candidate.id && resolved.source.text === candidate.text)
      return resolved.content;
  };
}
