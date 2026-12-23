import type { Toast } from '$lib/types';

class ToastStore {
  toasts = $state<Toast[]>([]);
  private counter = 0;

  clearUndo() {
    this.toasts = this.toasts.filter((toast) => !toast.undo);
  }

  undo(id?: number) {
    const toast = [...this.toasts]
      .reverse()
      .find((entry) => entry.undo && (id === undefined || entry.id === id));
    if (!toast?.undo) return false;
    this.dismiss(toast.id);
    toast.undo();
    return true;
  }

  private dismiss(id: number) {
    this.toasts = this.toasts.filter((toast) => toast.id !== id);
  }

  action(message: string, label: string, callback: () => void) {
    const id = ++this.counter;
    const run = () => {
      this.dismiss(id);
      callback();
    };
    this.toasts.push({ id, message, type: 'info', action: { label, run } });
    setTimeout(() => this.dismiss(id), 8000);
  }

  add(message: string, type: Toast['type'] = 'info', undo?: () => void) {
    const id = ++this.counter;
    this.toasts.push({ id, message, type, undo });
    setTimeout(() => this.dismiss(id), undo ? 8000 : 2000);
    return () => this.dismiss(id);
  }
}

export const toastStore = new ToastStore();
