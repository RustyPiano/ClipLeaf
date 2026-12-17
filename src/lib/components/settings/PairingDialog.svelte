<script lang="ts">
  import { onMount, tick, type Snippet } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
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
  let error = $state('');
  let peer = $state<SyncDevice | null>(null);
  let active = false;
  let disposed = false;
  const remaining = $derived(code ? Math.max(0, Math.ceil(code.expiresAt - now / 1000)) : 0);
  const time = $derived(Math.floor(remaining / 60) + ':' + String(remaining % 60).padStart(2, '0'));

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

  function group(value: string) {
    return value.match(/.{1,4}/g)?.join(' ') ?? '';
  }

  async function generate() {
    code = null;
    error = '';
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
    error = message(reason);
    if (mode === 'enter') input.select();
  }

  async function finish(device: SyncDevice) {
    if (!active || disposed) return;
    active = false;
    peer = device;
    error = '';
    paired(device);
    await tick();
    if (!disposed) dialog.querySelector('input')?.focus();
  }

  async function submit(value: string) {
    connecting = true;
    active = true;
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
    if (!/^[A-Z0-9]{0,12}$/.test(value)) {
      error = labels.errors.pairing_code_invalid;
      return;
    }
    error = '';
    if (value.length === 12) void submit(value);
  }

  async function copyCode() {
    if (!code) return;
    const current = code;
    copied = false;
    error = '';
    try {
      await invoke('copy_plain_text', { text: group(current.code) });
      if (current === code) copied = true;
    } catch (reason) {
      if (current === code) error = userError(reason, 'copyFailed');
    }
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="pairing-title"
  oncancel={close}
  class="m-auto w-[calc(100%-2rem)] max-w-md space-y-4 rounded-lg border border-border bg-card p-6 text-card-foreground shadow-lg backdrop:bg-background/80 backdrop:backdrop-blur-sm"
>
  <h3 id="pairing-title" class="text-lg font-semibold [overflow-wrap:anywhere]">
    {peer
      ? i18n.format(labels.paired, { name: peer.name })
      : mode === 'show'
        ? labels.add
        : labels.enter}
  </h3>
  {#if peer}
    {@render children()}
  {:else}
    {#if mode === 'enter'}
      <input
        bind:this={input}
        aria-label={labels.code}
        aria-invalid={!!error}
        autocomplete="off"
        spellcheck="false"
        readonly={connecting}
        class="w-full rounded-md border border-input bg-transparent py-2 text-center font-mono text-[min(7vw,1.875rem)] uppercase focus-visible:outline-ring"
        oninput={(event) => {
          if (!(event instanceof InputEvent && event.isComposing)) readCode();
        }}
        oncompositionend={readCode}
      />
      {#if connecting}
        <p role="status" class="text-sm text-muted-foreground">{labels.connecting}</p>
      {/if}
    {:else if code && remaining > 0}
      <p class="text-sm text-muted-foreground">{labels.guide}</p>
      <p class="text-center font-mono text-[min(8vw,2.625rem)] font-semibold">{group(code.code)}</p>
      <p class="text-center text-sm tabular-nums text-muted-foreground">
        {i18n.format(labels.remaining, { time })}
      </p>
    {:else if code}
      <p role="status" class="text-sm">{labels.errors.pairing_expired}</p>
    {:else if !error}
      <p role="status">{t.loading}</p>
    {/if}
    {#if error}<p role="alert" class="text-sm text-destructive">{error}</p>{/if}
    <div class="flex flex-wrap justify-end gap-3">
      <Button variant="outline" onclick={close}>{t.close}</Button>
      {#if mode === 'show'}
        {#if code && remaining > 0}
          <Button onclick={copyCode}>{copied ? t.copied : t.copy}</Button>
        {:else if error || code}
          <Button onclick={generate}>{labels.regenerate}</Button>
        {/if}
      {/if}
    </div>
  {/if}
</dialog>
