import { invoke } from '@tauri-apps/api/core';
import { tick } from 'svelte';
import { ONBOARDING_START_ID, SEARCH_INPUT_ID } from '$lib/constants';
import type { ClipItem } from '$lib/types';

class Practice {
  open = $state(false);
  result = $state.raw<Pick<ClipItem, 'content' | 'id' | 'imageVersion'> | null>(null);

  async show() {
    this.open = true;
    await tick();
    document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
  }

  close() {
    if (!this.open) return;
    this.open = false;
    void tick().then(() =>
      document.getElementById(ONBOARDING_START_ID)?.focus({ preventScroll: true })
    );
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
