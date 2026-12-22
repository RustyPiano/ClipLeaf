<script lang="ts">
  import { onMount } from 'svelte';
  import { settingsText } from '$lib/i18n/settings';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { isMac, isWindows } from '$lib/utils/platform';
  import Card from '$lib/components/ui/Card.svelte';
  import Button from '$lib/components/ui/Button.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import Input from '$lib/components/ui/Input.svelte';
  import NumberInput from '$lib/components/ui/NumberInput.svelte';
  import SegmentedControl from '$lib/components/ui/SegmentedControl.svelte';
  import { X, Plus } from 'lucide-svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { i18n } from '$lib/i18n';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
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

  const retentionOptions = $derived([
    { value: 0, label: t.noExpiry },
    { value: 1, label: t.oneDay },
    { value: 7, label: i18n.format(t.retentionDays, { days: 7 }) },
    { value: 30, label: i18n.format(t.retentionDays, { days: 30 }) },
  ]);

  let newIgnoredApp = $state('');
  let newExcludedDomain = $state('');
  let limitInput = $state<HTMLInputElement>();
  let limitInvalid = $state(false);
  let checkingLimit = $state(false);
  let checkingRetention = $state(false);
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
    return clipboardStore.confirmClear(
      t.maxHistoryItems,
      i18n.format(t.confirmShrinkHistory, { count: removed }),
      t.delete
    );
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

  async function changeRetention(days: number) {
    if (checkingRetention || days === settings.historyRetentionDays) return;
    checkingRetention = true;
    try {
      if (days && (!settings.historyRetentionDays || days < settings.historyRetentionDays)) {
        const count = await invoke<number>('count_expired_clips', { days });
        if (
          count &&
          !(await clipboardStore.confirmClear(
            t.retention,
            i18n.format(t.confirmShrinkHistory, { count }),
            t.delete
          ))
        )
          return;
      }
      settings.historyRetentionDays = days;
    } catch (error) {
      toastStore.add(userError(error), 'error');
    } finally {
      checkingRetention = false;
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
  <h2 class="text-lg font-semibold tracking-[-0.015em]">{t.settingsClipboard}</h2>

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{t.history}</h3>
    <Card class="divide-y divide-border">
      <div class="space-y-2.5 px-4 py-3.5 sm:px-5">
        <div class="flex items-center justify-between gap-4">
          <label for="max-items" class="text-sm font-medium leading-snug text-foreground">
            {labels.historyLimit}
          </label>
          <NumberInput
            id="max-items"
            min={1}
            max={10000}
            step={1}
            required
            bind:inputElement={limitInput}
            value={settings.maxHistoryItems}
            disabled={checkingLimit}
            invalid={limitInvalid}
            describedBy={limitInvalid ? 'history-limit-error' : undefined}
            class="w-24 shrink-0"
            oninput={() => (limitInvalid = false)}
            onchange={(event) => void commitMaxItems(event.currentTarget.valueAsNumber)}
            onkeydown={(event) => {
              if (event.key === 'Enter' && !event.isComposing && event.keyCode !== 229) {
                event.preventDefault();
                event.currentTarget.blur();
              }
            }}
          />
        </div>
        {#if limitInvalid}
          <p id="history-limit-error" class="text-right text-xs text-destructive">
            {labels.historyRange}
          </p>
        {/if}
        <div class="flex flex-wrap justify-end gap-1">
          {#each [100, 500, 1000, 5000, 10000] as limit (limit)}
            {@const active = settings.maxHistoryItems === limit}
            <button
              type="button"
              disabled={checkingLimit}
              aria-pressed={active}
              class={[
                'settings-no-press rounded-md border px-2 py-0.5 text-xs font-medium tabular-nums transition-colors disabled:pointer-events-none disabled:opacity-45',
                active
                  ? 'border-border bg-accent text-foreground'
                  : 'border-transparent bg-muted/60 text-muted-foreground hover:bg-accent/70 hover:text-foreground',
              ]}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => void commitMaxItems(limit)}
            >
              {limit}
            </button>
          {/each}
        </div>
      </div>

      <div
        class="flex flex-col gap-2.5 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between sm:px-5"
      >
        <span id="history-retention-label" class="text-sm font-medium leading-snug text-foreground">
          {t.retention}
        </span>
        <SegmentedControl
          id="history-retention"
          labelledBy="history-retention-label"
          layout="responsive-grid"
          options={retentionOptions}
          value={settings.historyRetentionDays}
          disabled={checkingRetention}
          onSelect={(days) => void changeRetention(days)}
        />
      </div>
    </Card>
  </section>

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{t.paste}</h3>
    <Card class="divide-y divide-border">
      <div class="space-y-2.5 px-4 py-3.5 sm:px-5">
        <label class="flex cursor-pointer items-center justify-between gap-4">
          <div class="min-w-0 space-y-0.5">
            <span class="block text-sm font-medium leading-snug text-foreground">
              {t.autoPaste}
            </span>
            <p class="text-xs leading-relaxed text-muted-foreground">{t.autoPasteDesc}</p>
          </div>
          <Switch id="auto-paste" bind:checked={settings.autoPaste} />
        </label>
        {#if isMac && settings.autoPaste && hasAccess !== null}
          <div
            class="flex flex-wrap items-center gap-2 rounded-lg bg-muted/50 px-3 py-2 text-xs"
            role="status"
          >
            <span
              class={[
                'h-1.5 w-1.5 shrink-0 rounded-full',
                hasAccess ? 'bg-[var(--success-accent)]' : 'bg-[var(--pin-accent)]',
              ]}
              aria-hidden="true"
            ></span>
            {#if hasAccess}
              <span class="text-muted-foreground">{labels.accessibilityGranted}</span>
            {:else}
              <span class="text-foreground">{labels.accessibilityRequired}</span>
              <button
                type="button"
                class="ml-auto font-medium text-primary underline underline-offset-2 hover:opacity-80"
                onclick={requestAccess}
              >
                {t.openSettings}
              </button>
            {/if}
          </div>
        {/if}
      </div>

      <div class="space-y-2.5 px-4 py-3.5 sm:px-5">
        <span
          class="block text-sm font-medium leading-snug text-foreground"
          id="paste-format-label"
        >
          {t.pasteFormat}
        </span>
        <div class="space-y-1.5" role="radiogroup" aria-labelledby="paste-format-label">
          {#each pasteFormats as format (format.value)}
            {@const selected = settings.pasteFormat === format.value}
            <label
              class={[
                'flex cursor-pointer items-start gap-2.5 rounded-lg border px-3 py-2.5 transition-colors has-[:focus-visible]:outline-[1.5px] has-[:focus-visible]:outline-[var(--ring)] has-[:focus-visible]:outline-offset-1',
                selected
                  ? 'border-primary/70 bg-primary/[0.04]'
                  : 'border-border bg-background/40 hover:bg-accent/50',
              ]}
            >
              <input
                type="radio"
                name="paste-format"
                class="settings-input-bare mt-0.5 h-4 w-4 shrink-0 appearance-none rounded-full border border-muted-foreground/45 bg-[var(--settings-control-bg)] transition-all checked:border-[5px] checked:border-primary focus-visible:outline-none"
                value={format.value}
                aria-label={t[format.labelKey]}
                bind:group={settings.pasteFormat}
              />
              <div class="min-w-0 flex-1">
                <span class="block text-sm font-medium leading-snug text-foreground">
                  {t[format.labelKey]}
                </span>
                <span class="mt-0.5 block text-xs leading-relaxed text-muted-foreground">
                  {t[format.descKey]}
                </span>
              </div>
            </label>
          {/each}
        </div>
      </div>
    </Card>
  </section>

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{labels.privacy}</h3>
    <Card class="divide-y divide-border">
      <label class="flex cursor-pointer items-center justify-between gap-4 px-4 py-3.5 sm:px-5">
        <div class="min-w-0 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.ignoreConcealed}
          </span>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.ignoreConcealedDesc}</p>
        </div>
        <Switch id="ignore-concealed" bind:checked={settings.ignoreConcealed} />
      </label>

      <label class="flex cursor-pointer items-center justify-between gap-4 px-4 py-3.5 sm:px-5">
        <div class="min-w-0 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.skipSecrets}
          </span>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.skipSecretsDesc}</p>
        </div>
        <Switch id="skip-secrets" bind:checked={settings.skipSecrets} />
      </label>

      {#if isMac || isWindows}
        <div class="space-y-3 px-4 py-3.5 sm:px-5">
          <div class="space-y-0.5">
            <label for="ignored-app" class="block text-sm font-medium leading-snug text-foreground">
              {t.ignoredApps}
            </label>
            <p class="text-xs leading-relaxed text-muted-foreground">{t.ignoredAppsDesc}</p>
          </div>

          <div class="flex flex-wrap gap-2">
            <Input
              id="ignored-app"
              bind:value={newIgnoredApp}
              placeholder={t.ignoredAppsPlaceholder}
              onkeydown={handleIgnoredAppKeydown}
              class="min-w-36 flex-1"
            />
            <Button
              variant="secondary"
              size="sm"
              onclick={() => addIgnoredApp()}
              class="shrink-0 gap-1 rounded-lg"
            >
              <Plus class="h-3.5 w-3.5" aria-hidden="true" />
              {t.addIgnoredApp}
            </Button>
            <Button variant="outline" size="sm" class="shrink-0 rounded-lg" onclick={chooseApp}>
              {labels.chooseApp}
            </Button>
          </div>

          {#if settings.ignoredApps.length > 0}
            <ul class="divide-y divide-border rounded-lg border border-border bg-muted/30">
              {#each settings.ignoredApps as app (app)}
                {@const icon = appIconStore.get(app)}
                <li class="flex items-center justify-between gap-2.5 px-3 py-2 text-sm">
                  {#if icon}
                    <img src={icon} alt="" class="h-4 w-4 shrink-0 rounded" />
                  {/if}
                  <span class="min-w-0 flex-1 truncate text-foreground">{app}</span>
                  <button
                    type="button"
                    aria-label={t.removeIgnoredApp + ' ' + app}
                    onclick={() => removeIgnoredApp(app)}
                    class="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-destructive/10 hover:text-destructive"
                  >
                    <X class="h-3.5 w-3.5" aria-hidden="true" />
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

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{labels.links}</h3>
    <Card class="divide-y divide-border">
      <label class="flex cursor-pointer items-center justify-between gap-4 px-4 py-3.5 sm:px-5">
        <div class="min-w-0 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.cleanTrackingLinks}
          </span>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.cleanTrackingLinksDesc}</p>
        </div>
        <Switch id="clean-tracking-links" bind:checked={settings.cleanTrackingLinks} />
      </label>

      {#if settings.cleanTrackingLinks}
        <div class="space-y-3 px-4 py-3.5 sm:px-5">
          <div class="space-y-0.5">
            <label
              for="excluded-domain"
              class="block text-sm font-medium leading-snug text-foreground"
            >
              {t.trackingExcludedDomains}
            </label>
            <p class="text-xs leading-relaxed text-muted-foreground">
              {t.trackingExcludedDomainsDesc}
            </p>
          </div>
          <div class="flex flex-wrap gap-2">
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
              class="min-w-36 flex-1"
            />
            <Button
              variant="secondary"
              size="sm"
              onclick={addExcludedDomain}
              class="shrink-0 gap-1 rounded-lg"
            >
              <Plus class="h-3.5 w-3.5" aria-hidden="true" />
              {t.addIgnoredApp}
            </Button>
          </div>
          {#if settings.trackingExcludedDomains.length > 0}
            <ul class="divide-y divide-border rounded-lg border border-border bg-muted/30">
              {#each settings.trackingExcludedDomains as domain (domain)}
                <li class="flex items-center justify-between gap-2.5 px-3 py-2 text-sm">
                  <span class="min-w-0 flex-1 truncate text-foreground">{domain}</span>
                  <button
                    type="button"
                    aria-label={i18n.format(t.removeExcludedDomain, { domain })}
                    onclick={() => removeExcludedDomain(domain)}
                    class="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-destructive/10 hover:text-destructive"
                  >
                    <X class="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {/if}
    </Card>
  </section>

  <section class="space-y-2">
    <h3 class="px-1 text-xs font-medium text-muted-foreground">{labels.capacity}</h3>
    <Card class="divide-y divide-border">
      <div class="flex items-start justify-between gap-4 px-4 py-3.5 sm:px-5">
        <div class="min-w-0 space-y-0.5">
          <label
            for="max-text-bytes"
            class="block text-sm font-medium leading-snug text-foreground"
          >
            {t.maxTextBytes}
          </label>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.maxTextBytesDesc}</p>
          {#if textSizeInvalid}
            <p id="text-size-error" class="pt-0.5 text-xs text-destructive">
              {i18n.format(t.textSizeRange, TEXT_SIZE_MB)}
            </p>
          {/if}
        </div>
        <NumberInput
          id="max-text-bytes"
          min={TEXT_SIZE_MB.min}
          max={TEXT_SIZE_MB.max}
          step="any"
          required
          value={maxTextMb}
          unit="MB"
          invalid={textSizeInvalid}
          describedBy={textSizeInvalid ? 'text-size-error' : undefined}
          class="w-28 shrink-0"
          oninput={() => (textSizeInvalid = false)}
          onchange={(event) => {
            textSizeInvalid = !event.currentTarget.validity.valid;
            if (textSizeInvalid) return;
            settings.maxTextBytes = Math.round(event.currentTarget.valueAsNumber * BYTES_PER_MB);
          }}
        />
      </div>

      <div class="flex items-start justify-between gap-4 px-4 py-3.5 sm:px-5">
        <div class="min-w-0 space-y-0.5">
          <label
            for="max-image-dimension"
            class="block text-sm font-medium leading-snug text-foreground"
          >
            {t.maxImageDimension}
          </label>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.maxImageDimensionDesc}</p>
          {#if imageSizeInvalid}
            <p id="image-size-error" class="pt-0.5 text-xs text-destructive">
              {i18n.format(t.imageSizeRange, IMAGE_DIMENSION)}
            </p>
          {/if}
        </div>
        <NumberInput
          id="max-image-dimension"
          min={0}
          max={IMAGE_DIMENSION.max}
          step={1}
          required
          value={settings.maxImageDimension}
          unit="px"
          invalid={imageSizeInvalid}
          describedBy={imageSizeInvalid ? 'image-size-error' : undefined}
          class="w-28 shrink-0"
          oninput={() => (imageSizeInvalid = false)}
          onchange={(event) => {
            const value = event.currentTarget.valueAsNumber;
            imageSizeInvalid =
              !Number.isInteger(value) ||
              (value !== 0 && (value < IMAGE_DIMENSION.min || value > IMAGE_DIMENSION.max));
            if (!imageSizeInvalid) settings.maxImageDimension = value;
          }}
        />
      </div>
    </Card>
  </section>
</div>
