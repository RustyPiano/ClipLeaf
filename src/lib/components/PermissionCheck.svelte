<script lang="ts" module>
  import { invoke } from '@tauri-apps/api/core';
  import { SEARCH_INPUT_ID } from '$lib/constants';
  import { i18n } from '$lib/i18n';
  import { guide } from '$lib/i18n/guide';
  import { isMac } from '$lib/utils/platform';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import type { AccessLevel, PermissionPane } from '$lib/types';

  export const accessibility = $state<{ level: AccessLevel | null; pane: PermissionPane }>({
    level: isMac ? null : 'full',
    pane: 'accessibility',
  });

  export function permissionText(template: string) {
    return i18n.format(template, { permission: i18n.t[accessibility.pane] });
  }

  export async function openAccessibilitySettings() {
    try {
      await invoke('open_accessibility_settings');
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }
</script>

<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { RequestSequencer } from '$lib/utils/request-sequencer';
  import { expand } from '$lib/motion';
  import Button from './ui/Button.svelte';
  import SwapLabel from './ui/SwapLabel.svelte';
  import { AlertTriangle, RefreshCw } from 'lucide-svelte';

  const t = $derived(i18n.t);

  const checks = new RequestSequencer();
  let isChecking = $state(true);
  let errorMessage = $state('');

  async function checkPermission() {
    const request = checks.next();
    isChecking = true;
    try {
      await invoke('check_clipboard_permission');
      if (checks.isCurrent(request)) errorMessage = '';
    } catch (e) {
      if (checks.isCurrent(request)) errorMessage = userError(e, 'clipboardAccessDesc');
    } finally {
      if (checks.isCurrent(request)) isChecking = false;
    }
  }

  async function useCopyOnly() {
    await clipboardStore.completeOnboarding(false);
    if (!clipboardStore.autoPaste) {
      document.getElementById(SEARCH_INPUT_ID)?.focus({ preventScroll: true });
    }
  }

  onMount(() => void checkPermission());
</script>

<svelte:window onfocus={checkPermission} />

{#snippet notice(title: string, desc: string, hint: string, actions: Snippet)}
  <div out:expand class="mx-3 mt-3 rounded-lg border border-border bg-muted/40 px-3.5 py-3">
    <div class="flex flex-wrap items-center gap-3">
      <AlertTriangle class="mt-0.5 h-4 w-4 flex-none text-amber-500/90" />
      <div class="min-w-44 flex-1 text-[13px] leading-relaxed">
        <p>
          <span class="font-semibold text-foreground">{title}</span>
          <span class="text-muted-foreground"> · {desc}</span>
        </p>
        {#if hint}<p class="mt-0.5 text-muted-foreground">{hint}</p>{/if}
      </div>
      <div class="ml-auto flex flex-wrap items-center gap-1.5">
        {@render actions()}
      </div>
    </div>
  </div>
{/snippet}

{#snippet clipboardActions()}
  <Button onclick={checkPermission} disabled={isChecking} variant="outline" size="sm">
    <RefreshCw class="mr-1.5 h-3.5 w-3.5 {isChecking ? 'animate-spin' : ''}" />
    <SwapLabel value={isChecking} reserve={[t.checking, t.recheck]}>
      {isChecking ? t.checking : t.recheck}
    </SwapLabel>
  </Button>
{/snippet}

{#snippet accessibilityActions()}
  <Button variant="ghost" size="sm" onclick={useCopyOnly}>
    {guide[i18n.locale].copyOnly}
  </Button>
  <Button onclick={openAccessibilitySettings} size="sm">
    {accessibility.level === 'partial' ? t.openSettings : t.grantAccess}
  </Button>
{/snippet}

{#if errorMessage}
  {@render notice(t.clipboardAccessTitle, errorMessage, t.clipboardAccessHint, clipboardActions)}
{/if}

{#if clipboardStore.autoPaste && accessibility.level && accessibility.level !== 'full'}
  {@render notice(
    t.accessibilityTitle,
    accessibility.level === 'partial'
      ? t.accessibilityPartial
      : permissionText(t.accessibilityDesc),
    '',
    accessibilityActions
  )}
{/if}
