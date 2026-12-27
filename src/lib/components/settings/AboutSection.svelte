<script lang="ts">
  import Card from '$lib/components/ui/Card.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import { Loader2, RefreshCw, Download, RotateCw, ClipboardCopy, FolderOpen } from 'lucide-svelte';
  import WhatsNew from '$lib/components/WhatsNew.svelte';
  import Announcement from '$lib/components/Announcement.svelte';
  import { settingsText } from '$lib/i18n/settings';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import { i18n } from '$lib/i18n';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import appIcon from '../../../../src-tauri/icons/128x128.png';
  import type { Settings, UpdateInfo, UpdateProgress } from '$lib/types';

  let { settings = $bindable() }: { settings: Settings } = $props();

  const t = $derived(i18n.t);

  let status = $state<UpdateInfo | null>(null);
  let settingsHidden = $state(false);
  let checking = $state(false);
  let installRequested = $state(false);
  const progress = $derived(status?.progress);
  const installing = $derived(!status?.readyToRestart && (installRequested || progress != null));
  let message = $state('');

  const progressPercent = $derived(
    progress?.total ? Math.min(100, Math.floor((progress.downloaded / progress.total) * 100)) : null
  );

  onMount(() => {
    const unlisteners: (() => void)[] = [];
    let disposed = false;
    const subscriptions = [
      listen('settings-hidden', () => (settingsHidden = true)),
      listen<UpdateInfo>('update-status', (event) => {
        status = event.payload;
        message = '';
      }),
      listen<UpdateProgress>('update-progress', (event) => {
        if (status?.progress != null) status.progress = event.payload;
      }),
    ].map((subscribe) => subscribe.then((stop) => (disposed ? stop() : unlisteners.push(stop))));
    void Promise.all(subscriptions)
      .then(() => {
        if (!disposed) void loadStatus();
      })
      .catch((error) => toastStore.add(userError(error), 'error'));
    return () => {
      disposed = true;
      unlisteners.forEach((stop) => stop());
    };
  });

  async function loadStatus() {
    try {
      const current = await invoke<UpdateInfo>('get_update_status');
      status ??= current;
    } catch (err) {
      toastStore.add(userError(err), 'error');
    }
  }

  async function checkForUpdates() {
    checking = true;
    message = '';
    try {
      status = await invoke<UpdateInfo>('check_for_updates');
      if (!status.available) message = t.noUpdateAvailable;
    } catch (err) {
      message = userError(err, 'checkUpdateFailed');
    } finally {
      checking = false;
    }
  }

  async function installUpdate() {
    installRequested = true;
    message = '';
    try {
      await invoke('install_update');
      status = await invoke<UpdateInfo>('get_update_status');
    } catch (err) {
      message = userError(err, 'installUpdateFailed');
    } finally {
      installRequested = false;
    }
  }

  async function restart() {
    try {
      await invoke('restart_app');
    } catch (err) {
      toastStore.add(userError(err), 'error');
    }
  }

  async function copyDiagnostics() {
    try {
      const text = await invoke<string>('get_diagnostics');
      await invoke('copy_plain_text', { text });
      toastStore.add(t.diagnosticsCopied, 'success');
    } catch (err) {
      toastStore.add(userError(err, 'operationFailed'), 'error');
    }
  }

  async function openLogs() {
    try {
      await invoke('open_log_folder');
    } catch (err) {
      toastStore.add(userError(err, 'operationFailed'), 'error');
    }
  }

  function openGitHub(path = '') {
    invoke('open_url', { url: 'https://github.com/RustyPiano/ClipLeaf' + path }).catch((error) =>
      toastStore.add(userError(error), 'error')
    );
  }
</script>

<svelte:window onfocus={() => (settingsHidden = false)} />

