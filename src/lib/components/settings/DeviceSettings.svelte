<script lang="ts">
  import { expand } from '$lib/motion';
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { AlertCircle, KeyRound, Laptop, Loader2, Lock, Plus } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import { deviceText } from '$lib/i18n/devices';
  import { settingsText } from '$lib/i18n/settings';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { userError } from '$lib/utils/user-error';
  import { websiteUrl } from '$lib/utils/website';
  import { RequestSequencer } from '$lib/utils/request-sequencer';
  import type { HighlightSetting, SyncDevice, SyncStatus } from '$lib/types';
  import Button from '$lib/components/ui/Button.svelte';
  import Input from '$lib/components/ui/Input.svelte';
  import Dialog from '$lib/components/ui/Dialog.svelte';
  import Radio from '$lib/components/ui/Radio.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import DeviceRow from './DeviceRow.svelte';
  import PairingDialog from './PairingDialog.svelte';
  import WebLink from './WebLink.svelte';

  let { highlight }: { highlight: HighlightSetting } = $props();
  const labels = $derived(deviceText[i18n.locale]);
  const t = $derived(i18n.t);
  const reads = new RequestSequencer();
  let unsubscribe: (() => void) | undefined;
  let disposed = false;
  let status = $state.raw<SyncStatus>();
  let loadError = $state('');
  let saving = $state(false);
  let failure = $state('');
  let pairing = $state<{ mode: 'show' | 'enter'; peer?: SyncDevice } | null>(null);
  let renaming = $state<{ id: string | null; name: string; saving: boolean; error: string } | null>(
    null
  );
  let receive = $state<boolean | null>(null);
  let sync = $state<boolean | null>(null);
  let receiveSwitch = $derived(status?.receiveToClipboard === true);
  let syncSwitch = $derived(status?.syncFavorites === true);

  function update(next: SyncStatus) {
    reads.next();
    const peer = pairing?.peer;
    status = next;
    loadError = '';
    if (pairing && peer) {
      pairing.peer = next.devices.find((device) => device.id === peer.id);
      if (!pairing.peer) departed(peer);
    }
    if (!next.devices.length) {
      receive = null;
      sync = null;
    }
  }

  async function refresh() {
    const request = reads.next();
    try {
      if (!unsubscribe) {
        const stop = await listen<SyncStatus>('sync-status', ({ payload }) => update(payload));
        if (disposed) return stop();
        unsubscribe = stop;
      }
      const next = await invoke<SyncStatus>('get_sync_status');
      if (reads.isCurrent(request)) update(next);
    } catch (error) {
      if (reads.isCurrent(request)) loadError = userError(error);
    }
  }

  onMount(() => {
    void refresh();
    return () => {
      disposed = true;
      unsubscribe?.();
    };
  });

  export function pairingOpen() {
    return pairing !== null;
  }

  function start(mode: 'show' | 'enter') {
    failure = '';
    pairing = { mode };
  }

  function departed(device: SyncDevice) {
    receive = null;
    sync = null;
    void close();
    toastStore.add(i18n.format(labels.left, { name: device.name }));
  }

  async function paired(device: SyncDevice) {
    const dialog = pairing;
    if (!status?.devices.some((other) => other.id === device.id)) await refresh();
    if (!dialog || pairing !== dialog || !status) return;
    if (loadError) return close();
    dialog.peer = status.devices.find((other) => other.id === device.id);
    if (!dialog.peer) return departed(device);
    receive = status.receiveToClipboard;
    sync = status.syncFavorites;
  }

  async function close() {
    const targetId = pairing?.mode === 'enter' ? 'enter-pairing-code' : 'add-computer';
    const hasPending =
      !!status?.devices.length &&
      (status.receiveToClipboard === null || status.syncFavorites === null);
    pairing = null;
    failure = '';
    await tick();
    document.getElementById(targetId)?.focus({ preventScroll: hasPending });
  }

  async function save(receiveToClipboard: boolean, syncFavorites: boolean) {
    const dialog = pairing;
    if (
      dialog &&
      status?.receiveToClipboard === receiveToClipboard &&
      status.syncFavorites === syncFavorites
    )
      return close();
    saving = true;
    failure = '';
    const request = reads.next();
    try {
      const next = await invoke<SyncStatus>('set_sync_choices', {
        receiveToClipboard,
        syncFavorites,
      });
      if (reads.isCurrent(request)) update(next);
      else if (
        status?.receiveToClipboard !== receiveToClipboard ||
        status.syncFavorites !== syncFavorites
      )
        await refresh();
      if (dialog && pairing === dialog) void close();
    } catch (error) {
      receiveSwitch = status?.receiveToClipboard === true;
      syncSwitch = status?.syncFavorites === true;
      if (pairing === dialog) failure = userError(error);
    } finally {
      saving = false;
    }
  }

  function rename(id: string | null, name: string) {
    renaming = { id, name, error: '', saving: false };
  }

  async function saveName() {
    const editor = renaming;
    if (!editor || !editor.name.trim() || editor.saving) return;
    editor.saving = true;
    try {
      await invoke('rename_sync_device', { id: editor.id, name: editor.name.trim() });
      if (renaming === editor) renaming = null;
      await refresh();
    } catch (error) {
      editor.error = userError(error);
    } finally {
      editor.saving = false;
    }
  }

  function deviceNumber(device: SyncStatus['device']) {
    if (!status) return '';
    const others = [status.device, ...status.devices].filter(
      (other) => other.name === device.name && other.id !== device.id
    );
    if (!others.length) return '';
    let length = 6;
    while (
      length < device.id.length &&
      others.some((other) => other.id.endsWith(device.id.slice(-length)))
    )
      length++;
    return ' #' + device.id.slice(-length);
  }

  async function remove(device?: SyncDevice) {
    if (
      !(await confirmStore.ask({
        title: device
          ? i18n.format(labels.removeTitle, { name: device.name + deviceNumber(device) })
          : labels.leaveTitle,
        message: device ? labels.removeMessage : labels.leaveMessage,
        confirmLabel: device ? labels.remove : labels.leave,
        destructive: true,
      }))
    )
      return;
    try {
      if (device) await invoke('remove_sync_device', { id: device.id });
      else await invoke('leave_sync_group');
      await refresh();
      document.getElementById('add-computer')?.focus();
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }
</script>

{#snippet guide()}
  <WebLink label={settingsText[i18n.locale].syncGuide} url={websiteUrl('sync/')} {highlight} icon />
{/snippet}

{#snippet kept(boxed: boolean, enabled: boolean)}
  {#if status && status.keptFavorites > 0}
    {#if enabled}
      <p
        transition:expand
        role="status"
        class={[
          'flex items-start gap-2 text-xs leading-relaxed text-muted-foreground',
          boxed ? 'mt-1.5 rounded-md bg-muted/70 px-3 py-2' : 'mt-2.5',
        ]}
      >
        <Lock class="mt-0.5 h-3.5 w-3.5 shrink-0" strokeWidth={1.75} aria-hidden="true" />
        <span>{labels.kept(status.keptFavorites)}</span>
      </p>
    {/if}
  {/if}
{/snippet}

{#snippet questions(current: SyncStatus, inDialog: boolean)}
  {@const first = inDialog ? receive : (current.receiveToClipboard ?? receive)}
  {@const second = inDialog ? sync : (current.syncFavorites ?? sync)}
  <div class="space-y-3">
    {#if inDialog || current.receiveToClipboard === null}
      <fieldset disabled={saving}>
        <legend class="mb-1.5 text-sm font-medium text-foreground">{labels.receive}</legend>
        <div class="space-y-1.5">
          <label
            class={[
              'flex cursor-pointer items-center gap-2.5 rounded-lg border px-3 py-2.5 transition-colors has-[:focus-visible]:outline-[1.5px] has-[:focus-visible]:outline-[var(--ring)] has-[:focus-visible]:outline-offset-1 has-[:disabled]:cursor-not-allowed has-[:disabled]:opacity-60',
              receive === false
                ? 'border-primary/70 bg-primary/[0.04]'
                : 'border-border bg-background/40 hover:bg-accent/50',
            ]}
          >
            <Radio name="receive" bind:group={receive} value={false} />
            <span class="min-w-0 flex-1 text-sm font-medium leading-snug text-foreground">
              {labels.history}
            </span>
          </label>
          <label
            class={[
              'flex cursor-pointer items-center gap-2.5 rounded-lg border px-3 py-2.5 transition-colors has-[:focus-visible]:outline-[1.5px] has-[:focus-visible]:outline-[var(--ring)] has-[:focus-visible]:outline-offset-1 has-[:disabled]:cursor-not-allowed has-[:disabled]:opacity-60',
              receive === true
                ? 'border-primary/70 bg-primary/[0.04]'
                : 'border-border bg-background/40 hover:bg-accent/50',
            ]}
          >
            <Radio name="receive" bind:group={receive} value={true} />
            <span class="min-w-0 flex-1 text-sm font-medium leading-snug text-foreground">
              {labels.clipboard}
            </span>
          </label>
        </div>
      </fieldset>
    {/if}
    {#if inDialog || current.syncFavorites === null}
      <fieldset disabled={saving}>
        <legend class="mb-0.5 text-sm font-medium text-foreground">
          {labels.favorites(current.favorites)}
        </legend>
        <p class="mb-2 text-xs leading-snug text-muted-foreground">
          {labels.favoritesMergeHint}
        </p>
        <div class="space-y-1.5">
          <label
            class={[
              'flex cursor-pointer items-center gap-2.5 rounded-lg border px-3 py-2.5 transition-colors has-[:focus-visible]:outline-[1.5px] has-[:focus-visible]:outline-[var(--ring)] has-[:focus-visible]:outline-offset-1 has-[:disabled]:cursor-not-allowed has-[:disabled]:opacity-60',
              sync === true
                ? 'border-primary/70 bg-primary/[0.04]'
                : 'border-border bg-background/40 hover:bg-accent/50',
            ]}
          >
            <Radio name="favorites" bind:group={sync} value={true} />
            <span class="min-w-0 flex-1 text-sm font-medium leading-snug text-foreground">
              {labels.sync}
            </span>
          </label>
          <label
            class={[
              'flex cursor-pointer items-center gap-2.5 rounded-lg border px-3 py-2.5 transition-colors has-[:focus-visible]:outline-[1.5px] has-[:focus-visible]:outline-[var(--ring)] has-[:focus-visible]:outline-offset-1 has-[:disabled]:cursor-not-allowed has-[:disabled]:opacity-60',
              sync === false
                ? 'border-primary/70 bg-primary/[0.04]'
                : 'border-border bg-background/40 hover:bg-accent/50',
            ]}
          >
            <Radio name="favorites" bind:group={sync} value={false} />
            <span class="min-w-0 flex-1 text-sm font-medium leading-snug text-foreground">
              {labels.local}
            </span>
          </label>
        </div>
        {@render kept(true, !!sync)}
      </fieldset>
    {/if}
    {#if failure}
      <p
        transition:expand
        role="alert"
        class="flex items-start gap-2.5 rounded-lg border border-destructive/25 bg-destructive/8 px-3.5 py-2.5 text-sm text-destructive"
      >
        <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
        <span class="leading-relaxed">{failure}</span>
      </p>
    {/if}
    <div
      class={[
        'flex flex-wrap justify-end gap-2.5',
        inDialog
          ? 'sticky bottom-0 -mx-5 border-t border-border bg-card px-5 py-3 sm:-mx-6 sm:px-6'
          : 'pt-1',
      ]}
    >
      {#if inDialog && (current.receiveToClipboard === null || current.syncFavorites === null)}
        <Button variant="outline" size="sm" class="rounded-lg" disabled={saving} onclick={close}>
          {labels.decideLater}
        </Button>
      {/if}
      <Button
        size="sm"
        pending={saving}
        disabled={saving || first === null || second === null}
        class="gap-1.5 rounded-lg"
        onclick={() => {
          if (inDialog && !pairing?.peer) return;
          if (first !== null && second !== null) void save(first, second);
        }}
      >
        {labels.done}
      </Button>
    </div>
  </div>
{/snippet}

<div class="settings-sections">
  {#if loadError}
    <div class="space-y-4 py-5">
      <div class="flex items-start gap-2.5 text-sm text-destructive">
        <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
        <p role="alert" class="leading-relaxed">{loadError}</p>
      </div>
      <div>
        <Button size="sm" variant="outline" onclick={refresh}>{t.recheck}</Button>
      </div>
    </div>
  {:else if status}
    {@const current = status}
    {#if current.devices.length}
      {#if current.receiveToClipboard === null || current.syncFavorites === null}
        {#if !pairing}
          <div {@attach highlight(labels.pasteHere, labels.syncFavorites)} class="space-y-4 py-5">
            <div class="space-y-1">
              <h3 class="text-sm font-semibold text-foreground">{labels.setupTitle}</h3>
              <p class="text-xs leading-relaxed text-muted-foreground">
                {current.receiveToClipboard === null && current.syncFavorites === null
                  ? labels.setupBothHint
                  : current.receiveToClipboard === null
                    ? labels.setupReceiveHint
                    : labels.setupFavoritesHint}
              </p>
            </div>
            {@render questions(current, false)}
          </div>
        {/if}
      {:else}
        <div class="settings-rows divide-y divide-border">
          <label
            {@attach highlight(labels.pasteHere)}
            class={[
              'flex items-center justify-between gap-4 ',
              saving ? 'cursor-not-allowed opacity-70' : 'cursor-pointer',
            ]}
          >
            <div class="min-w-0 space-y-0.5">
              <span
                id="shared-clipboard-label"
                class="block text-sm font-medium leading-snug text-foreground"
              >
                {labels.pasteHere}
              </span>
              <p id="shared-clipboard-desc" class="text-xs leading-relaxed text-muted-foreground">
                {labels.pasteHereDesc}
              </p>
            </div>
            <Switch
              aria-labelledby="shared-clipboard-label"
              aria-describedby="shared-clipboard-desc"
              disabled={saving}
              bind:checked={receiveSwitch}
              onchange={(event) => save(event.currentTarget.checked, syncSwitch)}
            />
          </label>
          <div {@attach highlight(labels.syncFavorites)}>
            <label
              class={[
                'flex items-center justify-between gap-4',
                saving ? 'cursor-not-allowed opacity-70' : 'cursor-pointer',
              ]}
            >
              <div class="min-w-0 space-y-0.5">
                <span
                  id="sync-favorites-label"
                  class="block text-sm font-medium leading-snug text-foreground"
                >
                  {labels.syncFavorites}
                </span>
                <p id="sync-favorites-desc" class="text-xs leading-relaxed text-muted-foreground">
                  {labels.favoritesMergeHint}
                </p>
              </div>
              <Switch
                aria-labelledby="sync-favorites-label"
                aria-describedby="sync-favorites-desc"
                disabled={saving}
                bind:checked={syncSwitch}
                onchange={(event) => save(receiveSwitch, event.currentTarget.checked)}
              />
            </label>
            {@render kept(false, syncSwitch)}
          </div>
          {#if failure && !pairing}
            <p
              transition:expand
              role="alert"
              class="flex items-start gap-2.5 text-sm text-destructive"
            >
              <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
              <span class="leading-relaxed">{failure}</span>
            </p>
          {/if}
        </div>
      {/if}
      <section class="space-y-2">
        <h3 {@attach highlight(labels.computers)} class="text-muted-foreground">
          {labels.computers}
        </h3>
        <div class="settings-rows divide-y divide-border">
          <DeviceRow
            device={current.device}
            number={deviceNumber(current.device)}
            rename={() => rename(null, current.device.name)}
            remove={() => remove()}
          />
          {#each current.devices as device (device.id)}
            <DeviceRow
              {device}
              number={deviceNumber(device)}
              rename={() => rename(device.id, device.name)}
              remove={() => remove(device)}
            />
          {/each}
        </div>
      </section>
      <div class="flex flex-wrap items-center gap-2">
        <Button
          id="add-computer"
          {@attach highlight(labels.add)}
          disabled={saving}
          size="sm"
          variant="outline"
          class="gap-1.5 rounded-lg"
          onclick={() => start('show')}
        >
          <Plus class="h-3.5 w-3.5" aria-hidden="true" />
          {labels.add}
        </Button>
        <Button
          id="enter-pairing-code"
          {@attach highlight(labels.enter)}
          size="sm"
          variant="outline"
          disabled={saving}
          class="gap-1.5 rounded-lg"
          onclick={() => start('enter')}
        >
          <KeyRound class="h-3.5 w-3.5" aria-hidden="true" />
          {labels.enter}
        </Button>
        {@render guide()}
      </div>
    {:else}
      <div
        {@attach highlight(labels.computers, labels.pasteHere, labels.syncFavorites)}
        class="py-5"
      >
        <div class="flex flex-col gap-3.5 sm:flex-row sm:items-start">
          <div
            class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-muted text-foreground/80"
          >
            <Laptop class="h-5 w-5" strokeWidth={1.75} aria-hidden="true" />
          </div>
          <div class="min-w-0 flex-1 space-y-4">
            <div class="space-y-1">
              <h3 class="text-sm font-medium text-foreground">{labels.emptyTitle}</h3>
              <p class="text-xs leading-relaxed text-muted-foreground">{labels.intro}</p>
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <Button
                id="add-computer"
                {@attach highlight(labels.add)}
                disabled={saving}
                size="sm"
                class="gap-1.5 rounded-lg"
                onclick={() => start('show')}
              >
                <Plus class="h-3.5 w-3.5" aria-hidden="true" />
                {labels.add}
              </Button>
              <Button
                id="enter-pairing-code"
                {@attach highlight(labels.enter)}
                size="sm"
                variant="outline"
                disabled={saving}
                class="gap-1.5 rounded-lg"
                onclick={() => start('enter')}
              >
                <KeyRound class="h-3.5 w-3.5" aria-hidden="true" />
                {labels.enter}
              </Button>
              {@render guide()}
            </div>
          </div>
        </div>
      </div>
    {/if}
  {:else}
    <div
      role="status"
      class="qb-wait flex items-center gap-2.5 p-5 text-sm text-muted-foreground sm:p-6"
    >
      <Loader2 class="h-4 w-4 shrink-0 animate-spin" aria-hidden="true" />
      <span>{t.loading}</span>
    </div>
  {/if}
</div>

{#if pairing && status}
  {@const current = status}
  {#key pairing}
    <PairingDialog
      mode={pairing.mode}
      peer={pairing.peer}
      syncFavorites={current.syncFavorites === true}
      {close}
      {paired}
    >
      {@render questions(current, true)}
    </PairingDialog>
  {/key}
{/if}

{#if renaming}
  {@const editor = renaming}
  <Dialog
    aria-labelledby="rename-title"
    close={() => (renaming = null)}
    autofocus="input"
    card="w-[calc(100%-2rem)] max-w-md"
    class="max-h-[calc(100dvh-2rem)] overflow-y-auto p-5 sm:p-6"
  >
    <form
      class="space-y-4"
      onsubmit={(event) => {
        event.preventDefault();
        void saveName();
      }}
    >
      <h3 id="rename-title" class="text-base font-semibold">{labels.renameTitle}</h3>
      <div class="space-y-1.5">
        <Input
          bind:value={editor.name}
          aria-label={labels.name}
          disabled={editor.saving}
          aria-invalid={!!editor.error}
          aria-describedby={editor.error ? 'device-name-error' : undefined}
          class={editor.error ? 'border-destructive focus-visible:ring-destructive/40' : ''}
          oninput={() => (editor.error = '')}
          required
        />
        {#if editor.error}
          <p transition:expand id="device-name-error" role="alert" class="text-xs text-destructive">
            {editor.error}
          </p>
        {/if}
      </div>
      <div class="flex flex-wrap justify-end gap-2 pt-1">
        <Button
          variant="outline"
          size="sm"
          class="rounded-lg"
          disabled={editor.saving}
          onclick={() => (renaming = null)}
        >
          {t.cancel}
        </Button>
        <Button
          type="submit"
          size="sm"
          pending={editor.saving}
          disabled={editor.saving || !editor.name.trim()}
          class="gap-1.5 rounded-lg"
        >
          {t.save}
        </Button>
      </div>
    </form>
  </Dialog>
{/if}
