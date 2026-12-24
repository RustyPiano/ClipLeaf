<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import SegmentedControl from '$lib/components/ui/SegmentedControl.svelte';
  import { themeStore } from '$lib/stores/theme.svelte';
  import { i18n } from '$lib/i18n';
  import { settingsText } from '$lib/i18n/settings';
  import Button from '$lib/components/ui/Button.svelte';
  import Slider from '$lib/components/ui/Slider.svelte';
  import Switch from '$lib/components/ui/Switch.svelte';
  import { isMac, isLinux } from '$lib/utils/platform';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { userError } from '$lib/utils/user-error';
  import type { SettingsControls } from '$lib/types';

  let { settings, save, resetSettings }: SettingsControls & { resetSettings: () => void } =
    $props();
  const sliding = $state<Record<string, number>>({});
  const traySliders = [
    {
      id: 'tray-text-length',
      field: 'trayTextLength',
      labelKey: 'trayTextLength',
      min: 10,
      max: 200,
      step: 5,
    },
    {
      id: 'max-pinned',
      field: 'maxPinnedInTray',
      labelKey: 'maxPinnedInTray',
      min: 0,
      max: 50,
      step: 1,
    },
    {
      id: 'max-recent',
      field: 'maxRecentInTray',
      labelKey: 'maxRecentInTray',
      min: 0,
      max: 100,
      step: 1,
    },
  ] as const;

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);
  let pointer: PointerEvent | undefined;
  let hasAccess = $state<boolean | null>(null);

  const themes = [
    { value: 'system', labelKey: 'themeSystem' },
    { value: 'light', labelKey: 'themeLight' },
    { value: 'dark', labelKey: 'themeDark' },
    { value: 'light-pink', labelKey: 'themePink' },
  ] as const;

  const languages = $derived([
    { value: 'system', label: t.themeSystem },
    { value: 'zh-CN', label: '简体中文' },
    { value: 'en', label: 'English' },
  ] as const);

  const formats = $derived([
    { value: 'original', label: labels.preserve },
    { value: 'takePlain', label: labels.plain },
    { value: 'globalPlain', label: labels.alwaysPlain },
  ] as const);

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
</script>

<svelte:window onfocus={checkAccess} />

