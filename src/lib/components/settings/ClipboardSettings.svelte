<script lang="ts">
  import { onDestroy } from 'svelte';
  import { expand } from '$lib/motion';
  import Disclosure from '$lib/components/ui/Disclosure.svelte';
  import { quickbarLabels } from '$lib/i18n/quickbar';
  import { settingsText } from '$lib/i18n/settings';
  import { appIconStore } from '$lib/stores/app-icons.svelte';
  import { isMac, isWindows } from '$lib/utils/platform';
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
  import type { SettingsControls, StorageUsage } from '$lib/types';

  let {
    settings,
    save,
    highlight,
    apps,
    match,
  }: SettingsControls & { apps: string[]; match?: string } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);

  const retentionOptions = $derived([
    { value: 1, label: t.oneDay },
    { value: 7, label: i18n.format(t.retentionDays, { days: 7 }) },
    { value: 30, label: labels.month },
    { value: 365, label: labels.year },
    { value: 0, label: t.noExpiry },
  ]);

  let newIgnoredApp = $state('');
  let newExcludedDomain = $state('');
  let limitInput = $state<HTMLInputElement>();
  let limitInvalid = $state(false);
  const checks = new Map<'historyRetentionDays' | 'maxHistoryItems', AbortController>();
  onDestroy(() => checks.forEach((check) => check.abort()));
  let pausing = $state(false);
  let pauseSwitch = $derived(settings.capturePaused);
  let textSizeInvalid = $state(false);
  let imageSizeInvalid = $state(false);

  async function togglePause(paused: boolean) {
    pausing = true;
    try {
      await invoke('set_capture_paused', { paused });
    } catch (error) {
      pauseSwitch = settings.capturePaused;
      toastStore.add(userError(error), 'error');
    } finally {
      pausing = false;
    }
  }

  async function changeHistory(key: 'historyRetentionDays' | 'maxHistoryItems', value: number) {
    checks.get(key)?.abort();
    const retention = key === 'historyRetentionDays';
    if (!retention) {
      limitInvalid = !Number.isInteger(value) || value < 1 || value > 10000;
      if (limitInvalid) return;
    }
    const check = new AbortController();
    checks.set(key, check);
    const { signal } = check;
    try {
      if (value === settings[key]) return;
      let count = 0;
      if (
        retention &&
        value &&
        (!settings.historyRetentionDays || value < settings.historyRetentionDays)
      ) {
        count = await invoke<number>('count_expired_clips', { days: value });
      } else if (!retention && value < settings.maxHistoryItems) {
        const usage = await invoke<StorageUsage>('get_storage_usage');
        count = usage.total - usage.pinned - value;
      }
      if (signal.aborted) return;
      if (
        count > 0 &&
        !(await clipboardStore.confirmClear(
          retention ? t.retention : t.maxHistoryItems,
          i18n.format(t.confirmShrinkHistory, { count }),
          t.delete,
          signal
        ))
      )
        return;
      if (!signal.aborted) void save({ [key]: value });
    } catch (error) {
      if (!signal.aborted) toastStore.add(userError(error), 'error');
    } finally {
      if (!signal.aborted && !retention && limitInput)
        limitInput.value = String(settings.maxHistoryItems);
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
      void save({ ignoredApps: [...settings.ignoredApps, trimmed] });
    }
    newIgnoredApp = '';
  }

  function removeIgnoredApp(app: string) {
    void save({ ignoredApps: settings.ignoredApps.filter((existing: string) => existing !== app) });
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
      void save({ trackingExcludedDomains: [...settings.trackingExcludedDomains, trimmed] });
    }
    newExcludedDomain = '';
  }

  function removeExcludedDomain(domain: string) {
    void save({
      trackingExcludedDomains: settings.trackingExcludedDomains.filter(
        (existing: string) => existing !== domain
      ),
    });
  }

  const BYTES_PER_MB = 1_000_000;
  const TEXT_SIZE_MB = { min: 4096 / BYTES_PER_MB, max: 50 };
  const IMAGE_DIMENSION = { min: 512, max: 16384 };

  const maxTextMb = $derived(settings.maxTextBytes / BYTES_PER_MB);
