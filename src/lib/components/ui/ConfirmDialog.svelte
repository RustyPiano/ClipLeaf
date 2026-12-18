<script lang="ts">
  import Button from './Button.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { i18n } from '$lib/i18n';

  const t = $derived(i18n.t);
  const compact = $derived(!confirmStore.options?.message);
  const ACCEPT_ID = 'confirm-dialog-accept';
  const CANCEL_ID = 'confirm-dialog-cancel';
  const TITLE_ID = 'confirm-dialog-title';
  const MESSAGE_ID = 'confirm-dialog-message';
  let dialog: HTMLDialogElement;

  $effect(() => {
    if (confirmStore.open) {
      dialog.showModal();
      document.getElementById(confirmStore.options?.destructive ? CANCEL_ID : ACCEPT_ID)!.focus();
    } else if (dialog.open) {
      dialog.close();
    }
  });
</script>

<dialog
  bind:this={dialog}
  role="alertdialog"
  aria-labelledby={TITLE_ID}
  aria-describedby={compact ? undefined : MESSAGE_ID}
  oncancel={() => confirmStore.cancel()}
  class={compact
    ? 'settings-dialog w-[calc(100%-2rem)] max-w-72 space-y-4 p-5'
    : 'm-auto w-[calc(100%-2rem)] max-w-md space-y-4 rounded-lg border border-border bg-card p-6 text-card-foreground shadow-lg backdrop:bg-background/80 backdrop:backdrop-blur-sm'}
>
  {#if confirmStore.options}
    <h3 id={TITLE_ID} class="font-semibold" class:text-lg={!compact}>
      {confirmStore.options.title}
    </h3>
    {#if confirmStore.options.message}
      <p id={MESSAGE_ID} class="text-sm text-muted-foreground">{confirmStore.options.message}</p>
    {/if}
    <div class={compact ? 'flex justify-end gap-2' : 'flex justify-end gap-3 pt-2'}>
      <Button
        id={CANCEL_ID}
        size={compact ? 'sm' : 'default'}
        variant="outline"
        onclick={() => confirmStore.cancel()}
      >
        {confirmStore.options.cancelLabel ?? t.cancel}
      </Button>
      <Button
        id={ACCEPT_ID}
        size={compact ? 'sm' : 'default'}
        variant={confirmStore.options.destructive ? 'destructive' : 'default'}
        onclick={() => confirmStore.confirm()}
      >
        {confirmStore.options.confirmLabel ?? t.confirm}
      </Button>
    </div>
  {/if}
</dialog>
