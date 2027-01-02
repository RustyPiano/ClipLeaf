<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { Check } from 'lucide-svelte';
  import { settingsText } from '$lib/i18n/settings';
  import { clipImageUrl } from '$lib/utils/clip-image';
  import picture from '../../assets/practice.jpg';
  import { practice } from '$lib/stores/practice.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import {
    accessibility,
    openAccessibilitySettings,
    permissionText,
  } from './PermissionCheck.svelte';
  import Button from './ui/Button.svelte';
  import Checkbox from './ui/Checkbox.svelte';
  import { i18n } from '$lib/i18n';
  import { guide } from '$lib/i18n/guide';
  import { isMac } from '$lib/utils/platform';
  import { formatShortcut } from '$lib/utils/shortcut';
  import { ONBOARDING_START_ID } from '$lib/constants';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';

  let {
    shortcutFailed,
    onChangeShortcut,
  }: {
    shortcutFailed: boolean;
    onChangeShortcut: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(guide[i18n.locale]);
  const shortcutKeys = $derived(formatShortcut(clipboardStore.globalShortcut));

  let saving = $state(false);
  let enableAutostart = $state(true);
  type Sample = 'address' | 'link' | 'image';
  const examples = ['address', 'link', 'image'] as const;
  const text = $derived(settingsText[i18n.locale]);
  let copied = $state<Sample>();
  const pasted = $derived(practice.result);

  async function copy(sample: Sample) {
    saving = true;
    try {
      await invoke('copy_example', { sample });
      practice.result = null;
      copied = sample;
    } catch (error) {
      toastStore.add(userError(error, 'copyFailed'), 'error');
    } finally {
      saving = false;
    }
  }

  async function showRecent() {
    if (practice.open) return practice.close();
    if (saving) return;
    selectionStore.panel = 'recent';
    selectionStore.clearSelection();
    practice.open = true;
    const ready = clipboardStore.clearSearch({ resetFilter: true, reload: false });
    const revision = selectionStore.beginUse();
    await ready;
    if (selectionStore.isCurrentUse(revision))
      selectionStore.setSelectedIndex(0, clipboardStore.recentItems);
  }

  onMount(() => {
    invoke('show_quickbar').catch((error) => toastStore.add(userError(error), 'error'));
    const subscription = listen('onboarding-open', showRecent);
    return () => {
      practice.result = null;
      practice.close();
      void subscription.then((stop) => stop());
    };
  });

  async function finish(autoPaste: boolean) {
    if (saving) return;
    saving = true;
    await clipboardStore.completeOnboarding(autoPaste, enableAutostart);
    saving = false;
  }
</script>

<section aria-labelledby="onboarding-title" class="welcome" hidden={practice.open}>
  <div class="practice">
    <h1 id="onboarding-title">{text.practice}</h1>
    <p class="step" role="status">
      {#if pasted}
        <Check class="inline size-4" />{text.pasted}
      {:else if copied}
        {#if !shortcutFailed}
          {#each shortcutKeys as key (key)}<kbd class="kbd-keycap">{key}</kbd>{/each}
        {/if}
        <button type="button" class="open" onclick={showRecent}>{text.openRecent}</button>
      {:else}
        {text.choose}
      {/if}
    </p>

    <div class="samples">
      {#each examples as sample (sample)}
        <button type="button" disabled={saving} onclick={() => copy(sample)}>
          {#if sample === 'image'}
            <img src={picture} alt={t.image} />
          {:else}
            <span>{sample === 'link' ? 'developer.apple.com' : text.sampleText}</span>
          {/if}
          {#if !pasted && copied === sample}<b>{t.copied}</b>{/if}
        </button>
      {/each}
    </div>

    <div class="paper" class:filled={!!pasted} aria-live="polite">
      {#if pasted}
        {#if pasted.imageVersion}
          <img src={clipImageUrl('thumb', pasted.id, pasted.imageVersion)} alt={t.image} />
        {:else}
          {pasted.content}
        {/if}
      {:else}
        {text.pasteHere}
      {/if}
    </div>

    {#if shortcutFailed}
      <div class="flex items-center gap-2 text-xs">
        <span role="alert" class="text-destructive">{labels.shortcutFailed}</span>
        <Button size="sm" variant="outline" onclick={onChangeShortcut}>
          {labels.changeShortcut}
        </Button>
      </div>
    {/if}

    <div class="flex w-full flex-wrap items-center justify-end gap-3">
      <label class="mr-auto flex cursor-pointer items-center gap-2 text-sm">
        <Checkbox bind:checked={enableAutostart} disabled={saving} />
        {t.autostart}
      </label>
      {#if isMac && accessibility.level !== null}
        {#if accessibility.level !== 'full'}
          <span class="min-w-40 flex-1 text-xs text-muted-foreground">
            {accessibility.level === 'partial'
              ? t.accessibilityPartial
              : permissionText(t.welcomeAccessibilityDesc)}
          </span>
        {/if}
        <Button variant="ghost" disabled={saving} onclick={() => finish(false)}>
          {labels.copyOnly}
        </Button>
      {/if}
      <Button
        id={ONBOARDING_START_ID}
        class="rounded-[9px]"
        onclick={() => {
          if (accessibility.level !== null)
            void (accessibility.level !== 'missing' ? finish(true) : openAccessibilitySettings());
        }}
        disabled={saving}
        aria-disabled={accessibility.level === null || saving}
      >
        {accessibility.level === null
          ? t.checking
          : accessibility.level !== 'missing'
            ? t.getStarted
            : labels.enablePaste}
      </Button>
    </div>
  </div>
</section>

<style>
  .welcome[hidden] {
    display: none;
  }
  .welcome {
    position: absolute;
    inset: 0;
    z-index: 40;
    display: flex;
    overflow-y: auto;
    overscroll-behavior: contain;
    background: var(--qb-surface);
    padding: clamp(20px, 6vh, 48px) 20px;
  }
  .practice {
    width: min(680px, 100%);
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: auto;
  }
  h1 {
    text-align: center;
    font-size: clamp(26px, 4vw, 38px);
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.25;
    text-wrap: balance;
  }
  .step {
    font-size: 16px;
    color: var(--muted-foreground);
    text-align: center;
    margin-bottom: 14px;
  }
  .step kbd {
    background: var(--qb-preview-surface);
    font-size: 14px;
    padding: 4px 8px;
    margin-right: 4px;
  }
  .open:hover {
    text-decoration: underline;
    text-underline-offset: 4px;
  }
  .samples {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 14px;
  }
  .samples button {
    position: relative;
    display: flex;
    height: 112px;
    padding: 16px;
    border-radius: 14px;
    background: var(--qb-preview-surface);
    text-align: left;
    font-size: 14px;
    overflow: hidden;
    box-shadow:
      0 1px 2px rgb(0 0 0/0.06),
      0 0 0 0.5px var(--border);
    overflow-wrap: anywhere;
  }
  .samples img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: left top;
  }
  .samples b {
    position: absolute;
    right: 10px;
    bottom: 10px;
    padding: 3px 10px;
    border-radius: 99px;
    background: var(--foreground);
    color: var(--qb-surface);
    font-size: 12px;
    font-weight: 500;
  }
  .paper {
    min-height: 130px;
    margin: 6px 0 10px;
    border-radius: 14px;
    padding: 16px;
    border: 1.5px dashed color-mix(in srgb, var(--foreground) 25%, transparent);
    color: var(--muted-foreground);
    font-size: 15px;
  }
  .paper.filled {
    border-color: transparent;
    background: var(--qb-preview-surface);
    color: var(--foreground);
    user-select: text;
  }
  .paper > img {
    height: 98px;
    max-width: 100%;
    border-radius: 6px;
    object-fit: contain;
  }
  @media (max-width: 620px) {
    .samples {
      gap: 8px;
    }
    .samples button {
      padding: 10px;
      font-size: 12px;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .samples button {
      transition:
        translate var(--motion-base) var(--qb-ease),
        box-shadow var(--motion-base);
    }
    .samples button:hover {
      translate: 0 -2px;
      box-shadow:
        0 8px 22px rgb(0 0 0/0.12),
        0 0 0 0.5px var(--border);
    }
    .samples b,
    .paper.filled {
      animation: enter var(--motion-slow) var(--qb-ease);
    }
    @keyframes enter {
      from {
        opacity: 0.2;
        scale: 0.96;
      }
    }
  }
</style>
