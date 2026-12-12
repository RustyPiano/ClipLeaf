import type { Toast } from '$lib/types';

const TOAST_DURATION_MS = 2000;

class ToastStore {
  toasts = $state<Toast[]>([]);
  private counter = 0;

  clearUndo() {
    this.toasts = this.toasts.filter((toast) => !toast.undo);
  }

  add(message: string, type: Toast['type'] = 'info', undo?: () => void) {
    if (undo) this.clearUndo();
    const id = ++this.counter;
    const toast = { id, message, type, undo };
    this.toasts.push(toast);

    setTimeout(
      () => {
        this.toasts = this.toasts.filter((t) => t.id !== id);
      },
      undo ? 5000 : TOAST_DURATION_MS
    );
  }
}

export const toastStore = new ToastStore();