</script>

<div class="settings-sections">
  <section>
    <div class="settings-rows divide-y divide-border">
      <label
        {@attach highlight(quickbarLabels[i18n.locale].pause)}
        class="flex items-center justify-between gap-3"
      >
        {quickbarLabels[i18n.locale].pause}
        <Switch
          id="pause-recording"
          bind:checked={pauseSwitch}
          disabled={pausing}
          onchange={(event) => togglePause(event.currentTarget.checked)}
        />
      </label>
      <div
        {@attach highlight(t.retention)}
        class="flex flex-wrap items-center justify-between gap-2.5"
      >
        <div class="flex w-full items-baseline justify-between gap-2">
          <span
            id="history-retention-label"
            class="text-sm font-medium leading-snug text-foreground"
          >
            {t.retention}
          </span>
          <span class="text-xs text-muted-foreground">
            {labels.historyLimit}
            {settings.maxHistoryItems}
          </span>
        </div>
        <SegmentedControl
          id="history-retention"
          labelledBy="history-retention-label"
          layout="responsive-grid"
          options={retentionOptions}
          value={settings.historyRetentionDays}
          onReselect={() => checks.get('historyRetentionDays')?.abort()}
          onSelect={(days) => void changeHistory('historyRetentionDays', days)}
        />
      </div>
    </div>
  </section>

  <section class="space-y-2">
    <h3 {@attach highlight(labels.privacy)} class="text-muted-foreground">{labels.privacy}</h3>
    <div class="settings-rows divide-y divide-border">
      <label
        {@attach highlight(t.ignoreConcealed)}
        class="flex cursor-pointer items-center justify-between gap-4"
      >
        <div class="min-w-0 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.ignoreConcealed}
          </span>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.ignoreConcealedDesc}</p>
        </div>
        <Switch
          id="ignore-concealed"
          bind:checked={() => settings.ignoreConcealed, (value) => save({ ignoreConcealed: value })}
        />
      </label>

      <label
        {@attach highlight(t.skipSecrets)}
        class="flex cursor-pointer items-center justify-between gap-4"
      >
        <div class="min-w-0 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.skipSecrets}
          </span>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.skipSecretsDesc}</p>
        </div>
        <Switch
          id="skip-secrets"
          bind:checked={() => settings.skipSecrets, (value) => save({ skipSecrets: value })}
        />
      </label>
    </div>
  </section>

  <section class="space-y-2">
    <h3 {@attach highlight(labels.links)} class="text-muted-foreground">{labels.links}</h3>
    <div class="settings-rows">
      <label
        {@attach highlight(t.cleanTrackingLinks)}
        class="flex cursor-pointer items-center justify-between gap-4"
      >
        <div class="min-w-0 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.cleanTrackingLinks}
          </span>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.cleanTrackingLinksDesc}</p>
        </div>
        <Switch
          id="clean-tracking-links"
          bind:checked={
            () => settings.cleanTrackingLinks, (value) => save({ cleanTrackingLinks: value })
          }
        />
      </label>

      {#if settings.cleanTrackingLinks || match === t.trackingExcludedDomains}
        <div
          transition:expand={{ animate: !match }}
          {@attach highlight(t.trackingExcludedDomains)}
          class="divided space-y-3"
        >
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
            <ul
              transition:expand
              class="divide-y divide-border rounded-lg border border-border bg-muted/30"
            >
              {#each settings.trackingExcludedDomains as domain (domain)}
                <li
                  transition:expand
                  class="flex items-center justify-between gap-2.5 px-3 py-2 text-sm"
                >
                  <span class="min-w-0 flex-1 truncate text-foreground">{domain}</span>
                  <button
                    type="button"
                    aria-label={i18n.format(t.removeExcludedDomain, { domain })}
                    onclick={() => removeExcludedDomain(domain)}
                    class="pressable flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-destructive/10 hover:text-destructive"
                  >
                    <X class="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {/if}
    </div>
  </section>

  <Disclosure label={labels.capacity} {highlight}>
    <div class="settings-rows divide-y divide-border">
      <div {@attach highlight(labels.historyLimit)} class="space-y-2.5">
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
            invalid={limitInvalid}
            describedBy={limitInvalid ? 'history-limit-error' : undefined}
            class="w-24 shrink-0"
            oninput={() => {
              checks.get('maxHistoryItems')?.abort();
              limitInvalid = false;
            }}
            onchange={(event) =>
              void changeHistory('maxHistoryItems', event.currentTarget.valueAsNumber)}
            onkeydown={(event) => {
              if (event.key === 'Enter' && !event.isComposing && event.keyCode !== 229) {
                event.preventDefault();
                event.currentTarget.blur();
              }
            }}
          />
        </div>
        {#if limitInvalid}
          <p transition:expand id="history-limit-error" class="text-right text-xs text-destructive">
            {labels.historyRange}
          </p>
        {/if}
        <div class="flex flex-wrap justify-end gap-1">
          {#each [100, 500, 1000, 5000, 10000] as limit (limit)}
            {@const active = settings.maxHistoryItems === limit}
            <button
              type="button"
              aria-pressed={active}
              class={[
                'rounded-md border px-2 py-0.5 text-xs font-medium tabular-nums transition-colors disabled:pointer-events-none disabled:opacity-45',
                active
                  ? 'border-border bg-accent text-foreground'
                  : 'border-transparent bg-muted/60 text-muted-foreground hover:bg-accent/70 hover:text-foreground',
              ]}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => void changeHistory('maxHistoryItems', limit)}
            >
              {limit}
            </button>
          {/each}
        </div>
      </div>

      <div {@attach highlight(t.maxTextBytes)} class="flex items-start justify-between gap-4">
        <div class="min-w-0 space-y-0.5">
          <label
            for="max-text-bytes"
            class="block text-sm font-medium leading-snug text-foreground"
          >
            {t.maxTextBytes}
          </label>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.maxTextBytesDesc}</p>
          {#if textSizeInvalid}
            <p transition:expand id="text-size-error" class="pt-0.5 text-xs text-destructive">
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
            void save({
              maxTextBytes: Math.round(event.currentTarget.valueAsNumber * BYTES_PER_MB),
            });
          }}
        />
      </div>

      <div {@attach highlight(t.maxImageDimension)} class="flex items-start justify-between gap-4">
        <div class="min-w-0 space-y-0.5">
          <label
            for="max-image-dimension"
            class="block text-sm font-medium leading-snug text-foreground"
          >
            {t.maxImageDimension}
          </label>
          <p class="text-xs leading-relaxed text-muted-foreground">{t.maxImageDimensionDesc}</p>
          {#if imageSizeInvalid}
            <p transition:expand id="image-size-error" class="pt-0.5 text-xs text-destructive">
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
            if (!imageSizeInvalid) void save({ maxImageDimension: value });
          }}
        />
      </div>
    </div>
  </Disclosure>

  {#if isMac || isWindows}
    <section class="space-y-3" {@attach highlight(t.ignoredApps)}>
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

      {#if apps.length}
        <h3 class="pt-2 text-xs font-medium text-muted-foreground">{labels.exclusionRules}</h3>
        <ul class="divide-y divide-border">
          {#each apps as app (app)}
            {@const icon = appIconStore.get(app)}
            <li transition:expand={{ animate: !match }} {@attach highlight(app)}>
              <label class="flex min-h-[54px] items-center gap-3">
                <span class="size-[26px] shrink-0">
                  {#if icon}<img src={icon} alt="" />{/if}
                </span>
                <span class="min-w-0 flex-1 truncate text-sm">{app}</span>
                <Switch
                  checked={settings.ignoredApps.includes(app)}
                  onchange={(event) =>
                    event.currentTarget.checked ? addIgnoredApp(app) : removeIgnoredApp(app)}
                />
              </label>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</div>