<div class="setting">
  <span id="on-select">{labels.onSelect}</span>
  <SegmentedControl
    labelledBy="on-select"
    options={[
      { value: 'paste', label: t.paste },
      { value: 'copy', label: t.copy },
    ]}
    value={settings.autoPaste ? 'paste' : 'copy'}
    onSelect={(mode) => save({ autoPaste: mode === 'paste' })}
  />
  {#if settings.autoPaste && hasAccess === false}
    <div role="status" class="flex w-full flex-wrap items-center justify-between gap-2 text-xs">
      <span class="text-muted-foreground">{labels.accessibilityRequired}</span>
      <button
        type="button"
        class="font-medium text-primary underline underline-offset-2"
        onclick={requestAccess}
      >
        {t.openSettings}
      </button>
    </div>
  {/if}
</div>
<div class="setting">
  <span id="paste-format-label">{labels.richContent}</span>
  <SegmentedControl
    labelledBy="paste-format-label"
    options={formats}
    value={settings.pasteFormat}
    onSelect={(value) => save({ pasteFormat: value })}
  />
  {#if settings.pasteFormat !== 'original'}
    <p class="w-full text-xs text-muted-foreground">
      {settings.pasteFormat === 'globalPlain'
        ? t.pasteFormatGlobalPlainDesc
        : t.pasteFormatTakePlainDesc}
    </p>
  {/if}
</div>
<div class="setting">
  <span id="theme-label">{labels.theme}</span>
  <div class="themes" role="radiogroup" aria-labelledby="theme-label">
    {#each themes as theme (theme.value)}
      <label onpointerdown={(event) => (pointer = event)}>
        <input
          type="radio"
          name="theme"
          class="sr-only"
          aria-label={t[theme.labelKey]}
          checked={themeStore.current === theme.value}
          onkeydown={() => (pointer = undefined)}
          onchange={(event) => {
            const rect = event.currentTarget.labels![0].getBoundingClientRect();
            themeStore.setTheme(
              theme.value,
              pointer?.clientX ?? rect.left + rect.width / 2,
              pointer?.clientY ?? rect.top + rect.height / 2
            );
            pointer = undefined;
          }}
        />
        {t[theme.labelKey]}
      </label>
    {/each}
  </div>
</div>
<div class="setting">
  <span id="lang-label">{t.language}</span>
  <SegmentedControl
    labelledBy="lang-label"
    options={languages}
    value={settings.followSystemLocale ? 'system' : settings.locale}
    onSelect={(locale) =>
      save(
        locale === 'system' ? { followSystemLocale: true } : { followSystemLocale: false, locale }
      )}
  />
</div>

<div class="settings-rows divide-y divide-border">
  <label class="flex cursor-pointer items-center justify-between gap-4">
    <span class="text-sm font-medium leading-snug text-foreground">{t.autostart}</span>
    <Switch
      id="enable-autostart"
      bind:checked={() => settings.enableAutostart, (value) => save({ enableAutostart: value })}
    />
  </label>
</div>

<details class="advanced">
  <summary>{t.settingsTray}</summary>
  <div class="settings-rows divide-y divide-border">
    {#if !isLinux}
      <label class="flex cursor-pointer items-center justify-between gap-4">
        <div class="min-w-0 space-y-0.5">
          <span class="block text-sm font-medium leading-snug text-foreground">
            {t.trayClickOpensQuickbar}
          </span>
          <p class="text-xs leading-snug text-muted-foreground">{t.trayClickOpensQuickbarDesc}</p>
        </div>
        <Switch
          id="tray-click-opens-quickbar"
          bind:checked={
            () => settings.trayClickOpensQuickbar,
            (value) => save({ trayClickOpensQuickbar: value })
          }
        />
      </label>
    {/if}
    <label class="flex cursor-pointer items-center justify-between gap-4">
      <span class="text-sm font-medium leading-snug text-foreground">
        {labels.trayLabelsOnly}
      </span>
      <Switch
        id="tray-labels-only"
        bind:checked={() => settings.trayLabelsOnly, (value) => save({ trayLabelsOnly: value })}
      />
    </label>
    <label class="flex cursor-pointer items-center justify-between gap-4">
      <span class="text-sm font-medium leading-snug text-foreground">
        {labels.hideTrayRecent}
      </span>
      <Switch
        id="hide-tray-recent"
        bind:checked={() => settings.hideTrayRecent, (value) => save({ hideTrayRecent: value })}
      />
    </label>
    {#each traySliders as slider (slider.id)}
      {#if !(slider.field === 'maxRecentInTray' && settings.hideTrayRecent)}
        <div class="space-y-2">
          <div class="flex items-center justify-between gap-3">
            <label for={slider.id} class="text-sm font-medium leading-snug text-foreground">
              {t[slider.labelKey]}
            </label>
            <span
              class="min-w-9 rounded-md bg-muted px-2 py-0.5 text-center text-xs font-medium tabular-nums text-foreground"
            >
              {sliding[slider.field] ?? settings[slider.field]}
            </span>
          </div>
          <Slider
            id={slider.id}
            min={slider.min}
            max={slider.max}
            step={slider.step}
            bind:value={
              () => sliding[slider.field] ?? settings[slider.field],
              (value) => (sliding[slider.field] = value)
            }
            onchange={(value) => {
              delete sliding[slider.field];
              void save({ [slider.field]: value });
            }}
          />
        </div>
      {/if}
    {/each}
  </div>
</details>

<div class="flex flex-wrap items-center justify-between gap-4">
  <div class="min-w-0 flex-1 space-y-0.5">
    <span class="block text-sm font-medium leading-snug text-foreground">{t.resetSettings}</span>
    <p class="text-xs leading-relaxed text-muted-foreground">{t.resetSettingsDesc}</p>
  </div>
  <Button
    variant="outline"
    size="sm"
    class="shrink-0 rounded-lg hover:border-destructive/40 hover:bg-destructive/8 hover:text-destructive"
    onclick={resetSettings}
  >
    {t.reset}
  </Button>
</div>

<style>
  .setting {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    min-height: 54px;
    padding: 8px 0;
    border-bottom: 1px solid var(--border);
  }
  .themes {
    display: flex;
    background: var(--settings-segment-track);
    padding: 2px;
    border-radius: 9px;
  }
  .themes label {
    position: relative;
    padding: 5px 10px;
    border-radius: 7px;
    color: var(--muted-foreground);
    font-weight: 500;
    font-size: 13px;
    line-height: 1.5;
    white-space: nowrap;
  }
  .themes label:has(:checked) {
    background: var(--settings-segment-active);
    color: var(--foreground);
    font-weight: 500;
    box-shadow: var(--settings-segment-shadow);
  }
  .themes label:has(:focus-visible) {
    outline: 1.5px solid var(--ring);
    outline-offset: 1px;
  }
  @media (max-width: 759px) {
    .themes label {
      font-size: 12px;
      padding: 5px 7px;
    }
  }
</style>
