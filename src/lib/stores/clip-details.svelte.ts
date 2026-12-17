import { SvelteMap } from 'svelte/reactivity';
import { invoke } from '@tauri-apps/api/core';
import { toastStore } from './toast.svelte';
import { userError } from '$lib/utils/user-error';
import type { ClipDetail } from '$lib/types';

const FULL_CLIP_CACHE_LIMIT = 16;
const IMAGE_DETAIL_CACHE_LIMIT = 4;
const MAX_CACHEABLE_CONTENT_LENGTH = 256 * 1024;

class ClipDetails {
  private missingFiles = new SvelteMap<string, ReadonlySet<number>>();
  private pendingDetails = new Map<string, Promise<ClipDetail | null>>();
  private fullClipCache = new Map<string, ClipDetail>();
  private imageDetailCache = new Map<string, ClipDetail>();

  fileMissing(id: string) {
    return this.missingFiles.has(id);
  }

  missingIndices(id: string) {
    return this.missingFiles.get(id) ?? new Set<number>();
  }

  clearFileStatus() {
    this.missingFiles.clear();
  }

  async checkFiles(id: string, signal: AbortSignal) {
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

  async fetchFullClip(id: string): Promise<ClipDetail | null> {
    const cached = this.getCachedFullClip(id);
    if (cached) return cached;

    const pending = this.pendingDetails.get(id);
    if (pending) return pending;
    const request: Promise<ClipDetail | null> = invoke<ClipDetail | null>('get_clip', { id })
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
        if (this.pendingDetails.get(id) === request) this.pendingDetails.delete(id);
      });
    this.pendingDetails.set(id, request);
    return request;
  }

  async forActions(id: string, signal: AbortSignal) {
    const detail = await this.fetchFullClip(id);
    if (!detail || signal.aborted) return null;
    if (!detail.truncated && !detail.originalText) return detail;
    const complete = await invoke<ClipDetail | null>('get_clip', { id, forActions: true });
    if (!complete || complete.truncated) throw new Error('Incomplete clip');
    return complete;
  }

  invalidate(id: string) {
    this.pendingDetails.delete(id);
    this.fullClipCache.delete(id);
  }

  remove(id: string) {
    this.invalidate(id);
    this.imageDetailCache.delete(id);
    this.missingFiles.delete(id);
  }

  clear() {
    this.pendingDetails.clear();
    this.fullClipCache.clear();
    this.imageDetailCache.clear();
    this.clearFileStatus();
  }
}

export const clipDetails = new ClipDetails();
