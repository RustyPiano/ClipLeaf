<script lang="ts">
  import Card from '$lib/components/ui/Card.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import {
    Loader2,
    RefreshCw,
    Download,
    RotateCw,
    ClipboardCopy,
    FolderOpen,
    ExternalLink,
  } from 'lucide-svelte';
  import WhatsNew from '$lib/components/WhatsNew.svelte';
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

<div class="space-y-6">
  <h2 class="text-lg font-semibold tracking-[-0.015em]">{t.settingsAbout}</h2>

  <Card class="divide-y divide-border">
    <div class="flex flex-wrap items-center gap-4 px-4 py-4 sm:px-5">
      <img src={appIcon} alt="" class="h-12 w-12 shrink-0 rounded-xl shadow-xs" />
      <div class="min-w-0 flex-1 space-y-0.5">
        <div class="flex flex-wrap items-center gap-2">
          <h3 class="text-base font-semibold leading-snug text-foreground">{t.appName}</h3>
          {#if status}
            <span
              class="rounded-md bg-muted px-1.5 py-0.5 font-mono text-[11px] font-medium text-muted-foreground"
            >
              v{status.currentVersion}
            </span>
          {/if}
        </div>
        <p class="text-xs leading-snug text-muted-foreground">{t.appTagline}</p>
      </div>
      <Button
        variant="ghost"
        size="sm"
        class="h-7 shrink-0 gap-1 rounded-lg px-2.5 text-xs text-muted-foreground hover:text-foreground"
        onclick={() => openGitHub()}
      >
        GitHub
        <ExternalLink class="h-3 w-3" aria-hidden="true" />
      </Button>
    </div>

    <div class="space-y-3 px-4 py-3.5 sm:px-5">
      {#if status?.available && status.latestVersion && !status.readyToRestart}
        {#if !installing}
          <div class="flex items-center justify-between gap-3 text-sm">
            <span class="font-medium text-foreground">{t.updateAvailable}</span>
            <span class="rounded-md bg-muted px-1.5 py-0.5 font-mono text-xs text-foreground">
              {status.latestVersion}
            </span>
          </div>
        {/if}
        {#if status.body}
          <div class="max-h-48 overflow-y-auto rounded-lg border border-border bg-muted/40 p-3">
            <p class="mb-1 text-xs font-medium text-muted-foreground">{t.releaseNotes}</p>
            <p class="whitespace-pre-wrap text-xs leading-relaxed text-foreground">
              {status.body}
            </p>
          </div>
        {/if}
      {/if}

      {#if installing}
        <div class="space-y-2" role="status">
          <div class="flex items-center justify-between gap-3 text-xs">
            <span class="font-medium text-foreground">
              {progressPercent === 100
                ? t.installing
                : progressPercent === null
                  ? t.downloadingUpdate
                  : i18n.format(t.downloadProgress, { percent: progressPercent })}
            </span>
            <span class="font-mono text-muted-foreground">{status?.latestVersion}</span>
          </div>
          {#if progressPercent === null}
            <progress class="qb-progress h-1.5 w-full" aria-label={t.installUpdate}></progress>
          {:else}
            <progress
              class="qb-progress h-1.5 w-full"
              aria-label={t.installUpdate}
              max="100"
              value={progressPercent}
            ></progress>
          {/if}
        </div>
      {:else if status?.readyToRestart}
        <div class="flex flex-wrap items-center justify-between gap-3 text-sm" role="status">
          <span class="text-foreground">{t.updateInstalled}</span>
          <Button size="sm" class="gap-1.5 rounded-lg" onclick={restart}>
            <RotateCw class="h-3.5 w-3.5" aria-hidden="true" />{t.restartNow}
          </Button>
        </div>
      {:else}
        <div class="flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            class="gap-1.5 rounded-lg"
            onclick={checkForUpdates}
            disabled={checking}
          >
            {#if checking}
              <Loader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" /> {t.checking}
            {:else}
              <RefreshCw class="h-3.5 w-3.5" aria-hidden="true" /> {t.checkUpdate}
            {/if}
          </Button>
          {#if status?.available}
            <Button
              size="sm"
              class="gap-1.5 rounded-lg"
              onclick={installUpdate}
              disabled={checking}
            >
              <Download class="h-3.5 w-3.5" aria-hidden="true" />
              {t.installUpdate}
            </Button>
          {/if}
          {#if message}
            <p class="cursor-text text-xs text-muted-foreground select-text" role="status">
              {message}
            </p>
          {/if}
        </div>
      {/if}

      {#if message && (installing || status?.readyToRestart)}
        <p class="cursor-text text-xs text-muted-foreground select-text" role="status">
          {message}
        </p>
      {/if}
    </div>

    <label class="flex cursor-pointer items-center justify-between gap-4 px-4 py-3.5 sm:px-5">
      <div class="min-w-0 space-y-0.5">
        <span class="block text-sm font-medium leading-snug text-foreground">
          {t.autoCheckUpdates}
        </span>
        <p class="text-xs leading-relaxed text-muted-foreground">{t.autoCheckUpdatesDesc}</p>
      </div>
      <Switch id="auto-check-updates" bind:checked={settings.autoCheckUpdates} />
    </label>
  </Card>

  <WhatsNew />

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{t.diagnostics}</h3>
    <Card class="space-y-3 px-4 py-3.5 sm:px-5">
      <p class="text-xs leading-relaxed text-muted-foreground">{t.diagnosticsDesc}</p>
      <div class="flex flex-wrap items-center gap-2">
        <Button variant="outline" size="sm" class="gap-1.5 rounded-lg" onclick={copyDiagnostics}>
          <ClipboardCopy class="h-3.5 w-3.5" aria-hidden="true" />{t.copyDiagnostics}
        </Button>
        <Button variant="outline" size="sm" class="gap-1.5 rounded-lg" onclick={openLogs}>
          <FolderOpen class="h-3.5 w-3.5" aria-hidden="true" />{t.openLogs}
        </Button>
        <Button
          variant="ghost"
          size="sm"
          class="rounded-lg text-muted-foreground hover:text-foreground"
          onclick={() => openGitHub('/issues/new')}
        >
          {settingsText[i18n.locale].feedback}
        </Button>
      </div>
    </Card>
  </section>
</div>
