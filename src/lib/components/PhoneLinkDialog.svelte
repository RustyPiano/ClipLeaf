<script lang="ts">
  import { onMount } from 'svelte';
  import PhonePairPanel from './settings/PhonePairPanel.svelte';
  import Button from './ui/Button.svelte';
  import { i18n } from '$lib/i18n';
  import { phoneText } from '$lib/i18n/phone';
  import { phoneLink, sendSummary } from '$lib/stores/phone.svelte';
  let { restoreFocus }: { restoreFocus: () => void } = $props();

  const labels = $derived(phoneText[i18n.locale]);
  const t = $derived(i18n.t);
  const pending = $derived(phoneLink.dialog?.pending);
  let dialog: HTMLDialogElement;
  let panel = $state<ReturnType<typeof PhonePairPanel>>();
  onMount(() => {
    dialog.showModal();
    return () => {
      if (dialog.open) dialog.close();
      restoreFocus();
    };
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="phone-link-title"
  aria-describedby="phone-link-guide"
  oncancel={(event) => {
    event.preventDefault();
    phoneLink.closeDialog();
  }}
  class="settings-dialog max-h-[calc(100dvh-2rem)] w-[calc(100%-2rem)] max-w-sm overflow-y-auto p-5 sm:p-6"
>
  <div class="space-y-4">
    <div class="space-y-1">
      <h3 id="phone-link-title" class="text-base font-semibold">{labels.connect}</h3>
      <p id="phone-link-guide" class="text-sm text-muted-foreground">
        {labels.scanToSend}
      </p>
    </div>
    {#if pending}
      <p class="truncate text-sm font-medium">{sendSummary(pending.item)}</p>
    {/if}
    <PhonePairPanel bind:this={panel} />
    <div class="flex justify-end">
      <Button variant="outline" size="sm" onclick={() => phoneLink.closeDialog()}>
        {panel?.canRetry() ? t.close : t.cancel}
      </Button>
    </div>
  </div>
</dialog>
