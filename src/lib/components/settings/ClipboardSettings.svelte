<script lang="ts">
  import { onMount } from 'svelte';
  import { settingsText } from '$lib/i18n/settings';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { isMac } from '$lib/utils/platform';
  import Card from '$lib/components/ui/Card.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import Input from '$lib/components/ui/Input.svelte';
  import { X, Plus } from 'lucide-svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { i18n } from '$lib/i18n';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import type { Settings, StorageUsage } from '$lib/types';

  let {
    settings = $bindable(),
  }: {
    settings: Settings;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);

  const pasteFormats = [
    { value: 'original', labelKey: 'pasteFormatOriginal', descKey: 'pasteFormatOriginalDesc' },
    { value: 'takePlain', labelKey: 'pasteFormatTakePlain', descKey: 'pasteFormatTakePlainDesc' },
    {
      value: 'globalPlain',
      labelKey: 'pasteFormatGlobalPlain',
      descKey: 'pasteFormatGlobalPlainDesc',
    },
  ] as const;

  let newIgnoredApp = $state('');
  let newExcludedDomain = $state('');
  let limitInput = $state<HTMLInputElement>();
  let limitInvalid = $state(false);
  let checkingLimit = $state(false);
  let hasAccess = $state<boolean | null>(null);
  let textSizeInvalid = $state(false);
  let imageSizeInvalid = $state(false);

  onMount(checkAccess);

  function checkAccess() {
    if (!isMac) return;
    invoke<boolean>('check_accessibility_permission')
      .then((value) => (hasAccess = value))
      .catch((error) => toastStore.add(userError(error), 'error'));
  }

  function requestAccess() {
    invoke('open_accessibility_settings').catch((error) =>
      toastStore.add(userError(error), 'error')
    );
  }

  async function confirmHistoryShrink(limit: number) {
    const usage = await invoke<StorageUsage>('get_storage_usage');
    const removed = usage.total - usage.pinned - limit;
    if (removed <= 0) return true;
    return confirmStore.ask({
      title: t.maxHistoryItems,
      message: i18n.format(t.confirmShrinkHistory, { count: removed }),
      confirmLabel: t.delete,
      destructive: true,
    });
  }

  async function commitMaxItems(limit: number) {
    if (checkingLimit) return;
    limitInvalid = !Number.isInteger(limit) || limit < 1 || limit > 10000;
    if (limitInvalid) return;
    checkingLimit = true;
    try {
      if (limit >= settings.maxHistoryItems || (await confirmHistoryShrink(limit))) {
        settings.maxHistoryItems = limit;
      }
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      if (limitInput) limitInput.value = String(settings.maxHistoryItems);
      checkingLimit = false;
    }
  }

  async function changeRetention(select: HTMLSelectElement) {
    const days = Number(select.value);
    select.value = String(settings.historyRetentionDays);
    try {
      if (days && (!settings.historyRetentionDays || days < settings.historyRetentionDays)) {
        const count = await invoke<number>('count_expired_clips', { days });
        if (
          count &&
          !(await confirmStore.ask({
            title: t.retention,
            message: i18n.format(t.confirmShrinkHistory, { count }),
            confirmLabel: t.delete,
            destructive: true,
          }))
        )
          return;
      }
      settings.historyRetentionDays = days;
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async function chooseApp() {
    try {
      const app = await invoke<string | null>('pick_ignored_app');
      if (app) {
        appIconStore.invalidate(app);
        addIgnoredApp(app);
      }
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  function addIgnoredApp(value = newIgnoredApp) {
    const trimmed = value.trim();
    if (!trimmed) {
      return;
    }
    const alreadyListed = settings.ignoredApps.some(
      (app: string) => app.toLowerCase() === trimmed.toLowerCase()
    );
    if (!alreadyListed) {
      settings.ignoredApps = [...settings.ignoredApps, trimmed];
    }
    newIgnoredApp = '';
  }

  function removeIgnoredApp(app: string) {
    settings.ignoredApps = settings.ignoredApps.filter((existing: string) => existing !== app);
  }

  function handleIgnoredAppKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && !event.isComposing && event.keyCode !== 229) {
      event.preventDefault();
      addIgnoredApp();
    }
  }

  function addExcludedDomain() {
    const trimmed = newExcludedDomain.trim().toLowerCase();
    if (!trimmed) {
      return;
    }
    if (!settings.trackingExcludedDomains.includes(trimmed)) {
      settings.trackingExcludedDomains = [...settings.trackingExcludedDomains, trimmed];
    }
    newExcludedDomain = '';
  }

  function removeExcludedDomain(domain: string) {
    settings.trackingExcludedDomains = settings.trackingExcludedDomains.filter(
      (existing: string) => existing !== domain
    );
  }

  const BYTES_PER_MB = 1_000_000;
  const TEXT_SIZE_MB = { min: 4096 / BYTES_PER_MB, max: 50 };
  const IMAGE_DIMENSION = { min: 512, max: 16384 };

  const maxTextMb = $derived(settings.maxTextBytes / BYTES_PER_MB);
</script>

<svelte:window onfocus={checkAccess} />

<div class="space-y-6">
  <h2 class="text-lg font-semibold">{t.settingsClipboard}</h2>

  <section class="space-y-3">
    <h3 class="text-sm font-semibold">{t.history}</h3>
    <Card class="p-6 space-y-5">
      <div class="space-y-2">
        <div class="flex items-center justify-between gap-3">
          <label for="max-items" class="text-sm font-medium">{labels.historyLimit}</label>
          <input
            id="max-items"
            type="number"
            min="1"
            max="10000"
            step="1"
            required
            bind:this={limitInput}
            value={settings.maxHistoryItems}
            disabled={checkingLimit}
            aria-invalid={limitInvalid}
            aria-describedby={limitInvalid ? 'history-limit-error' : undefined}
            oninput={() => (limitInvalid = false)}
            onchange={(event) => void commitMaxItems(event.currentTarget.valueAsNumber)}
            onkeydown={(event) => {
              if (event.key === 'Enter' && !event.isComposing && event.keyCode !== 229) {
                event.preventDefault();
                event.currentTarget.blur();
              }
            }}
            class="w-28 h-9 rounded-md border border-input bg-transparent px-3 text-right text-sm"
          />
        </div>
        {#if limitInvalid}
          <p id="history-limit-error" class="text-right text-xs text-destructive">
            {labels.historyRange}
          </p>
        {/if}
        <div class="flex flex-wrap justify-end gap-1">
          {#each [100, 500, 1000, 5000, 10000] as limit (limit)}
            <button
              type="button"
              disabled={checkingLimit}
              aria-pressed={settings.maxHistoryItems === limit}
              class="rounded-md px-2 py-1 text-xs tabular-nums text-muted-foreground hover:bg-accent hover:text-foreground aria-pressed:bg-accent aria-pressed:text-foreground"
              onmousedown={(event) => event.preventDefault()}
              onclick={() => void commitMaxItems(limit)}
            >
              {limit}
            </button>
          {/each}
        </div>
      </div>

      <div class="flex items-center justify-between gap-3">
        <label for="history-retention" class="text-sm font-medium">{t.retention}</label>
        <select
          id="history-retention"
          class="rounded-md border border-input bg-background px-2 py-1 text-sm"
          value={settings.historyRetentionDays}
          onchange={(event) => void changeRetention(event.currentTarget)}
        >
          <option value={0}>{t.noExpiry}</option>
          <option value={1}>{t.oneDay}</option>
          {#each [7, 30] as days (days)}
            <option value={days}>{i18n.format(t.retentionDays, { days })}</option>
          {/each}
        </select>
      </div>
    </Card>
  </section>

  <section class="space-y-3">
    <h3 class="text-sm font-semibold">{t.paste}</h3>
    <Card class="p-6 space-y-5">
      <div class="flex items-center justify-between gap-3">
        <div class="space-y-0.5">
          <label for="auto-paste" class="text-sm font-medium cursor-pointer">
            {t.autoPaste}
          </label>
          <p class="text-xs text-muted-foreground">
            {t.autoPasteDesc}
          </p>
          {#if isMac && settings.autoPaste}
            <div class="flex min-h-5 flex-wrap items-center gap-2 pt-1 text-xs" role="status">
              {#if hasAccess}
                <span class="text-muted-foreground">{labels.accessibilityGranted}</span>
              {:else if hasAccess === false}
                <span>{labels.accessibilityRequired}</span>
                <button
                  type="button"
                  class="font-medium underline underline-offset-2"
                  onclick={requestAccess}
                >
                  {t.openSettings}
                </button>
              {/if}
            </div>
          {/if}
        </div>
        <Switch id="auto-paste" bind:checked={settings.autoPaste} />
      </div>

      <div class="space-y-2">
        <span class="block text-sm font-medium" id="paste-format-label">{t.pasteFormat}</span>
        <div class="space-y-2" role="radiogroup" aria-labelledby="paste-format-label">
          {#each pasteFormats as format (format.value)}
            <label
              class="flex items-start gap-3 p-3 rounded-lg border-2 transition-all hover:bg-muted/50 cursor-pointer has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2
                        {settings.pasteFormat === format.value
                ? 'border-primary bg-primary/5'
                : 'border-transparent bg-muted/20'}"
            >
              <input
                type="radio"
                name="paste-format"
                class="sr-only"
                value={format.value}
                aria-label={t[format.labelKey]}
                bind:group={settings.pasteFormat}
              />
              <div class="min-w-0 flex-1">
                <span class="block text-sm font-medium">{t[format.labelKey]}</span>
                <span class="mt-0.5 block text-xs text-muted-foreground">{t[format.descKey]}</span>
              </div>
            </label>
          {/each}
        </div>
      </div>
    </Card>
  </section>

  <section class="space-y-3">
    <h3 class="text-sm font-semibold">{labels.privacy}</h3>
    <Card class="p-6 space-y-5">
      <div class="flex items-center justify-between gap-3">
        <div class="space-y-0.5">
          <label for="ignore-concealed" class="text-sm font-medium cursor-pointer">
            {t.ignoreConcealed}
          </label>
          <p class="text-xs text-muted-foreground">
            {t.ignoreConcealedDesc}
          </p>
        </div>
        <Switch id="ignore-concealed" bind:checked={settings.ignoreConcealed} />
      </div>

      <div class="flex items-center justify-between gap-3">
        <div class="space-y-0.5">
          <label for="skip-secrets" class="text-sm font-medium cursor-pointer">
            {t.skipSecrets}
          </label>
          <p class="text-xs text-muted-foreground">
            {t.skipSecretsDesc}
          </p>
        </div>
        <Switch id="skip-secrets" bind:checked={settings.skipSecrets} />
      </div>

      {#if isMac}
        <div class="space-y-3">
          <div class="space-y-0.5">
            <label for="ignored-app" class="text-sm font-medium">{t.ignoredApps}</label>
            <p class="text-xs text-muted-foreground">
              {t.ignoredAppsDesc}
            </p>
          </div>

          <div class="flex gap-2">
            <Input
              id="ignored-app"
              bind:value={newIgnoredApp}
              placeholder={t.ignoredAppsPlaceholder}
              onkeydown={handleIgnoredAppKeydown}
              class="flex-1 min-w-0"
            />
            <Button variant="secondary" onclick={() => addIgnoredApp()} class="gap-1.5 shrink-0">
              <Plus class="h-4 w-4" />
              {t.addIgnoredApp}
            </Button>
            <Button variant="outline" onclick={chooseApp}>{labels.chooseApp}</Button>
          </div>

          {#if settings.ignoredApps.length > 0}
            <ul class="space-y-1.5">
              {#each settings.ignoredApps as app (app)}
                {@const icon = appIconStore.get(app)}
                <li
                  class="flex items-center justify-between gap-2 rounded-md border border-border bg-muted/40 px-3 py-1.5 text-sm"
                >
                  {#if icon}<img src={icon} alt="" class="h-5 w-5 shrink-0 rounded-md" />{/if}
                  <span class="flex-1 truncate">{app}</span>
                  <button
                    type="button"
                    aria-label={t.removeIgnoredApp + ' ' + app}
                    onclick={() => removeIgnoredApp(app)}
                    class="text-muted-foreground hover:text-destructive transition-colors shrink-0"
                  >
                    <X class="h-3.5 w-3.5" />
                  </button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="text-xs text-muted-foreground">{t.noIgnoredApps}</p>
          {/if}
        </div>
      {/if}
    </Card>
  </section>

  <section class="space-y-3">
    <h3 class="text-sm font-semibold">{labels.links}</h3>
    <Card class="p-6 space-y-5">
      <div class="flex items-center justify-between gap-3">
        <div class="space-y-0.5">
          <label for="clean-tracking-links" class="text-sm font-medium cursor-pointer">
            {t.cleanTrackingLinks}
          </label>
          <p class="text-xs text-muted-foreground">
            {t.cleanTrackingLinksDesc}
          </p>
        </div>
        <Switch id="clean-tracking-links" bind:checked={settings.cleanTrackingLinks} />
      </div>

      {#if settings.cleanTrackingLinks}
        <div class="space-y-2">
          <div class="space-y-0.5">
            <label for="excluded-domain" class="text-sm font-medium">
              {t.trackingExcludedDomains}
            </label>
            <p class="text-xs text-muted-foreground">{t.trackingExcludedDomainsDesc}</p>
          </div>
          <div class="flex gap-2">
            <Input
              id="excluded-domain"
              bind:value={newExcludedDomain}
              placeholder={t.trackingExcludedDomainsPlaceholder}
              onkeydown={(event: KeyboardEvent) => {
                if (event.key === 'Enter' && !event.isComposing && event.keyCode !== 229) {
                  event.preventDefault();
                  addExcludedDomain();
                }
              }}
              class="flex-1"
            />
            <Button variant="secondary" onclick={addExcludedDomain} class="gap-1.5 shrink-0">
              <Plus class="h-4 w-4" />
              {t.addIgnoredApp}
            </Button>
          </div>
          {#if settings.trackingExcludedDomains.length > 0}
            <ul class="space-y-1.5">
              {#each settings.trackingExcludedDomains as domain (domain)}
                <li
                  class="flex items-center justify-between gap-2 rounded-md border border-border bg-muted/40 px-3 py-1.5 text-sm"
                >
                  <span class="truncate">{domain}</span>
                  <button
                    type="button"
                    aria-label={i18n.format(t.removeExcludedDomain, { domain })}
                    onclick={() => removeExcludedDomain(domain)}
                    class="text-muted-foreground hover:text-destructive transition-colors shrink-0"
                  >
                    <X class="h-3.5 w-3.5" />
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {/if}
    </Card>
  </section>

  <section class="space-y-3">
    <h3 class="text-sm font-semibold">{labels.capacity}</h3>
    <Card class="p-6 space-y-5">
      <div class="flex items-center justify-between gap-4">
        <div class="space-y-0.5">
          <label for="max-text-bytes" class="text-sm font-medium">{t.maxTextBytes}</label>
          <p class="text-xs text-muted-foreground">
            {t.maxTextBytesDesc}
          </p>
          {#if textSizeInvalid}
            <p id="text-size-error" class="text-xs text-destructive">
              {i18n.format(t.textSizeRange, TEXT_SIZE_MB)}
            </p>
          {/if}
        </div>
        <input
          id="max-text-bytes"
          type="number"
          min={TEXT_SIZE_MB.min}
          max={TEXT_SIZE_MB.max}
          step="any"
          required
          value={maxTextMb}
          aria-invalid={textSizeInvalid}
          aria-describedby={textSizeInvalid ? 'text-size-error' : undefined}
          oninput={() => (textSizeInvalid = false)}
          onchange={(event) => {
            textSizeInvalid = !event.currentTarget.validity.valid;
            if (textSizeInvalid) return;
            settings.maxTextBytes = Math.round(event.currentTarget.valueAsNumber * BYTES_PER_MB);
          }}
          class="w-24 h-9 rounded-md border border-input bg-transparent px-3 py-1 text-sm shadow-sm text-right focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        />
      </div>

      <div class="flex items-center justify-between gap-4">
        <div class="space-y-0.5">
          <label for="max-image-dimension" class="text-sm font-medium">{t.maxImageDimension}</label>
          <p class="text-xs text-muted-foreground">
            {t.maxImageDimensionDesc}
          </p>
          {#if imageSizeInvalid}
            <p id="image-size-error" class="text-xs text-destructive">
              {i18n.format(t.imageSizeRange, IMAGE_DIMENSION)}
            </p>
          {/if}
        </div>
        <input
          id="max-image-dimension"
          type="number"
          min="0"
          max={IMAGE_DIMENSION.max}
          step="1"
          required
          value={settings.maxImageDimension}
          aria-invalid={imageSizeInvalid}
          aria-describedby={imageSizeInvalid ? 'image-size-error' : undefined}
          oninput={() => (imageSizeInvalid = false)}
          onchange={(event) => {
            const value = event.currentTarget.valueAsNumber;
            imageSizeInvalid =
              !Number.isInteger(value) ||
              (value !== 0 && (value < IMAGE_DIMENSION.min || value > IMAGE_DIMENSION.max));
            if (!imageSizeInvalid) settings.maxImageDimension = value;
          }}
          class="w-24 h-9 rounded-md border border-input bg-transparent px-3 py-1 text-sm shadow-sm text-right focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        />
      </div>
    </Card>
  </section>
</div>
