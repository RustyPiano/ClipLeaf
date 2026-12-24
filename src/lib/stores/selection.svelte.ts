import type { SelectionRequest, TemplateForm } from './clip-actions.svelte';
import type { ClipItem } from '$lib/types';
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { RequestSequencer } from '$lib/utils/request-sequencer';

export type QuickBarPanel = 'recent' | 'pinned';
type Item = { id: string };

function clampIndex(index: number, itemCount: number) {
  return Math.max(0, Math.min(index, itemCount - 1));
}

class SelectionStore {
  panel = $state<QuickBarPanel>('recent');
  selectedId = $state<string | null>(null);
  selectedIds = new SvelteSet<string>();
  pendingTake = $state<TemplateForm | SelectionRequest>();
  get pendingSelection() {
    return this.pendingTake && 'intent' in this.pendingTake ? this.pendingTake : undefined;
  }
  private uses = new RequestSequencer();
  private selectionRevision = 0;
  private span: { id: string; added: boolean }[] = [];
  private retained = new SvelteMap<string, ClipItem>();

  index(items: readonly Item[]) {
    return Math.max(
      0,
      items.findIndex((item) => item.id === this.selectedId)
    );
  }

  retain(items: readonly ClipItem[]) {
    if (!this.selectedIds.size) return;
    for (const item of items) {
      if (this.selectedIds.has(item.id)) this.retained.set(item.id, item);
    }
  }

  patch(id: string, changes: Partial<ClipItem>) {
    const item = this.retained.get(id);
    if (item) this.retained.set(id, { ...item, ...changes });
  }

  retainedItem(id: string) {
    return this.retained.get(id);
  }

  selectedItems(items: readonly ClipItem[]) {
    if (!this.selectedIds.size) return [];
    const byId = new Map(items.map((item) => [item.id, item]));
    return [...this.selectedIds].flatMap((id) => byId.get(id) ?? this.retained.get(id) ?? []);
  }

  setSelectedIndex(index: number, items: readonly Item[]) {
    this.cancelUse();
    this.selectedId = items[clampIndex(index, items.length)]?.id ?? null;
  }

  move(delta: number, items: readonly Item[]) {
    this.clearSelection();
    const count = items.length;
    this.setSelectedIndex(count ? (this.index(items) + delta + count) % count : 0, items);
  }

  extendSelection(delta: number, items: readonly Item[]) {
    const index = this.index(items);
    const current = items[index];
    if (!current) return;
    if (this.span.at(-1)?.id !== current.id) {
      this.span = [];
      this.include(current.id);
    }
    const next = items[index + delta];
    if (!next) return;
    this.setSelectedIndex(index + delta, items);
    if (this.span.at(-2)?.id === next.id) {
      const last = this.span.pop()!;
      if (last.added) this.remove(last.id);
    } else this.include(next.id);
  }

  private include(id: string) {
    this.selectionRevision++;
    this.span.push({ id, added: !this.selectedIds.has(id) });
    this.selectedIds.add(id);
  }

  extendTo(id: string, items: readonly Item[]) {
    const end = items.findIndex((item) => item.id === id);
    const last = [...this.selectedIds].at(-1);
    const start = items.findIndex((item) => item.id === last);
    const step = start > end ? -1 : 1;
    this.setSelectedIndex(end, items);
    this.span = [];
    this.selectionRevision++;
    for (let i = start < 0 ? end : start; i !== end + step; i += step)
      this.selectedIds.add(items[i].id);
  }

  reorder(ids: string[]) {
    this.cancelUse();
    this.span = [];
    this.selectionRevision++;
    this.selectedIds.clear();
    for (const id of ids) this.selectedIds.add(id);
  }

  resetCursor() {
    this.selectedId = null;
    this.span = [];
  }

  reset(panel: QuickBarPanel = 'recent') {
    this.cancelUse();
    this.panel = panel;
    this.resetCursor();
    this.clearSelection();
  }

  private remove(id: string) {
    this.selectionRevision++;
    this.retained.delete(id);
    this.selectedIds.delete(id);
  }

  forget(id: string) {
    if (!this.selectedIds.has(id)) return;
    this.cancelUse();
    this.span = [];
    this.remove(id);
  }

  toggleSelected(id: string) {
    this.cancelUse();
    this.span = [];
    if (this.selectedIds.has(id)) this.remove(id);
    else {
      this.selectionRevision++;
      this.selectedIds.add(id);
    }
  }

  editFields() {
    this.beginUse();
    this.selectionRevision++;
    if (this.pendingSelection) this.pendingSelection.missing = undefined;
  }

  selectionCleanup() {
    const revision = this.selectionRevision;
    return () => {
      if (revision === this.selectionRevision) this.clearSelection();
    };
  }

  clearSelection() {
    if (this.selectedIds.size) {
      this.selectionRevision++;
      this.cancelUse();
    }
    this.span = [];
    this.retained.clear();
    this.selectedIds.clear();
  }

  cancelUse() {
    this.pendingTake = undefined;
    this.beginUse();
  }
  beginUse() {
    return this.uses.next();
  }
  isCurrentUse(revision: number) {
    return this.uses.isCurrent(revision);
  }
}

export const selectionStore = new SelectionStore();
