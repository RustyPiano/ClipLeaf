<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { i18n } from '$lib/i18n';
  import { deviceText } from '$lib/i18n/devices';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { userError } from '$lib/utils/user-error';
  import { RequestSequencer } from '$lib/utils/request-sequencer';
  import type { SyncDevice, SyncStatus } from '$lib/types';
  import Button from '$lib/components/ui/Button.svelte';
  import Input from '$lib/components/ui/Input.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import Card from '$lib/components/ui/Card.svelte';
  import DeviceRow from './DeviceRow.svelte';
  import PairingDialog from './PairingDialog.svelte';

  const labels = $derived(deviceText[i18n.locale]);
  const t = $derived(i18n.t);
  const reads = new RequestSequencer();
  let unsubscribe: (() => void) | undefined;
  let disposed = false;
  let status = $state.raw<SyncStatus>();
  let loadError = $state('');
  let saving = $state(false);
  let failure = $state('');
  let pairing = $state<'show' | 'enter' | null>(null);
  let trigger: HTMLButtonElement;
  let nameDialog: HTMLDialogElement;
  let name = $state('');
  let nameError = $state('');
  let editId: string | null;
  let receive = $state<boolean | null>(null);
  let sync = $state<boolean | null>(null);
  let receiveSwitch = $derived(status?.receiveToClipboard === true);
  let syncSwitch = $derived(status?.syncFavorites === true);

  function update(next: SyncStatus) {
    reads.next();
    if (!next.devices.length) {
      receive = null;
      sync = null;
    }
    status = next;
    loadError = '';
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

  export function hideDialogs() {
    pairing = null;
    nameDialog.close();
  }

  function start(mode: 'show' | 'enter', button: HTMLButtonElement) {
    trigger = button;
    failure = '';
    pairing = mode;
  }

  function paired(device: SyncDevice) {
    receive = null;
    sync = null;
    if (status && !status.devices.some((other) => other.id === device.id)) {
      update({ ...status, devices: [...status.devices, device] });
    }
    void refresh();
  }

  async function close() {
    pairing = null;
    failure = '';
    await tick();
    trigger.focus();
  }

  async function save(receiveToClipboard: boolean, syncFavorites: boolean) {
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
      if (pairing) void close();
    } catch (error) {
      receiveSwitch = status?.receiveToClipboard === true;
      syncSwitch = status?.syncFavorites === true;
      failure = userError(error);
    } finally {
      saving = false;
    }
  }

  async function rename(id: string | null, current: string) {
    editId = id;
    name = current;
    nameError = '';
    await tick();
    nameDialog.showModal();
    nameDialog.querySelector('input')!.select();
  }

  async function saveName() {
    if (!name.trim() || saving) return;
    saving = true;
    try {
      await invoke('rename_sync_device', { id: editId, name: name.trim() });
      nameDialog.close();
      await refresh();
    } catch (error) {
      nameError = userError(error);
    } finally {
      saving = false;
    }
  }

  async function remove(device?: SyncDevice) {
    if (
      !(await confirmStore.ask({
        title: device ? i18n.format(labels.removeTitle, { name: device.name }) : labels.leaveTitle,
        message: labels.keepHistory,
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

{#snippet kept()}
  {#if status && status.keptFavorites > 0}
    <p role="status" class="text-xs text-muted-foreground">
      {labels.kept(status.keptFavorites)}
    </p>
  {/if}
{/snippet}

{#snippet questions(current: SyncStatus, inDialog: boolean)}
  {@const first = inDialog ? receive : (current.receiveToClipboard ?? receive)}
  {@const second = inDialog ? sync : (current.syncFavorites ?? sync)}
  <div class="space-y-4 text-sm">
    {#if inDialog || current.receiveToClipboard === null}
      <fieldset class="space-y-2" disabled={saving}>
        <legend class="font-medium">{labels.receive}</legend>
        <label class="flex items-center gap-2">
          <input
            type="radio"
            class="accent-primary"
            name="receive"
            bind:group={receive}
            value={false}
          />{labels.history}
        </label>
        <label class="flex items-center gap-2">
          <input
            type="radio"
            class="accent-primary"
            name="receive"
            bind:group={receive}
            value={true}
          />{labels.clipboard}
        </label>
      </fieldset>
    {/if}
    {#if inDialog || current.syncFavorites === null}
      <fieldset class="space-y-2" disabled={saving}>
        <legend class="font-medium">
          {i18n.format(labels.favorites, { n: current.favorites })}
        </legend>
        <label class="flex items-center gap-2">
          <input
            type="radio"
            class="accent-primary"
            name="favorites"
            bind:group={sync}
            value={true}
          />{labels.sync}
        </label>
        <label class="flex items-center gap-2">
          <input
            type="radio"
            class="accent-primary"
            name="favorites"
            bind:group={sync}
            value={false}
          />{labels.local}
        </label>
        {#if sync}{@render kept()}{/if}
      </fieldset>
    {/if}
    {#if failure}<p role="alert" class="text-destructive">{failure}</p>{/if}
    <div class="flex justify-end gap-3">
      {#if inDialog}<Button variant="outline" onclick={close}>{t.close}</Button>{/if}
      <Button
        disabled={saving || first === null || second === null}
        onclick={() => {
          if (first !== null && second !== null) void save(first, second);
        }}
      >
        {labels.done}
      </Button>
    </div>
  </div>
{/snippet}

<div class="space-y-6">
  <h2 class="text-lg font-semibold">{t.settingsDevices}</h2>
  {#if loadError}
    <p role="alert" class="text-sm text-destructive">{loadError}</p>
    <Button variant="outline" onclick={refresh}>{t.recheck}</Button>
  {:else if status}
    {@const current = status}
    {#if current.devices.length}
      {#if current.receiveToClipboard === null || current.syncFavorites === null}
        {#if !pairing}<Card class="p-4">{@render questions(current, false)}</Card>{/if}
      {:else}
        <Card class="divide-y divide-border text-sm font-medium">
          <label class="flex items-center justify-between gap-3 p-4">
            {labels.pasteHere}
            <Switch
              disabled={saving}
              bind:checked={receiveSwitch}
              onchange={(event) => save(event.currentTarget.checked, syncSwitch)}
            />
          </label>
          <div class="space-y-2 p-4">
            <label class="flex items-center justify-between gap-3">
              {labels.syncFavorites}
              <Switch
                disabled={saving}
                bind:checked={syncSwitch}
                onchange={(event) => save(receiveSwitch, event.currentTarget.checked)}
              />
            </label>
            {#if syncSwitch}{@render kept()}{/if}
          </div>
          {#if failure && !pairing}<p role="alert" class="p-4 text-destructive">{failure}</p>{/if}
        </Card>
      {/if}
      <section class="space-y-3">
        <h3 class="text-sm text-muted-foreground">{labels.computers}</h3>
        <Card class="divide-y divide-border">
          <DeviceRow
            device={current.device}
            rename={() => rename(null, current.device.name)}
            remove={() => remove()}
          />
          {#each current.devices as device (device.id)}
            <DeviceRow
              {device}
              rename={() => rename(device.id, device.name)}
              remove={() => remove(device)}
            />
          {/each}
        </Card>
      </section>
    {:else}
      <p class="text-sm text-muted-foreground">{labels.intro}</p>
    {/if}
    <div class="flex flex-wrap gap-2.5">
      <Button
        id="add-computer"
        disabled={saving}
        size="sm"
        variant="outline"
        onclick={(event) => start('show', event.currentTarget)}
      >
        {labels.add}
      </Button>
      <Button
        size="sm"
        variant="outline"
        disabled={saving}
        onclick={(event) => start('enter', event.currentTarget)}
      >
        {labels.enter}
      </Button>
    </div>
  {:else}
    <p role="status" class="text-sm">{t.loading}</p>
  {/if}
</div>

{#if pairing && status}
  <PairingDialog mode={pairing} {close} {paired}>
    {@render questions(status, true)}
  </PairingDialog>
{/if}

<dialog
  bind:this={nameDialog}
  aria-labelledby="rename-title"
  class="m-auto w-[calc(100%-2rem)] max-w-md rounded-lg border border-border bg-card p-6 text-card-foreground shadow-lg backdrop:bg-background/80 backdrop:backdrop-blur-sm"
>
  <form
    class="space-y-4"
    onsubmit={(event) => {
      event.preventDefault();
      void saveName();
    }}
  >
    <h3 id="rename-title" class="text-lg font-semibold">{labels.rename}</h3>
    <Input bind:value={name} aria-label={labels.name} required />
    {#if nameError}<p role="alert" class="text-sm text-destructive">{nameError}</p>{/if}
    <div class="flex justify-end gap-3">
      <Button variant="outline" onclick={() => nameDialog.close()}>{t.cancel}</Button>
      <Button type="submit" disabled={saving || !name.trim()}>{t.save}</Button>
    </div>
  </form>
</dialog>
