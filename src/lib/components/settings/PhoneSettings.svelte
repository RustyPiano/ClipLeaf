<script lang="ts">
  import { onMount } from 'svelte';
  import { Loader2, Smartphone } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import { phoneText } from '$lib/i18n/phone';
  import { phoneLink } from '$lib/stores/phone.svelte';
  import PhonePairPanel from './PhonePairPanel.svelte';
  import Button from '../ui/Button.svelte';

  let { focusAction }: { focusAction: () => boolean } = $props();
  const labels = $derived(phoneText[i18n.locale]);
  let ready = $state(false);
  let disconnected = $state(false);

  function focus(node: HTMLButtonElement) {
    if (focusAction()) node.focus({ preventScroll: true });
  }

  async function disconnect() {
    disconnected = true;
    await phoneLink.disconnect();
  }

  onMount(() => {
    void phoneLink.initialize().then(() => (ready = true));
  });
</script>

<div class="flex min-h-[min(390px,70vh)] flex-col items-center justify-center gap-3 text-center">
  {#if !ready}
    <span class="qb-wait">
      <Loader2 class="size-5 animate-spin" aria-label={labels.generating} />
    </span>
  {:else if phoneLink.connected || phoneLink.reconnecting}
    <Smartphone class="size-10 text-muted-foreground" aria-hidden="true" />
    <b role="status">{phoneLink.title}</b>
    <Button size="sm" variant="outline" {@attach focus} onclick={disconnect}>
      {labels.disconnect}
    </Button>
  {:else if disconnected}
    <Button size="sm" {@attach focus} onclick={() => (disconnected = false)}>
      {labels.connect}
    </Button>
  {:else}
    <PhonePairPanel />
    <p class="text-sm text-muted-foreground">{labels.cardText}</p>
  {/if}
</div>
