<script lang="ts">
  import { onMount } from 'svelte';
  import { AlertCircle, Clock, Loader2, RefreshCw } from 'lucide-svelte';
  import Button from '../ui/Button.svelte';
  import Swap from '../ui/Swap.svelte';
  import SwapLabel from '../ui/SwapLabel.svelte';
  import { expand } from '$lib/motion';
  import QrCodePreview from '../preview/QrCodePreview.svelte';
  import { i18n } from '$lib/i18n';
  import { phoneText } from '$lib/i18n/phone';
  import { phoneLink } from '$lib/stores/phone.svelte';
  import { userError } from '$lib/utils/user-error';

  const labels = $derived(phoneText[i18n.locale]);
  let issued = $state<string | null>(null);
  let error = $state('');
  let disposed = false;
  let request: Promise<string | null>;
  const url = $derived(
    issued === phoneLink.status.sessionId && phoneLink.status.state === 'waiting'
      ? phoneLink.status.url
      : null
  );
  const expired = $derived(issued !== null && phoneLink.status.sessionId !== issued);

  const step = $derived(url ?? (expired ? 'expired' : 'generating'));

  export function canRetry() {
    return !!error || expired;
  }

  async function generate() {
    error = '';
    issued = null;
    request = phoneLink.start().catch((reason) => {
      if (!disposed) error = userError(reason, 'phoneLinkFailed');
      return null;
    });
    const session = await request;
    if (!disposed) issued = session;
  }

  onMount(() => {
    void generate();
    return () => {
      disposed = true;
      void request.then((session) => {
        if (session && phoneLink.status.state === 'waiting') phoneLink.cancel(session);
      });
    };
  });
</script>

<div class="flex flex-col items-center justify-center">
  <Swap value={!!error}>
    {#if error}
      <p
        role="alert"
        class="flex items-start gap-2.5 rounded-lg border border-destructive/25 bg-destructive/8 px-3.5 py-2.5 text-sm text-destructive"
      >
        <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
        <span class="leading-relaxed">{error}</span>
      </p>
    {:else}
      <div class="flex flex-col items-center gap-3 py-2">
        <Swap value={step} class="size-52">
          <div class="flex size-52 items-center justify-center">
            {#if url}
              <QrCodePreview text={url} class="h-52 w-52" label={labels.qrLabel} />
            {:else if expired}
              <Clock class="h-6 w-6 text-muted-foreground" strokeWidth={1.75} aria-hidden="true" />
            {:else}
              <Loader2 class="h-5 w-5 animate-spin text-muted-foreground" aria-hidden="true" />
            {/if}
          </div>
        </Swap>
        <p role="status" class="flex items-center text-xs text-muted-foreground">
          <SwapLabel value={step} class="gap-2">
            {#if url}
              <span
                class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--success-accent)]"
                aria-hidden="true"
              ></span>
              <span>{labels.waiting}</span>
            {:else if expired}
              <span class="font-medium text-foreground">{labels.expired}</span>
            {:else}
              <span>{labels.generating}</span>
            {/if}
          </SwapLabel>
        </p>
      </div>
    {/if}
  </Swap>
  {#if error || expired}
    <div transition:expand class="pt-3">
      <Button size="sm" class="gap-1.5 rounded-lg" onclick={generate}>
        <RefreshCw class="h-3.5 w-3.5" aria-hidden="true" />
        {error ? labels.retry : labels.regenerate}
      </Button>
    </div>
  {/if}
</div>
