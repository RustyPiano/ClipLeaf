<script lang="ts">
  import { onMount, tick, type Snippet } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { AlertCircle, Check, Clock, Copy, Loader2, RefreshCw } from 'lucide-svelte';
  import { expand, fade } from '$lib/motion';
  import Button from '$lib/components/ui/Button.svelte';
  import Dialog from '$lib/components/ui/Dialog.svelte';
  import Swap from '$lib/components/ui/Swap.svelte';
  import SwapLabel from '$lib/components/ui/SwapLabel.svelte';
  import { i18n } from '$lib/i18n';
  import { deviceText } from '$lib/i18n/devices';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import type { PairingCode, SyncDevice } from '$lib/types';

  let {
    mode,
    peer,
    syncFavorites,
    close,
    paired,
    children,
  }: {
    mode: 'show' | 'enter';
    peer?: SyncDevice;
    syncFavorites: boolean;
    close: () => void;
    paired: (device: SyncDevice) => Promise<void>;
    children: Snippet;
  } = $props();

  const labels = $derived(deviceText[i18n.locale]);
  const t = $derived(i18n.t);
  let content = $state<HTMLDivElement>()!;
  let input = $state<HTMLInputElement>()!;
  let code = $state<PairingCode | null>(null);
  let now = $state(Date.now());
  let connecting = $state(false);
  let copied = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;
  let cleanValue = $state('');
  let error = $state('');
  let errorCode = $state('');
  let active = false;
  let disposed = false;
  const remaining = $derived(code ? Math.max(0, Math.ceil(code.expiresAt - now / 1000)) : 0);
  const expired = $derived(errorCode === 'pairing_expired' || (!!code && remaining === 0));
  const time = $derived(Math.floor(remaining / 60) + ':' + String(remaining % 60).padStart(2, '0'));
  const closable = $derived(expired || (!code && !!error));
  const canRetry = $derived(
    mode === 'enter' &&
      !connecting &&
      !!error &&
      /^[A-Z0-9]{12}$/.test(cleanValue) &&
      !['pairing_code_invalid', 'pairing_expired', 'pairing_both_grouped'].includes(errorCode)
  );

  function message(reason: unknown) {
    const key = reason instanceof Error ? reason.message : String(reason);
    return Object.prototype.hasOwnProperty.call(labels.errors, key)
      ? labels.errors[key as keyof typeof labels.errors]
      : userError(reason);
  }

  onMount(() => {
    let unsubscribe: (() => void) | undefined;
    void listen<{ device: SyncDevice } | { error: string }>('pairing-finished', ({ payload }) => {
      if (!active || disposed) return;
      if ('device' in payload) void finish(payload.device);
      else fail(payload.error);
    }).then(
      (stop) => {
        if (disposed) return stop();
        unsubscribe = stop;
        if (mode === 'show') void generate();
      },
      (reason) => {
        toastStore.add(userError(reason), 'error');
        if (!disposed) close();
      }
    );
    return () => {
      disposed = true;
      clearTimeout(copiedTimer);
      unsubscribe?.();
      if (active)
        void invoke('cancel_pairing').catch((reason) => toastStore.add(message(reason), 'error'));
    };
  });

  $effect(() => {
    if (!code || peer) return;
    const timer = setInterval(() => {
      now = Date.now();
      if (!remaining) clearInterval(timer);
    }, 1000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    if (mode === 'show' && expired && !peer) {
      void tick().then(() => {
        if (!disposed && !content.contains(document.activeElement)) {
          content.querySelector<HTMLButtonElement>('[data-regenerate]')?.focus();
        }
      });
    }
  });

  function group(value: string) {
    return value.match(/.{1,4}/g)?.join(' ') ?? '';
  }

  async function generate() {
    clearTimeout(copiedTimer);
    code = null;
    error = '';
    errorCode = '';
    copied = false;
    active = true;
    try {
      const next = await invoke<PairingCode>('start_pairing');
      if (!active || disposed) return;
      now = Date.now();
      code = next;
    } catch (reason) {
      fail(reason);
    }
  }

  function fail(reason: unknown) {
    if (!active || disposed) return;
    active = false;
    connecting = false;
    code = null;
    const key = reason instanceof Error ? reason.message : String(reason);
    errorCode = key;
    error =
      key === 'pairing_expired'
        ? mode === 'enter'
          ? labels.errors.pairing_expired_enter
          : ''
        : message(reason);
    if (mode === 'enter') {
      input.focus();
      input.select();
    }
  }

  async function finish(device: SyncDevice) {
    if (!active || disposed) return;
    active = false;
    connecting = false;
    error = '';
    errorCode = '';
    await paired(device);
    await tick();
    if (!disposed) content.querySelector('input')?.focus();
  }

  async function submit(value: string) {
    connecting = true;
    active = true;
    error = '';
    errorCode = '';
    try {
      await finish(await invoke<SyncDevice>('join_with_code', { code: value }));
    } catch (reason) {
      fail(reason);
    }
  }

  function readCode() {
    if (connecting) return;
    const clean = (text: string) => text.replace(/[\s-]/g, '').toUpperCase();
    const prefix = clean(input.value.slice(0, input.selectionStart ?? input.value.length));
    const value = clean(input.value);
    const position = group(prefix).length;
    input.value = group(value);
    input.setSelectionRange(position, position);
    cleanValue = value;
    if (!/^[A-Z0-9]{0,12}$/.test(value)) {
      error = labels.errors.pairing_code_invalid;
      errorCode = 'pairing_code_invalid';
      return;
    }
    error = '';
    errorCode = '';
    if (value.length === 12) void submit(value);
  }

  function retrySubmit(event: SubmitEvent) {
    event.preventDefault();
    if (canRetry) void submit(cleanValue);
  }

  async function copyCode() {
    if (!code) return;
    const current = code;
    clearTimeout(copiedTimer);
    copied = false;
    error = '';
    try {
      await invoke('copy_plain_text', { text: group(current.code) });
      if (current === code) {
        copied = true;
        copiedTimer = setTimeout(() => {
          if (current === code) copied = false;
        }, 2000);
      }
    } catch (reason) {
      if (current === code) error = userError(reason, 'copyFailed');
    }
  }
</script>

<Dialog
  aria-labelledby="pairing-title"
  {close}
  autofocus={mode === 'enter' ? 'input' : undefined}
  card="w-[calc(100%-2rem)] max-w-md"
  class="max-h-[calc(100dvh-2rem)] overflow-y-auto"
>
  <Swap value={!!peer}>
    <div
      bind:this={content}
      class={['max-h-[calc(100dvh-2rem)]', !peer && 'overflow-y-auto p-5 sm:p-6']}
    >
      {#if peer}
        <div class="flex max-h-[calc(100dvh-2rem)] flex-col">
          <div class="flex items-start gap-3 px-5 pt-5 pb-3 sm:px-6 sm:pt-5 sm:pb-3.5">
            <div
              class="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-[var(--success-accent)]/12 text-[var(--success-accent)]"
            >
              <Check class="h-4 w-4" strokeWidth={2.25} aria-hidden="true" />
            </div>
            <div class="min-w-0 space-y-0.5">
              <h3
                id="pairing-title"
                class="text-base font-semibold leading-snug [overflow-wrap:anywhere]"
              >
                {i18n.format(labels.paired, { name: peer.name })}
              </h3>
              <p class="text-xs leading-relaxed text-muted-foreground">{labels.pairedSubtitle}</p>
            </div>
          </div>
          <div class="min-h-0 flex-1 overflow-y-auto px-5 sm:px-6">
            {@render children()}
          </div>
        </div>
      {:else if mode === 'enter'}
        <form class="space-y-4" onsubmit={retrySubmit}>
          <div class="space-y-1">
            <h3 id="pairing-title" class="text-base font-semibold">{labels.enter}</h3>
            <p class="text-sm text-muted-foreground">{labels.enterGuide}</p>
            {#if syncFavorites}
              <p class="text-sm text-muted-foreground">{labels.favoritesNotice}</p>
            {/if}
          </div>
          <div>
            <input
              bind:this={input}
              aria-label={labels.code}
              aria-invalid={!!error}
              aria-describedby={error ? 'pairing-code-error' : undefined}
              placeholder="···· ···· ····"
              autocomplete="off"
              autocapitalize="characters"
              spellcheck="false"
              readonly={connecting}
              class={[
                'settings-input-bare w-full rounded-lg border px-4 py-3.5 text-left font-mono text-[clamp(1.25rem,5.5vw,1.75rem)] font-semibold uppercase tracking-[0.08em] [word-spacing:0.25em] transition-colors placeholder:text-muted-foreground/40 focus-visible:outline-none focus-visible:ring-2',
                connecting
                  ? 'cursor-wait bg-muted/60 text-muted-foreground'
                  : 'bg-[var(--settings-control-bg)] text-foreground',
                error
                  ? 'border-destructive focus-visible:border-destructive focus-visible:ring-destructive/30'
                  : 'border-input focus-visible:border-foreground/35 focus-visible:ring-ring/25',
              ]}
              oninput={(event) => {
                if (!(event instanceof InputEvent && event.isComposing)) readCode();
              }}
              oncompositionend={readCode}
              onkeydown={(event) => {
                if (event.key === 'Enter' && (event.isComposing || event.keyCode === 229)) {
                  event.preventDefault();
                }
              }}
            />
            <Swap value={connecting ? 'connecting' : error}>
              {#if connecting}
                <p
                  role="status"
                  class="flex items-center gap-2 pt-3.5 pb-1 text-sm text-muted-foreground"
                >
                  <Loader2 class="h-4 w-4 shrink-0 animate-spin" aria-hidden="true" />
                  <span>{labels.connecting}</span>
                </p>
              {:else if error}
                <div class="pt-2.5">
                  <p
                    id="pairing-code-error"
                    role="alert"
                    class="flex items-start gap-2.5 rounded-lg border border-destructive/25 bg-destructive/8 px-3.5 py-2.5 text-sm text-destructive"
                  >
                    <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
                    <span class="leading-relaxed">{error}</span>
                  </p>
                </div>
              {/if}
            </Swap>
          </div>
          <div class="flex flex-wrap justify-end gap-2 pt-1">
            <Button variant="outline" size="sm" class="rounded-lg" onclick={close}>
              {t.cancel}
            </Button>
            {#if canRetry}
              <span class="inline-flex" transition:fade>
                <Button type="submit" size="sm" class="gap-1.5 rounded-lg">
                  <RefreshCw class="h-3.5 w-3.5" aria-hidden="true" />
                  {labels.retry}
                </Button>
              </span>
            {/if}
          </div>
        </form>
      {:else}
        <div class="space-y-4">
          <div class="space-y-1">
            <h3 id="pairing-title" class="text-base font-semibold">{labels.add}</h3>
            {#if code || !error}
              <p transition:expand class="text-sm text-muted-foreground">{labels.guide}</p>
              {#if syncFavorites}
                <p class="text-sm text-muted-foreground">{labels.favoritesNotice}</p>
              {/if}
            {/if}
          </div>
          {#if code || !error}
            <div transition:expand class="rounded-lg border border-border bg-muted/45">
              <Swap value={expired ? 'expired' : code}>
                <div class="flex min-h-[7.25rem] flex-col justify-center gap-3 px-4">
                  {#if expired}
                    <p
                      role="status"
                      class="flex items-center gap-2 text-sm font-medium text-foreground"
                    >
                      <Clock
                        class="h-5 w-5 text-muted-foreground"
                        strokeWidth={1.75}
                        aria-hidden="true"
                      />
                      {labels.expiredTitle}
                    </p>
                  {:else if code}
                    <p
                      class="cursor-text select-text whitespace-nowrap font-mono text-[clamp(1.25rem,5.5vw,1.875rem)] font-semibold tracking-[0.08em] [word-spacing:0.25em] text-foreground"
                    >
                      {group(code.code)}
                    </p>
                    <p class="flex items-center gap-2 text-xs tabular-nums text-muted-foreground">
                      <span
                        class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--success-accent)]"
                        aria-hidden="true"
                      ></span>
                      <span>{labels.waiting}</span>
                      <span aria-hidden="true">·</span>
                      <span class={remaining <= 60 ? 'font-medium text-[var(--pin-accent)]' : ''}>
                        {i18n.format(labels.remaining, { time })}
                      </span>
                    </p>
                  {:else}
                    <p role="status" class="flex items-center gap-2 text-sm text-muted-foreground">
                      <Loader2 class="h-4 w-4 shrink-0 animate-spin" aria-hidden="true" />
                      {labels.generating}
                    </p>
                  {/if}
                </div>
              </Swap>
            </div>
          {/if}
          {#if error}
            <p
              transition:expand
              role="alert"
              class="flex items-start gap-2.5 rounded-lg border border-destructive/25 bg-destructive/8 px-3.5 py-2.5 text-sm text-destructive"
            >
              <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
              <span class="leading-relaxed">{error}</span>
            </p>
          {/if}
          <div class="flex flex-wrap justify-end gap-2 pt-1">
            <Button variant="outline" size="sm" class="rounded-lg" onclick={close}>
              <SwapLabel value={closable} reserve={[t.close, t.cancel]}>
                {closable ? t.close : t.cancel}
              </SwapLabel>
            </Button>
            {#if code && !expired}
              <span class="inline-flex" in:fade>
                <Button size="sm" onclick={copyCode} class="gap-1.5 rounded-lg">
                  <SwapLabel value={copied} instant={copied}>
                    {#if copied}
                      <Check class="h-3.5 w-3.5" aria-hidden="true" />
                    {:else}
                      <Copy class="h-3.5 w-3.5" aria-hidden="true" />
                    {/if}
                  </SwapLabel>
                  <SwapLabel value={copied} instant={copied} reserve={[t.copied, t.copy]}>
                    {copied ? t.copied : t.copy}
                  </SwapLabel>
                </Button>
              </span>
            {:else if error || expired}
              <span class="inline-flex" in:fade>
                <Button size="sm" data-regenerate onclick={generate} class="gap-1.5 rounded-lg">
                  <RefreshCw class="h-3.5 w-3.5" aria-hidden="true" />
                  {labels.regenerate}
                </Button>
              </span>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  </Swap>
</Dialog>
