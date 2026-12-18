<script lang="ts">
  import {
    Settings as SettingsIcon,
    ClipboardList,
    Database,
    Info,
    Palette,
    Laptop,
    Loader2,
  } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import type { SettingsTab } from '$lib/types';

  let {
    activeTab = $bindable(),
    saving,
  }: {
    activeTab: SettingsTab;
    saving: boolean;
  } = $props();

  const t = $derived(i18n.t);

  const tabConfig = [
    { id: 'general', labelKey: 'settingsGeneral', icon: SettingsIcon },
    { id: 'appearance', labelKey: 'settingsAppearance', icon: Palette },
    { id: 'clipboard', labelKey: 'settingsClipboard', icon: ClipboardList },
    { id: 'devices', labelKey: 'settingsDevices', icon: Laptop },
    { id: 'storage', labelKey: 'settingsStorage', icon: Database },
    { id: 'about', labelKey: 'settingsAbout', icon: Info },
  ] as const;
</script>

<aside
  class="flex w-40 sm:w-44 md:w-52 flex-none flex-col border-r border-border bg-[var(--settings-sidebar)] px-2.5 py-4 sm:px-3 sm:py-5"
>
  <nav class="space-y-0.5">
    {#each tabConfig as tab (tab.id)}
      <button
        type="button"
        aria-current={activeTab === tab.id ? 'page' : undefined}
        class={[
          'settings-no-press flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-[13px] transition-colors',
          activeTab === tab.id
            ? 'bg-accent font-medium text-foreground'
            : 'text-muted-foreground hover:bg-foreground/[0.04] hover:text-foreground',
        ]}
        onclick={() => (activeTab = tab.id)}
      >
        <tab.icon class="h-4 w-4 shrink-0" aria-hidden="true" />
        <span class="truncate">{t[tab.labelKey]}</span>
      </button>
    {/each}
  </nav>
  <p
    class="mt-auto flex items-center gap-1.5 px-2.5 pt-3 text-[11px] leading-snug text-muted-foreground/85"
    role="status"
  >
    {#if saving}
      <Loader2 class="h-3 w-3 shrink-0 animate-spin" aria-hidden="true" />
      <span>{t.saving}</span>
    {:else}
      <span>{t.settingsAutoSaved}</span>
    {/if}
  </p>
</aside>
