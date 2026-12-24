import type { Toast, ToastType } from '$lib/types';

class ToastStore {
  toasts = $state<Toast[]>([]);
  private counter = 0;

  undo(id?: number) {
    const toast = this.toasts.findLast(
      (entry) => entry.undo && (id === undefined || entry.id === id)
    );
    if (!toast?.undo) return false;
    toast.dismiss();
    toast.undo();
    return true;
  }

  action(message: string, label: string, callback: () => void, expire?: () => void) {
    const dismiss = this.show(
      {
        message,
        type: 'info',
        action: {
          label,
          run: () => {
            dismiss();
            callback();
          },
        },
      },
      expire
    );
    return dismiss;
  }

  add(message: string, type: ToastType = 'info', undo?: () => void, expire?: () => void) {
    return this.show({ message, type, undo }, expire);
  }

  private show(entry: Pick<Toast, 'message' | 'type' | 'undo' | 'action'>, expire?: () => void) {
    const id = ++this.counter;
    const duration = entry.undo || entry.action ? 8000 : 2000;
    let paused = false;
    let timer: ReturnType<typeof setTimeout>;
    const dismiss = () => {
      clearTimeout(timer);
      this.toasts = this.toasts.filter((toast) => toast.id !== id);
    };
    const schedule = () =>
      setTimeout(() => {
        dismiss();
        expire?.();
      }, duration);
    const hold = (active: boolean) => {
      if (active === paused || !this.toasts.some((toast) => toast.id === id)) return;
      paused = active;
      if (active) clearTimeout(timer);
      else timer = schedule();
    };
    this.toasts.push({ ...entry, id, dismiss, hold });
    timer = schedule();
    return dismiss;
  }
}

export const toastStore = new ToastStore();
