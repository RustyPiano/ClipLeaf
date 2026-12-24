import { invoke } from '@tauri-apps/api/core';
import type { ClipItem } from '$lib/types';

class Practice {
  open = $state(false);
  result = $state.raw<Pick<ClipItem, 'content' | 'id' | 'imageVersion'> | null>(null);

  close() {
    this.open = false;
  }

  async take(item: ClipItem) {
    await invoke('copy_to_system_clipboard', { clipId: item.id, action: 'copy' });
    this.result = item;
    this.close();
  }

  async takeText(text: string) {
    await invoke('copy_plain_text', { text });
    this.result = { content: text, id: '' };
    this.close();
  }
}

export const practice = new Practice();
