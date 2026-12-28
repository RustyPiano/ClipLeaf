<script lang="ts">
  import { expand } from '$lib/motion';
  import Button from '$lib/components/ui/Button.svelte';
  import Disclosure from '$lib/components/ui/Disclosure.svelte';
  import Swap from '$lib/components/ui/Swap.svelte';
  import SwapLabel from '$lib/components/ui/SwapLabel.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import {
    RefreshCw,
    Download,
    RotateCw,
    ClipboardCopy,
    FolderOpen,
    ExternalLink,
    Mail,
  } from 'lucide-svelte';
  import WhatsNew from '$lib/components/WhatsNew.svelte';
  import Announcement from '$lib/components/Announcement.svelte';
  import ReleaseNotes from './ReleaseNotes.svelte';
  import { settingsText } from '$lib/i18n/settings';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import { i18n } from '$lib/i18n';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import appIcon from '../../../../src-tauri/icons/128x128.png';
  import type { FeatureId } from '$lib/i18n/guide';
  import type { SettingsControls, UpdateInfo, UpdateProgress } from '$lib/types';

  let {
    settings,
    save,
    highlight,
    onOpenFeature,
  }: SettingsControls & { onOpenFeature: (feature: FeatureId) => void } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);
  const github = 'https://github.com/RustyPiano/ClipLeaf';
  const website = $derived(
    i18n.locale === 'zh-CN' ? 'https://clipleaf.app/' : 'https://clipleaf.app/en/'
  );

  let status = $state<UpdateInfo | null>(null);
  let checking = $state(false);
  let installRequested = $state(false);
  const progress = $derived(status?.progress);
  const installing = $derived(!status?.readyToRestart && (installRequested || progress != null));
  let message = $state('');
  let requested = $state(false);
  const step = $derived(
    installing
      ? 'installing'
      : status?.readyToRestart
        ? 'ready'
        : status?.available
          ? 'available'
          : 'idle'
  );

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
    requested = true;
    try {
      status = await invoke<UpdateInfo>('check_for_updates');
      message = status.available ? '' : t.noUpdateAvailable;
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

  async function reportIssue() {
    try {
      const diagnostics = await invoke<string>('get_diagnostics');
      const [version, system] = diagnostics.split('\n', 2);
      const params = new URLSearchParams({
        template: i18n.locale === 'zh-CN' ? 'bug-zh.yml' : 'bug-en.yml',
        version: version.replace(/^ClipLeaf /, ''),
        system: system.replace(/^OS: /, '').trim(),
        diagnostics,
      });
      openUrl(`${github}/issues/new?${params}`);
    } catch (err) {
      toastStore.add(userError(err, 'operationFailed'), 'error');
    }
  }

  function openUrl(url: string) {
    invoke('open_url', { url }).catch((error) => toastStore.add(userError(error), 'error'));
  }

  function openLocal(command: 'open_log_folder' | 'open_licenses' | 'open_feedback_email') {
    invoke(command).catch((error) => toastStore.add(userError(error, 'operationFailed'), 'error'));
  }
</script>

{#snippet webLink(label: string, url: string, showIcon = false)}
  <button
    type="button"
    {@attach highlight(label)}
    class="inline-flex min-h-6 items-center gap-1 hover:text-foreground hover:underline"
    onclick={() => openUrl(url)}
  >
    {label}
    {#if showIcon}<ExternalLink class="size-3 shrink-0" aria-hidden="true" />{/if}
  </button>
{/snippet}

<div class="settings-sections">
  <section>
    <div class="settings-rows divide-y divide-border">
      <div {@attach highlight(t.checkUpdate)} class="flex items-center gap-2 sm:gap-3">
        <img src={appIcon} alt="" class="size-8 sm:size-12 shrink-0 rounded-xl shadow-xs" />
        <div class="min-w-0 flex-1 space-y-0.5">
          <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5">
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
        <div class="flex max-w-[48%] flex-col items-end gap-1.5 text-right text-xs">
          {#key !!status}
            <Swap value={step} align="end" class="max-w-full">
              {#if step === 'installing'}
                <div class="ml-auto w-48 max-w-full space-y-2" role="status">
                  <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 text-xs">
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
                    <progress class="qb-progress h-1.5 w-full" aria-label={t.installUpdate}
                    ></progress>
                  {:else}
                    <progress
                      class="qb-progress h-1.5 w-full"
                      aria-label={t.installUpdate}
                      max="100"
                      value={progressPercent}
                    ></progress>
                  {/if}
                </div>
              {:else if step === 'ready'}
                <div class="flex flex-col items-end gap-1.5" role="status">
                  <span class="text-foreground">{t.updateInstalled}</span>
                  <Button size="sm" class="gap-1.5 rounded-lg" onclick={restart}>
                    <RotateCw class="h-3.5 w-3.5" aria-hidden="true" />{t.restartNow}
                  </Button>
                </div>
              {:else}
                <div class="flex flex-col items-end gap-1.5">
                  {#if status?.available}
                    <span class="font-medium" role="status">
                      {t.updateAvailable}
                      {status.latestVersion}
                    </span>
                  {/if}
                  <div class="flex flex-wrap items-center justify-end gap-1.5">
                    <Button
                      variant="outline"
                      size="sm"
                      class="gap-1.5 rounded-lg max-sm:px-1.5"
                      data-tip={t.checkUpdate}
                      data-tip-clipped={status?.available ? undefined : ''}
                      aria-label={checking ? t.checking : t.checkUpdate}
                      onclick={checkForUpdates}
                      disabled={checking}
                    >
                      <RefreshCw
                        class={checking ? 'h-3.5 w-3.5 animate-spin' : 'h-3.5 w-3.5'}
                        aria-hidden="true"
                      />
                      {#if step === 'idle'}
                        <SwapLabel value={checking} reserve={[t.checking, t.checkUpdate]}>
                          {checking ? t.checking : t.checkUpdate}
                        </SwapLabel>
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
                  </div>
                </div>
              {/if}
            </Swap>
          {/key}
          {#if message}
            <p
              transition:expand
              class="cursor-text text-xs text-muted-foreground select-text"
              role="status"
            >
              {message}
            </p>
          {/if}
        </div>
      </div>
      <Announcement notices={status?.config?.announcements} />
      {#if status?.available && status.body && !status.readyToRestart}
        <div transition:expand={{ animate: requested }}>
          <div
            class="max-h-48 overflow-y-auto rounded-lg border border-border bg-muted/40 px-3 py-2.5"
          >
            <p class="mb-1 text-xs font-medium text-muted-foreground">{t.releaseNotes}</p>
            <ReleaseNotes body={status.body} {openUrl} />
          </div>
        </div>
      {/if}
    </div>
    <WhatsNew {highlight} onOpen={onOpenFeature} />
  </section>

  <section>
    <h3 class="text-muted-foreground" {@attach highlight(labels.preferences)}>
      {labels.preferences}
    </h3>
    <div class="settings-rows divide-y divide-border">
      <label
        {@attach highlight(t.autoCheckUpdates)}
        class="flex cursor-pointer items-center justify-between gap-4"
      >
        <div class="min-w-0 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.autoCheckUpdates}
          </span>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.autoCheckUpdatesDesc}</p>
        </div>
        <Switch
          id="auto-check-updates"
          bind:checked={
            () => settings.autoCheckUpdates, (value) => save({ autoCheckUpdates: value })
          }
        />
      </label>

      <label
        {@attach highlight(t.shareUsageStats)}
        data-tip={t.shareUsageStatsHint}
        class="flex cursor-pointer items-center justify-between gap-4"
      >
        <div class="min-w-0 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.shareUsageStats}
          </span>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.shareUsageStatsDesc}</p>
        </div>
        <Switch
          id="share-usage-stats"
          data-tip={t.shareUsageStatsHint}
          {...{ 'aria-description': t.shareUsageStatsHint }}
          bind:checked={() => settings.shareUsageStats, (value) => save({ shareUsageStats: value })}
        />
      </label>
    </div>
  </section>

  <section aria-labelledby="about-help">
    <h3 id="about-help" class="text-muted-foreground" {@attach highlight(labels.help)}>
      {labels.help}
    </h3>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-1 pt-1 pb-3 text-[13px]">
      {@render webLink(labels.userGuide, website + 'guide/', true)}
      {@render webLink(labels.syncGuide, website + 'sync/', true)}
      {@render webLink(labels.backupGuide, website + 'backup/', true)}
    </div>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-1 pb-3 text-[13px]">
      <div class="flex flex-wrap items-center gap-x-2">
        <button
          type="button"
          {@attach highlight(labels.emailFeedback)}
          class="inline-flex min-h-7 items-center gap-1.5 hover:underline"
          onclick={() => openLocal('open_feedback_email')}
        >
          <Mail class="size-3.5" aria-hidden="true" />
          {labels.emailFeedback}
        </button>
        <span class="cursor-text select-all text-xs text-muted-foreground">me@rustypiano.com</span>
      </div>
      <button
        type="button"
        class="inline-flex min-h-7 items-center gap-1 hover:underline"
        {@attach highlight(labels.feedback)}
        onclick={reportIssue}
        data-tip={labels.feedbackHint}
      >
        {labels.feedback}<ExternalLink class="size-3" aria-hidden="true" />
      </button>
    </div>

    <Disclosure
      label={t.diagnostics}
      {highlight}
      class="border-t border-border"
      buttonClass="text-sm font-medium"
    >
      <div class="space-y-2">
        <p class="text-xs leading-relaxed text-muted-foreground">{t.diagnosticsDesc}</p>
        <div class="flex flex-wrap items-center gap-x-1.5 gap-y-2">
          <Button
            variant="outline"
            size="sm"
            class="gap-1.5 rounded-lg"
            {@attach highlight(t.copyDiagnostics)}
            onclick={copyDiagnostics}
          >
            <ClipboardCopy class="h-3.5 w-3.5" aria-hidden="true" />{t.copyDiagnostics}
          </Button>
          <Button
            variant="outline"
            size="sm"
            class="gap-1.5 rounded-lg"
            {@attach highlight(t.openLogs)}
            onclick={() => openLocal('open_log_folder')}
          >
            <FolderOpen class="h-3.5 w-3.5" aria-hidden="true" />{t.openLogs}
          </Button>
        </div>
      </div>
    </Disclosure>
  </section>

  <footer
    class="flex flex-wrap items-center justify-between gap-x-5 gap-y-1 border-t border-border pt-2.5 text-xs text-muted-foreground"
  >
    <div class="flex flex-wrap items-center gap-x-4">
      {@render webLink(labels.website, website)}
      {@render webLink('GitHub', github)}
      {@render webLink(labels.supportProject, website + 'support/')}
    </div>
    <div class="flex flex-wrap items-center gap-x-4">
      {@render webLink(labels.privacyPolicy, website + 'privacy/')}
      {@render webLink(labels.serviceTerms, website + 'terms/')}
      <button
        type="button"
        {@attach highlight(labels.licenses)}
        class="min-h-6 hover:text-foreground hover:underline"
        onclick={() => openLocal('open_licenses')}
      >
        {labels.licenses}
      </button>
    </div>
  </footer>
</div>
