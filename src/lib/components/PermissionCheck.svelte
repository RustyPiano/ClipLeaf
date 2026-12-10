<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { i18n } from '$lib/i18n';
  import { isMac } from '$lib/utils/platform';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import Button from './ui/Button.svelte';
  import { AlertTriangle, RefreshCw, Settings } from 'lucide-svelte';

  const t = $derived(i18n.t);

  let isChecking = $state(true);
  let errorMessage = $state('');

  let hasAccessibility = $state(true);

  async function checkPermission() {
    isChecking = true;
    try {
      await invoke('check_clipboard_permission');
      errorMessage = '';
    } catch (e) {
      errorMessage = userError(e, 'clipboardAccessDesc');
    } finally {
      isChecking = false;
    }
  }

  async function checkAccessibility() {
    if (!isMac) return;
    try {
      hasAccessibility = await invoke<boolean>('check_accessibility_permission');
    } catch (error) {
      toastStore.add(userError(error), 'error');
    }
  }

  async function openAccessibilitySettings() {
    try {
      await invoke('open_accessibility_settings');
    } catch (e) {
      toastStore.add(userError(e), 'error');
    }
  }

  onMount(() => {
    checkPermission();
    checkAccessibility();

    const onFocus = () => {
      checkPermission();
      checkAccessibility();
    };
    window.addEventListener('focus', onFocus);

    let unlisten: (() => void) | undefined;
    if (isMac) {
      listen('accessibility-permission-required', () => {
        hasAccessibility = false;
      }).then((fn) => {
        unlisten = fn;
      });
    }

    return () => {
      window.removeEventListener('focus', onFocus);
      unlisten?.();
    };
  });
</script>

{#snippet notice(title: string, desc: string, hint: string, actions: Snippet)}
  <div class="mx-3 mt-3 rounded-lg border border-border bg-muted/40 px-3.5 py-3">
    <div class="flex items-start gap-3">
      <AlertTriangle class="mt-0.5 h-4 w-4 flex-none text-amber-500/90" />
      <div class="min-w-0 flex-1 text-[13px] leading-relaxed">
        <p>
          <span class="font-semibold text-foreground">{title}</span>
          <span class="text-muted-foreground"> · {desc}</span>
        </p>
        {#if hint}<p class="mt-0.5 text-muted-foreground">{hint}</p>{/if}
      </div>
      <div class="flex flex-none items-center gap-1.5">
        {@render actions()}
      </div>
    </div>
  </div>
{/snippet}

{#snippet clipboardActions()}
  <Button onclick={checkPermission} disabled={isChecking} variant="outline" size="sm">
    <RefreshCw class="mr-1.5 h-3.5 w-3.5 {isChecking ? 'animate-spin' : ''}" />
    {isChecking ? t.checking : t.recheck}
  </Button>
{/snippet}

{#snippet accessibilityActions()}
  <Button onclick={openAccessibilitySettings} size="sm">
    <Settings class="mr-1.5 h-3.5 w-3.5" />
    {t.openSettings}
  </Button>
{/snippet}

{#if errorMessage}
  {@render notice(t.clipboardAccessTitle, errorMessage, t.clipboardAccessHint, clipboardActions)}
{/if}

{#if !hasAccessibility}
  {@render notice(t.accessibilityTitle, t.accessibilityDesc, '', accessibilityActions)}
{/if}
