import type { ClipItem } from '$lib/types';
import { selectionStore } from './selection.svelte';

type PracticeResult = Pick<ClipItem, 'content' | 'id' | 'imageVersion'>;

class Practice {
  open = $state(false);
  result = $state.raw<PracticeResult | null>(null);

  close() {
    if (!this.open) return;
    selectionStore.cancelUse();
    this.open = false;
  }

  take(result: PracticeResult | string) {
    if (!this.open) return false;
    this.result = typeof result === 'string' ? { content: result, id: '' } : result;
    this.close();
    return true;
  }
}

export const practice = new Practice();
