<script lang="ts">
  import { onMount, tick, type Snippet } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { AlertCircle, Check, Clock, Copy, Loader2, RefreshCw } from 'lucide-svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import { i18n } from '$lib/i18n';
  import { deviceText } from '$lib/i18n/devices';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import type { PairingCode, SyncDevice } from '$lib/types';

  let {
    mode,
    close,
    paired,
    children,
  }: {
    mode: 'show' | 'enter';
    close: () => void;
    paired: (device: SyncDevice) => void;
    children: Snippet;
  } = $props();

  const labels = $derived(deviceText[i18n.locale]);
  const t = $derived(i18n.t);
  let dialog: HTMLDialogElement;
  let input = $state<HTMLInputElement>()!;
  let code = $state<PairingCode | null>(null);
  let now = $state(Date.now());
  let connecting = $state(false);
  let copied = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;
  let cleanValue = $state('');
  let error = $state('');
  let errorCode = $state('');
  let peer = $state<SyncDevice | null>(null);
  let active = false;
  let disposed = false;
  const remaining = $derived(code ? Math.max(0, Math.ceil(code.expiresAt - now / 1000)) : 0);
  const time = $derived(Math.floor(remaining / 60) + ':' + String(remaining % 60).padStart(2, '0'));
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
    dialog.showModal();
    if (mode === 'enter') input.focus();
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
    if (mode === 'show' && code && remaining === 0 && !peer) {
      void tick().then(() => {
        if (!disposed && !dialog.contains(document.activeElement)) {
          dialog.querySelector<HTMLButtonElement>('[data-regenerate]')?.focus();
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
      mode === 'enter' && key === 'pairing_expired'
        ? labels.errors.pairing_expired_enter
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
    peer = device;
    error = '';
    errorCode = '';
    paired(device);
    await tick();
    if (!disposed) dialog.querySelector('input')?.focus();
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

<dialog
  bind:this={dialog}
  aria-labelledby="pairing-title"
  oncancel={(event) => {
    event.preventDefault();
    close();
  }}
  class={[
    'pairing-dialog m-auto max-h-[calc(100dvh-2rem)] w-[calc(100%-2rem)] max-w-md rounded-lg border border-border bg-card text-card-foreground shadow-lg backdrop:bg-background/80 backdrop:backdrop-blur-sm',
    peer ? 'overflow-hidden p-0' : 'overflow-y-auto p-6',
  ]}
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
      </div>
      <div class="space-y-2.5">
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
            'w-full rounded-lg border px-4 py-3.5 text-center font-mono text-[clamp(1.25rem,5.5vw,1.75rem)] font-semibold uppercase tracking-[0.08em] [word-spacing:0.25em] transition-colors placeholder:text-muted-foreground/40 focus-visible:outline-none focus-visible:ring-2',
            connecting
              ? 'cursor-wait bg-muted/60 text-muted-foreground'
              : 'bg-muted/35 text-foreground',
            error
              ? 'border-destructive focus-visible:border-destructive focus-visible:ring-destructive/30'
              : 'border-input focus-visible:border-ring focus-visible:ring-ring/40',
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
        {#if connecting}
          <p
            role="status"
            class="flex items-center justify-center gap-2 py-1 text-sm text-muted-foreground"
          >
            <Loader2 class="h-4 w-4 shrink-0 animate-spin" aria-hidden="true" />
            <span>{labels.connecting}</span>
          </p>
        {:else if error}
          <p
            id="pairing-code-error"
            role="alert"
            class="flex items-start gap-2.5 rounded-lg border border-destructive/25 bg-destructive/8 px-3.5 py-2.5 text-sm text-destructive"
          >
            <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
            <span class="leading-relaxed">{error}</span>
          </p>
        {/if}
      </div>
      <div class="flex flex-wrap justify-end gap-2.5 pt-1">
        <Button variant="outline" onclick={close}>{t.cancel}</Button>
        {#if canRetry}
          <Button type="submit" class="gap-1.5">
            <RefreshCw class="h-3.5 w-3.5" aria-hidden="true" />
            {labels.retry}
          </Button>
        {/if}
      </div>
    </form>
  {:else}
    <div class="space-y-4">
      <div class="space-y-1">
        <h3 id="pairing-title" class="text-base font-semibold">{labels.add}</h3>
        {#if (!code && !error) || (code && remaining > 0)}
          <p class="text-sm text-muted-foreground">{labels.guide}</p>
        {/if}
      </div>
      {#if code && remaining > 0}
        <div class="rounded-lg border border-border bg-muted/45 px-4 py-5">
          <p
            class="cursor-text select-text whitespace-nowrap text-center font-mono text-[clamp(1.25rem,5.5vw,1.875rem)] font-semibold tracking-[0.08em] [word-spacing:0.25em] text-foreground"
          >
            {group(code.code)}
          </p>
          <p
            class="mt-3 flex items-center justify-center gap-2 text-xs tabular-nums text-muted-foreground"
          >
            <span
              class="pairing-pulse h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--success-accent)]"
              aria-hidden="true"
            ></span>
            <span>{labels.waiting}</span>
            <span aria-hidden="true">·</span>
            <span class={remaining <= 60 ? 'font-medium text-[var(--pin-accent)]' : ''}>
              {i18n.format(labels.remaining, { time })}
            </span>
          </p>
        </div>
      {:else if code}
        <div
          class="flex min-h-[7rem] flex-col items-center justify-center gap-2 rounded-lg border border-border bg-muted/45 px-4 py-6 text-center"
        >
          <Clock class="h-5 w-5 text-muted-foreground" strokeWidth={1.75} aria-hidden="true" />
          <p role="status" class="text-sm font-medium text-foreground">{labels.expiredTitle}</p>
        </div>
      {:else if !error}
        <div
          role="status"
          class="flex min-h-[7.25rem] items-center justify-center gap-2 rounded-lg border border-border bg-muted/45 px-4 py-6 text-sm text-muted-foreground"
        >
          <Loader2 class="h-4 w-4 shrink-0 animate-spin" aria-hidden="true" />
          <span>{labels.generating}</span>
        </div>
      {/if}
      {#if error}
        <p
          role="alert"
          class="flex items-start gap-2.5 rounded-lg border border-destructive/25 bg-destructive/8 px-3.5 py-2.5 text-sm text-destructive"
        >
          <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
          <span class="leading-relaxed">{error}</span>
        </p>
      {/if}
      <div class="flex flex-wrap justify-end gap-2.5 pt-1">
        <Button variant="outline" onclick={close}>
          {code && remaining > 0 ? t.cancel : !code && !error ? t.cancel : t.close}
        </Button>
        {#if code && remaining > 0}
          <Button onclick={copyCode} class="gap-1.5">
            {#if copied}
              <Check class="h-3.5 w-3.5" aria-hidden="true" />
              {t.copied}
            {:else}
              <Copy class="h-3.5 w-3.5" aria-hidden="true" />
              {t.copy}
            {/if}
          </Button>
        {:else if error || code}
          <Button data-regenerate onclick={generate} class="gap-1.5">
            <RefreshCw class="h-3.5 w-3.5" aria-hidden="true" />
            {labels.regenerate}
          </Button>
        {/if}
      </div>
    </div>
  {/if}
</dialog>

<style>
  @media (prefers-reduced-motion: no-preference) {
    @keyframes pairing-dialog-in {
      from {
        opacity: 0;
        translate: 0 6px;
        scale: 0.985;
      }
      to {
        opacity: 1;
        translate: 0 0;
        scale: 1;
      }
    }

    @keyframes pairing-backdrop-in {
      from {
        opacity: 0;
      }
      to {
        opacity: 1;
      }
    }

    @keyframes pairing-pulse {
      0%,
      100% {
        opacity: 1;
      }
      50% {
        opacity: 0.35;
      }
    }

    .pairing-dialog[open] {
      animation: pairing-dialog-in 150ms cubic-bezier(0.16, 1, 0.3, 1) both;
    }

    .pairing-dialog[open]::backdrop {
      animation: pairing-backdrop-in 120ms ease-out both;
    }

    .pairing-pulse {
      animation: pairing-pulse 2s ease-in-out infinite;
    }
  }
</style>
