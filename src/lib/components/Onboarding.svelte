<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { Check, Keyboard, MousePointerClick } from 'lucide-svelte';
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

<section
  class="absolute inset-0 z-40 flex flex-col overflow-y-auto rounded-xl bg-card text-card-foreground"
  aria-labelledby="onboarding-title"
>
  <div class="m-auto w-full max-w-md px-8 py-8">
    <h1 id="onboarding-title" class="text-lg font-semibold">{t.welcomeTitle}</h1>
    <p class="mt-1.5 text-sm text-muted-foreground">{t.welcomeIntro}</p>

    <ol class="mt-6 space-y-5">
      <li class="flex gap-3">
        <Keyboard class="mt-0.5 h-4 w-4 flex-none text-muted-foreground" />
        <div class="min-w-0 flex-1">
          <h2 class="text-sm font-medium">{t.openClipLeaf}</h2>
          {#if shortcutFailed}
            <div class="mt-2 flex flex-wrap items-center gap-2">
              <span role="alert" class="text-xs text-destructive">{labels.shortcutFailed}</span>
              <Button size="sm" variant="outline" onclick={onChangeShortcut}>
                {labels.changeShortcut}
              </Button>
            </div>
          {:else}
            <div class="mt-2 flex flex-wrap items-center gap-1.5">
              {#each shortcutKeys as key (key)}
                <kbd class="kbd-keycap">{key}</kbd>
              {/each}
            </div>
          {/if}
        </div>
      </li>

      {#if isMac}
        <li class="flex gap-3">
          <MousePointerClick class="mt-0.5 h-4 w-4 flex-none text-muted-foreground" />
          <div class="min-w-0 flex-1">
            <h2 class="text-sm font-medium">{t.autoPaste}</h2>
            {#if !hasAccessibility}
              <p class="mt-0.5 text-xs leading-relaxed text-muted-foreground">
                {t.welcomeAccessibilityDesc}
              </p>
            {/if}
          </div>
          <div class="flex-none self-center">
            {#if hasAccessibility}
              <span
                class="inline-flex items-center gap-1 text-xs text-muted-foreground"
                role="status"
              >
                <Check class="h-3.5 w-3.5" />{t.welcomeAccessibilityGranted}
              </span>
            {/if}
          </div>
        </li>
      {/if}
    </ol>
    <p class="mt-4 text-xs text-muted-foreground">{t.usageStats}</p>

    <Button
      id={ONBOARDING_START_ID}
      class="mt-7 w-full"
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
    {#if isMac && hasAccessibility !== null}
      <Button class="mt-1.5 w-full" variant="ghost" disabled={saving} onclick={() => finish(false)}>
        {labels.copyOnly}
      </Button>
    {/if}
  </div>
</section>

<style>
  .kbd-keycap {
    font-size: 0.875rem;
    padding: 0.3rem 0.5rem;
  }
</style>
