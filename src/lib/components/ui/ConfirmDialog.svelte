<script lang="ts">
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { i18n } from '$lib/i18n';

  const t = $derived(i18n.t);
  const compact = $derived(!confirmStore.options?.message);
  const ACCEPT_ID = 'confirm-dialog-accept';
  const CANCEL_ID = 'confirm-dialog-cancel';
  const TITLE_ID = 'confirm-dialog-title';
  const MESSAGE_ID = 'confirm-dialog-message';
</script>

{#if confirmStore.open && confirmStore.options}
  {@const options = confirmStore.options}
  <Dialog
    role="alertdialog"
    aria-labelledby={TITLE_ID}
    aria-describedby={compact ? undefined : MESSAGE_ID}
    close={() => confirmStore.cancel()}
    autofocus={'#' + (options.destructive ? CANCEL_ID : ACCEPT_ID)}
    card={compact ? 'w-[calc(100%-2rem)] max-w-72' : 'w-[calc(100%-2rem)] max-w-md'}
    class={compact ? 'space-y-4 p-5' : 'space-y-4 p-6'}
  >
    <h3 id={TITLE_ID} class="font-semibold" class:text-lg={!compact}>
      {options.title}
    </h3>
    {#if options.message}
      <p id={MESSAGE_ID} class="text-sm text-muted-foreground">{options.message}</p>
    {/if}
    <div class={compact ? 'flex justify-end gap-2' : 'flex justify-end gap-3 pt-2'}>
      <Button
        id={CANCEL_ID}
        size={compact ? 'sm' : 'default'}
        variant="outline"
        onclick={() => confirmStore.cancel()}
      >
        {options.cancelLabel ?? t.cancel}
      </Button>
      <Button
        id={ACCEPT_ID}
        size={compact ? 'sm' : 'default'}
        variant={options.destructive ? 'destructive' : 'default'}
        onclick={() => confirmStore.confirm()}
      >
        {options.confirmLabel ?? t.confirm}
      </Button>
    </div>
  </Dialog>
{/if}
