<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLDialogAttributes } from 'svelte/elements';
  import { followHeight, motionDuration, motionEasing } from '$lib/motion';

  let {
    close,
    autofocus,
    card,
    class: className,
    children,
    ...props
  }: Omit<HTMLDialogAttributes, 'class' | 'autofocus' | 'onclose' | 'oncancel'> & {
    close: () => void;
    autofocus?: string;
    card?: string;
    class?: string;
    children: Snippet;
  } = $props();

  let leaving = false;

  function open(dialog: HTMLDialogElement) {
    const host = dialog.closest('[data-os]')!;
    if (dialog.parentElement !== host) host.append(dialog);
    leaving = false;
    delete dialog.dataset.leaving;
    dialog.ariaHidden = null;
    if (!dialog.open) dialog.showModal();
    if (autofocus) {
      const target = dialog.querySelector<HTMLElement>(autofocus)!;
      target.focus();
      if (target instanceof HTMLInputElement) target.select();
    }
    const duration = motionDuration('base');
    dialog.firstElementChild!.animate(
      [
        { translate: '0 6px', scale: 0.985 },
        { translate: 'none', scale: 'none' },
      ],
      { duration, easing: motionEasing() }
    );
    return { duration, css: (t: number) => `opacity:${t}` };
  }

  function shut(dialog: HTMLDialogElement) {
    leaving = true;
    dialog.dataset.leaving = '';
    dialog.ariaHidden = 'true';
    dialog.close();
    return { duration: motionDuration('fast'), css: (t: number) => `opacity:${t}` };
  }

  function presence(dialog: HTMLDialogElement) {
    return () => (dialog.inert ? shut(dialog) : open(dialog));
  }
</script>

<div class="contents">
  <dialog
    {...props}
    {@attach (dialog) => () => dialog.remove()}
    transition:presence|global
    oncancel={(event) => {
      event.preventDefault();
      close();
    }}
    onclose={({ currentTarget }) => !leaving && !currentTarget.open && close()}
  >
    <div class={['settings-dialog', card]} {@attach followHeight}>
      <div class={['rounded-[inherit]', className]}>{@render children()}</div>
    </div>
  </dialog>
</div>

<style>
  dialog {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    max-width: none;
    max-height: none;
    place-items: center;
    overflow: hidden;
    border-radius: 16px;
    background: var(--dialog-scrim);
    color: inherit;
  }
  :global([data-os='win']) dialog {
    border-radius: 8px;
  }
  dialog[open],
  dialog[data-leaving] {
    display: grid;
  }
  dialog[data-leaving] {
    z-index: 10000;
    pointer-events: none;
  }
  dialog::backdrop {
    display: none;
  }
</style>
