<script lang="ts">
  import PhonePairPanel from './settings/PhonePairPanel.svelte';
  import Button from './ui/Button.svelte';
  import Dialog from './ui/Dialog.svelte';
  import { i18n } from '$lib/i18n';
  import { phoneText } from '$lib/i18n/phone';
  import { phoneLink, sendSummary } from '$lib/stores/phone.svelte';
  import type { ClipItem } from '$lib/types';

  let { pending }: { pending?: ClipItem } = $props();
  const labels = $derived(phoneText[i18n.locale]);
  const t = $derived(i18n.t);
  let panel = $state<ReturnType<typeof PhonePairPanel>>();
</script>

<Dialog
  aria-labelledby="phone-link-title"
  aria-describedby="phone-link-guide"
  close={() => phoneLink.closeDialog()}
  card="w-[calc(100%-2rem)] max-w-sm"
  class="max-h-[calc(100dvh-2rem)] space-y-4 overflow-y-auto p-5 sm:p-6"
>
  <div class="space-y-1">
    <h3 id="phone-link-title" class="text-base font-semibold">{labels.connect}</h3>
    <p id="phone-link-guide" class="text-sm text-muted-foreground">
      {pending ? labels.scanToSend : labels.cardText}
    </p>
  </div>
  {#if pending}
    <p class="truncate text-sm font-medium">{sendSummary(pending)}</p>
  {/if}
  <PhonePairPanel bind:this={panel} />
  <div class="flex justify-end">
    <Button variant="outline" size="sm" onclick={() => phoneLink.closeDialog()}>
      {panel?.canRetry() ? t.close : t.cancel}
    </Button>
  </div>
</Dialog>
