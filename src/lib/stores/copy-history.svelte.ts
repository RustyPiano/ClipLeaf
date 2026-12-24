import { invoke } from '@tauri-apps/api/core';
import type { ClipItem, CopyHistoryCursor, CopyHistoryPage } from '$lib/types';
import { userError } from '$lib/utils/user-error';
import { toastStore } from './toast.svelte';

type Direction = 'newer' | 'older';

export function copyTime(item: ClipItem) {
  return item.copiedAt ?? item.timestamp;
}

function compareCopies(a: ClipItem, b: ClipItem) {
  return copyTime(b) - copyTime(a) || (a.id < b.id ? 1 : a.id > b.id ? -1 : 0);
}

export class CopyHistory {
  items = $state.raw<ClipItem[]>([]);
  loading = $state(true);
  hasNewer = $state(false);
  hasOlder = $state(false);
  private reads = new Map<Direction | 'initial', Set<string>>();
  private incoming: ClipItem[] = [];
  private deleted?: ClipItem;
  private revision = 0;

  constructor(
    readonly anchor: ClipItem,
    readonly originalIndex: number,
    private readonly deleting?: ReadonlySet<string>
  ) {}

  get visibleItems() {
    const deleting = this.deleting;
    return deleting?.size ? this.items.filter((item) => !deleting.has(item.id)) : this.items;
  }

  private request(id: string, cursor: CopyHistoryCursor | null, limit = 50) {
    return invoke<CopyHistoryPage>('get_copy_history', { id, limit, cursor });
  }

  async load() {
    const removed = new Set<string>();
    this.reads.set('initial', removed);
    const revision = this.revision;
    const page = await this.request(this.anchor.id, null);
    if (this.reads.get('initial') !== removed) return;
    this.reads.delete('initial');
    this.items = this.withCaptures(
      page.items.filter((item) => !removed.has(item.id)),
      page.hasNewer
    );
    this.hasOlder = page.hasOlder;
    this.loading = false;
    if (revision !== this.revision) await this.refresh(0);
  }

  async refresh(changed: number) {
    const revision = ++this.revision;
    const rows = this.visibleItems;
    if (!rows.length) return;
    const updates = new Map<string, ClipItem>();
    try {
      const limit = Math.min(10000, rows.length + changed);
      for (const row of rows) {
        if (updates.has(row.id)) continue;
        const page = await this.request(row.id, null, limit);
        if (revision !== this.revision) return;
        for (const item of page.items) updates.set(item.id, item);
      }
      const original = new Set(rows);
      this.items = this.items.map((item) =>
        original.has(item) ? (updates.get(item.id) ?? item) : item
      );
    } catch (error) {
      if (revision === this.revision)
        toastStore.add(userError(error, 'loadHistoryFailed'), 'error');
    }
  }

  private withCaptures(rows: ClipItem[], hasNewer: boolean) {
    this.hasNewer = hasNewer;
    const captures = this.incoming;
    this.incoming = [];
    return hasNewer || !captures.length ? rows : [...captures, ...rows].sort(compareCopies);
  }

  async loadMore(direction: Direction): Promise<number> {
    const revision = this.revision;
    const newer = direction === 'newer';
    if (this.reads.has(direction) || !(newer ? this.hasNewer : this.hasOlder)) return 0;
    const items = this.visibleItems;
    const edge = items[newer ? 0 : items.length - 1];
    if (!edge) return 0;
    const boundary = { time: copyTime(edge), id: edge.id };
    const id = items.some((item) => item.id === this.anchor.id) ? this.anchor.id : edge.id;
    const removed = new Set<string>();
    this.reads.set(direction, removed);
    try {
      const page = await this.request(id, newer ? { newer: boundary } : { older: boundary });
      if (this.reads.get(direction) !== removed) return 0;
      if (this.revision !== revision) {
        this.reads.delete(direction);
        return this.loadMore(direction);
      }
      const existing = new Set(this.items.map((item) => item.id));
      const rows = page.items.filter((item) => !existing.has(item.id) && !removed.has(item.id));
      if (newer) {
        const previous = this.items.length;
        this.items = this.withCaptures([...rows, ...this.items], page.hasNewer);
        return this.items.length - previous;
      }
      this.hasOlder = page.hasOlder;
      this.items = [...this.items, ...rows];
      return rows.length;
    } catch (error) {
      if (newer) this.incoming = [];
      if (this.reads.has(direction)) toastStore.add(userError(error, 'loadHistoryFailed'), 'error');
      return 0;
    } finally {
      if (this.reads.get(direction) === removed) this.reads.delete(direction);
    }
  }

  cancel() {
    this.revision++;
    this.reads.clear();
  }

  remove(ids: Set<string>) {
    for (const removed of this.reads.values()) {
      for (const id of ids) removed.add(id);
    }
    this.items = this.items.filter((item) => !ids.has(item.id));
    this.incoming = this.incoming.filter((item) => !ids.has(item.id));
  }

  capture(item: ClipItem) {
    this.remove(new Set([item.id]));
    if (this.loading || this.reads.has('newer')) this.incoming.push(item);
    else if (!this.hasNewer) this.items = [item, ...this.items].sort(compareCopies);
  }

  rememberDeleted(id: string) {
    this.deleted = this.items.find((item) => item.id === id);
  }

  restore(id: string) {
    const item = this.deleted;
    if (!item || item.id !== id) return;
    this.deleted = undefined;
    this.items = [...this.items.filter((row) => row.id !== item.id), item].sort(compareCopies);
  }
}
