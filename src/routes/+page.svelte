<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { themeStore } from '$lib/stores/theme.svelte';
  import { i18n } from '$lib/i18n';
  import { isWindows, isLinux } from '$lib/utils/platform';
  import Pocket from '$lib/components/Pocket.svelte';
  import QuickBar from '$lib/components/QuickBar.svelte';
  import SequencePanel from '$lib/components/SequencePanel.svelte';
  import AccessibilityGuide from '$lib/components/AccessibilityGuide.svelte';
  import ConfirmDialog from '$lib/components/ui/ConfirmDialog.svelte';
  import Tooltip from '$lib/components/ui/Tooltip.svelte';

  const windowLabel = getCurrentWindow().label;

  $effect(() => {
    document.documentElement.lang = i18n.locale;
  });

  $effect(() => {
    const theme = themeStore.current;
    const root = document.documentElement;
    const media = matchMedia('(prefers-color-scheme: dark)');

    const apply = () => {
      const isDark = theme === 'dark' || (theme === 'system' && media.matches);
      root.classList.remove('dark', 'light-pink');
      if (theme === 'light-pink') {
        root.classList.add('light-pink');
      } else if (isDark) {
        root.classList.add('dark');
      }
    };

    apply();

    if (theme === 'system') {
      media.addEventListener('change', apply);
      return () => media.removeEventListener('change', apply);
    }
  });
</script>

{#if windowLabel === 'sequence'}
  <SequencePanel />
{:else if windowLabel === 'pocket'}
  <Pocket />
{:else if windowLabel === 'accessibility'}
  <AccessibilityGuide />
{:else}
  <div class="contents" data-os={isWindows ? 'win' : isLinux ? 'linux' : 'mac'}>
    <ConfirmDialog />
    <QuickBar />
    <Tooltip />
  </div>
{/if}
