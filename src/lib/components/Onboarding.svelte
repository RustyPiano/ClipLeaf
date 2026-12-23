<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { onMount, tick } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { Check, ArrowDownLeft } from 'lucide-svelte';
  import { settingsText } from '$lib/i18n/settings';
  import { clipImageUrl } from '$lib/utils/clip-image';
  import picture from '../../assets/practice.jpg';
  import type { ClipItem } from '$lib/types';
  import Button from './ui/Button.svelte';
  import { i18n } from '$lib/i18n';
  import { guide } from '$lib/i18n/guide';
  import { isMac } from '$lib/utils/platform';
  import { formatShortcut } from '$lib/utils/shortcut';
  import { ONBOARDING_START_ID } from '$lib/constants';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';

  let {
    onDone,
    shortcutFailed,
    onChangeShortcut,
  }: {
    onDone: () => void;
    shortcutFailed: boolean;
    onChangeShortcut: () => void;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(guide[i18n.locale]);
  const shortcutKeys = $derived(formatShortcut(clipboardStore.globalShortcut));

  let hasAccessibility = $state<boolean | null>(isMac ? null : true);
  let saving = $state(false);
  type Sample = 'address' | 'link' | 'image';
  const examples = ['address', 'link', 'image'] as const;
  const practice = $derived(settingsText[i18n.locale]);
  const items = $derived(
    clipboardStore.recentItems
      .filter((item) => item.sourceApp === 'ClipLeaf' && item.contentType !== 'files')
      .slice(0, 3)
  );
  let copied = $state<Sample>();
  let choosing = $state(false);
  let pasted = $state.raw<ClipItem>();
  let first: HTMLButtonElement;

  async function copy(sample: Sample) {
    saving = true;
    try {
      await invoke('copy_example', { sample });
      choosing = false;
      pasted = undefined;
      copied = sample;
    } catch (error) {
      toastStore.add(userError(error, 'copyFailed'), 'error');
    } finally {
      saving = false;
    }
  }

  async function showRecent() {
    if (!copied || saving) return;
    choosing = true;
    await tick();
    first?.focus();
  }

  async function paste(item: ClipItem) {
    saving = true;
    try {
      await invoke('copy_to_system_clipboard', { clipId: item.id, action: 'copy' });
      pasted = item;
      choosing = false;
      copied = undefined;
    } catch (error) {
      toastStore.add(userError(error, 'copyFailed'), 'error');
    } finally {
      saving = false;
    }
  }

  onMount(() => {
    const subscription = listen('onboarding-open', showRecent);
    return () => void subscription.then((stop) => stop());
  });

  async function checkAccessibility() {
    if (!isMac) return;
    try {
      hasAccessibility = await invoke<boolean>('check_accessibility_permission');
    } catch (error) {
      hasAccessibility = false;
      toastStore.add(userError(error), 'error');
    }
  }

  async function start() {
    if (hasAccessibility === null) return;
    if (hasAccessibility) return finish(true);
    try {
      await invoke('open_accessibility_settings');
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async function finish(autoPaste: boolean) {
    if (saving) return;
    saving = true;
    await clipboardStore.completeOnboarding(autoPaste);
    saving = false;
    if (clipboardStore.onboardingCompleted) onDone();
  }

  function focusOnMount(node: HTMLElement) {
    node.focus();
    void checkAccessibility();
    invoke('show_quickbar').catch((error) => toastStore.add(userError(error), 'error'));
  }
</script>

<svelte:window onfocus={checkAccessibility} />

<section aria-labelledby="onboarding-title" class="welcome">
  <div class="practice">
    <h1 id="onboarding-title">{practice.practice}</h1>
    <p class="step" role="status">
      {#if choosing}
        {practice.chooseRecent}
      {:else if copied}
        {#if !shortcutFailed}
          {#each shortcutKeys as key (key)}<kbd class="kbd-keycap">{key}</kbd>{/each}
        {/if}
        <button type="button" class="open" onclick={showRecent}>{practice.openRecent}</button>
      {:else if pasted}
        <Check class="inline size-4" />{practice.pasted}
      {:else}
        {practice.choose}
      {/if}
    </p>

    <div class="samples">
      {#each examples as sample (sample)}
        <button type="button" disabled={saving} onclick={() => copy(sample)}>
          {#if sample === 'image'}
            <img src={picture} alt={t.image} />
          {:else}
            <span>{sample === 'link' ? 'developer.apple.com' : practice.sampleText}</span>
          {/if}
          {#if copied === sample}<b>{t.copied}</b>{/if}
        </button>
      {/each}
    </div>

    <div class="paper" class:filled={!!pasted} aria-live="polite">
      {#if choosing}
        <div class="recent">
          {#each items as item, index (item.id)}
            <button
              type="button"
              disabled={saving}
              onclick={() => paste(item)}
              {@attach (node) => {
                if (index === 0) first = node;
              }}
            >
              {#if item.contentType === 'image' && item.imageVersion}
                <img src={clipImageUrl('thumb', item.id, item.imageVersion)} alt={t.image} />
              {:else}<span class="truncate">{item.content}</span>{/if}
              <ArrowDownLeft class="ml-auto size-4 shrink-0" />
            </button>
          {/each}
        </div>
      {:else if pasted}
        {#if pasted.contentType === 'image' && pasted.imageVersion}
          <img src={clipImageUrl('thumb', pasted.id, pasted.imageVersion)} alt={t.image} />
        {:else}
          {pasted.content}
        {/if}
      {:else}
        {practice.pasteHere}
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
      {#if isMac && hasAccessibility !== null}
        {#if !hasAccessibility}
          <span class="min-w-40 flex-1 text-xs text-muted-foreground">
            {t.welcomeAccessibilityDesc}
          </span>
        {/if}
        <Button variant="ghost" disabled={saving} onclick={() => finish(false)}>
          {labels.copyOnly}
        </Button>
      {/if}
      <Button
        id={ONBOARDING_START_ID}
        class="rounded-[9px]"
        onclick={start}
        disabled={saving}
        aria-disabled={hasAccessibility === null || saving}
        {@attach focusOnMount}
      >
        {hasAccessibility === null
          ? t.checking
          : hasAccessibility
            ? t.getStarted
            : labels.enablePaste}
      </Button>
    </div>
  </div>
</section>

<style>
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
  .recent {
    background: var(--qb-preview-surface);
    border-radius: 11px;
    padding: 5px;
  }
  .recent button {
    display: flex;
    width: 100%;
    align-items: center;
    gap: 12px;
    min-height: 44px;
    padding: 5px 10px;
    border-radius: 8px;
    color: var(--foreground);
  }
  .recent button:hover,
  .recent button:focus-visible {
    background: var(--qb-selection);
  }
  .recent img {
    max-height: 36px;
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
        translate 160ms var(--qb-ease),
        box-shadow 160ms;
    }
    .samples button:hover {
      translate: 0 -2px;
      box-shadow:
        0 8px 22px rgb(0 0 0/0.12),
        0 0 0 0.5px var(--border);
    }
    .samples b,
    .recent,
    .paper.filled {
      animation: enter 180ms var(--qb-ease);
    }
    @keyframes enter {
      from {
        opacity: 0.2;
        scale: 0.96;
      }
    }
  }
</style>