<div class="space-y-6">
  <h2 class="text-lg font-semibold">{t.settingsAbout}</h2>

  <Card class="space-y-5 p-6">
    <div class="flex items-center gap-4">
      <img src={appIcon} alt="" class="h-12 w-12" />
      <div>
        <h3 class="text-base font-semibold">{t.appName}</h3>
        <p class="text-sm text-muted-foreground">{t.appTagline}</p>
        <p class="mt-1 flex items-center gap-2 text-xs text-muted-foreground">
          {#if status}<span class="font-mono">v{status.currentVersion}</span>{/if}
          <button type="button" onclick={() => openGitHub()} class="text-primary hover:underline">
            GitHub
          </button>
        </p>
      </div>
    </div>

    <Announcement active={!settingsHidden} notices={status?.config?.announcements} />

    <div class="space-y-3 border-t border-border pt-5">
      {#if status?.available && status.latestVersion && !status.readyToRestart}
        {#if !installing}
          <div class="flex items-center justify-between text-sm">
            <span class="font-medium">{t.updateAvailable}</span>
            <span class="font-mono">{status.latestVersion}</span>
          </div>
        {/if}
        {#if status.body}
          <div class="max-h-48 overflow-y-auto rounded-md border border-border bg-muted/40 p-3">
            <p class="mb-1 text-xs font-medium text-muted-foreground">{t.releaseNotes}</p>
            <p class="whitespace-pre-wrap text-sm">{status.body}</p>
          </div>
        {/if}
      {/if}

      {#if installing}
        <div class="space-y-1.5" role="status">
          <div class="flex items-center justify-between text-sm">
            <span class="font-medium">
              {progressPercent === 100
                ? t.installing
                : progressPercent === null
                  ? t.downloadingUpdate
                  : i18n.format(t.downloadProgress, { percent: progressPercent })}
            </span>
            <span class="font-mono">{status?.latestVersion}</span>
          </div>
          {#if progressPercent === null}
            <progress class="block h-2 w-full accent-primary" aria-label={t.installUpdate}
            ></progress>
          {:else}
            <progress
              class="block h-2 w-full accent-primary"
              aria-label={t.installUpdate}
              max="100"
              value={progressPercent}
            ></progress>
          {/if}
        </div>
      {:else if status?.readyToRestart}
        <div class="flex items-center justify-between gap-3 text-sm" role="status">
          <span>{t.updateInstalled}</span>
          <Button size="sm" class="gap-1.5" onclick={restart}>
            <RotateCw class="h-3.5 w-3.5" />{t.restartNow}
          </Button>
        </div>
      {:else}
        <div class="flex gap-2">
          <Button
            variant="secondary"
            class="flex-1 gap-2"
            onclick={checkForUpdates}
            disabled={checking}
          >
            {#if checking}
              <Loader2 class="h-4 w-4 animate-spin" /> {t.checking}
            {:else}
              <RefreshCw class="h-4 w-4" /> {t.checkUpdate}
            {/if}
          </Button>
          {#if status?.available}
            <Button class="flex-1 gap-2" onclick={installUpdate} disabled={checking}>
              <Download class="h-4 w-4" />
              {t.installUpdate}
            </Button>
          {/if}
        </div>
      {/if}

      {#if message}
        <p class="cursor-text text-center text-sm text-muted-foreground select-text" role="status">
          {message}
        </p>
      {/if}
    </div>

    <div class="flex items-center justify-between gap-4 border-t border-border pt-5">
      <div class="space-y-0.5">
        <label for="auto-check-updates" class="cursor-pointer text-sm font-medium">
          {t.autoCheckUpdates}
        </label>
        <p class="text-xs text-muted-foreground">{t.autoCheckUpdatesDesc}</p>
      </div>
      <Switch id="auto-check-updates" bind:checked={settings.autoCheckUpdates} />
    </div>

    <div class="flex items-center justify-between gap-4 border-t border-border pt-5">
      <div class="space-y-0.5">
        <label for="share-usage-stats" class="cursor-pointer text-sm font-medium">
          {t.shareUsageStats}
        </label>
        <p class="text-xs text-muted-foreground">{t.shareUsageStatsDesc}</p>
      </div>
      <Switch id="share-usage-stats" bind:checked={settings.shareUsageStats} />
    </div>
  </Card>

  <WhatsNew />

  <Card class="space-y-3 p-6">
    <div class="space-y-0.5">
      <span class="text-sm font-medium">{t.diagnostics}</span>
      <p class="text-xs text-muted-foreground">{t.diagnosticsDesc}</p>
    </div>
    <div class="flex flex-wrap gap-2">
      <Button variant="outline" size="sm" class="gap-1.5" onclick={copyDiagnostics}>
        <ClipboardCopy class="h-3.5 w-3.5" />{t.copyDiagnostics}
      </Button>
      <Button variant="outline" size="sm" class="gap-1.5" onclick={openLogs}>
        <FolderOpen class="h-3.5 w-3.5" />{t.openLogs}
      </Button>
      <Button variant="ghost" size="sm" onclick={() => openGitHub('/issues/new')}>
        {settingsText[i18n.locale].feedback}
      </Button>
    </div>
  </Card>
</div>
