<script lang="ts">
  import { onMount } from 'svelte';
  import { AlertCircle, Clock, Loader2, RefreshCw } from 'lucide-svelte';
  import Button from './ui/Button.svelte';
  import QrCodePreview from './preview/QrCodePreview.svelte';
  import { i18n } from '$lib/i18n';
  import { phoneText } from '$lib/i18n/phone';
  import { phoneLink } from '$lib/stores/phone.svelte';
  import { userError } from '$lib/utils/user-error';

  let { restoreFocus }: { restoreFocus: () => void } = $props();

  const labels = $derived(phoneText[i18n.locale]);
  const t = $derived(i18n.t);
  const pending = $derived(!!phoneLink.dialog?.pending);
  let dialog: HTMLDialogElement;
  let issued = $state(false);
  let error = $state('');
  let request: Promise<boolean> | null = null;
  let disposed = false;
  const url = $derived(
    issued && phoneLink.status.state === 'waiting' ? phoneLink.status.url : null
  );
  const expired = $derived(issued && phoneLink.status.state === 'idle');

  async function generate() {
    error = '';
    issued = false;
    const current: Promise<boolean> = phoneLink.start().then(
      () => true,
      (reason) => {
        if (!disposed && request === current) error = userError(reason, 'phoneLinkFailed');
        return false;
      }
    );
    request = current;
    const ok = await current;
    if (!disposed && request === current) issued = ok;
  }

  onMount(() => {
    dialog.showModal();
    void generate();
    return () => {
      disposed = true;
      void request?.then((ok) => {
        if (ok && phoneLink.status.state === 'waiting') phoneLink.cancel();
      });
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
        {pending ? labels.scanToSend : labels.scan}
      </p>
    </div>
    {#if error}
      <p
        role="alert"
        class="flex items-start gap-2.5 rounded-lg border border-destructive/25 bg-destructive/8 px-3.5 py-2.5 text-sm text-destructive"
      >
        <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
        <span class="leading-relaxed">{error}</span>
      </p>
    {:else}
      <div
        class="flex flex-col items-center gap-3 rounded-lg border border-border bg-muted/45 px-4 pt-5 pb-4"
      >
        <div class="flex h-52 w-52 items-center justify-center">
          {#if url}
            <div class="qb-fade-enter">
              <QrCodePreview text={url} class="h-52 w-52" label={labels.qrLabel} />
            </div>
          {:else if expired}
            <Clock class="h-6 w-6 text-muted-foreground" strokeWidth={1.75} aria-hidden="true" />
          {:else}
            <Loader2 class="h-5 w-5 animate-spin text-muted-foreground" aria-hidden="true" />
          {/if}
        </div>
        <p role="status" class="flex items-center gap-2 text-xs text-muted-foreground">
          {#if url}
            <span
              class="qb-pulse h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--success-accent)]"
              aria-hidden="true"
            ></span>
            <span>{labels.waiting}</span>
          {:else if expired}
            <span class="font-medium text-foreground">{labels.expired}</span>
          {:else}
            <span>{labels.generating}</span>
          {/if}
        </p>
      </div>
    {/if}
    <div class="flex flex-wrap justify-end gap-2 pt-1">
      <Button
        variant="outline"
        size="sm"
        class="rounded-lg"
        onclick={() => phoneLink.closeDialog()}
      >
        {error || expired ? t.close : t.cancel}
      </Button>
      {#if error || expired}
        <Button size="sm" class="gap-1.5 rounded-lg" onclick={generate}>
          <RefreshCw class="h-3.5 w-3.5" aria-hidden="true" />
          {error ? labels.retry : labels.regenerate}
        </Button>
      {/if}
    </div>
  </div>
</dialog>
