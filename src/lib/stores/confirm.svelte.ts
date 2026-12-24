interface ConfirmOptions {
  title: string;
  message?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  destructive?: boolean;
}

class ConfirmStore {
  open = $state(false);
  options = $state<ConfirmOptions | null>(null);
  #resolve: ((value: boolean) => void) | null = null;

  ask(options: ConfirmOptions, signal?: AbortSignal): Promise<boolean> {
    if (signal?.aborted) return Promise.resolve(false);
    this.#settle(false);
    this.options = options;
    this.open = true;
    return new Promise<boolean>((resolve) => {
      const cancel = () => this.cancel();
      signal?.addEventListener('abort', cancel);
      this.#resolve = (value) => {
        signal?.removeEventListener('abort', cancel);
        resolve(value);
      };
    });
  }

  confirm() {
    this.#settle(true);
  }

  cancel() {
    this.#settle(false);
  }

  #settle(value: boolean) {
    if (!this.#resolve) return;
    const resolve = this.#resolve;
    this.#resolve = null;
    this.open = false;
    resolve(value);
  }
}

export const confirmStore = new ConfirmStore();
