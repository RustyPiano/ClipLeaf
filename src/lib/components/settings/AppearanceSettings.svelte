<script lang="ts">
  import Card from '$lib/components/ui/Card.svelte';
  import SegmentedControl from '$lib/components/ui/SegmentedControl.svelte';
  import { themeStore } from '$lib/stores/theme.svelte';
  import { i18n, type Locale } from '$lib/i18n';
  import { Check } from 'lucide-svelte';
  import type { Settings } from '$lib/types';

  let {
    settings = $bindable(),
  }: {
    settings: Settings;
  } = $props();

  const t = $derived(i18n.t);

  let pointer: PointerEvent | undefined;

  const themes = [
    { value: 'light' as const, labelKey: 'themeLight' as const },
    { value: 'dark' as const, labelKey: 'themeDark' as const },
    { value: 'light-pink' as const, labelKey: 'themePink' as const },
    { value: 'system' as const, labelKey: 'themeSystem' as const },
  ];

  const languages: { value: Locale; label: string }[] = [
    { value: 'zh-CN', label: '简体中文' },
    { value: 'en', label: 'English' },
  ];
</script>

<div class="space-y-6">
  <h2 class="text-lg font-semibold tracking-[-0.015em]">{t.settingsAppearance}</h2>

  <Card class="divide-y divide-border">
    <div class="space-y-3 px-4 py-4 sm:px-5">
      <span class="block text-sm font-medium leading-snug text-foreground" id="theme-label">
        {t.themeMode}
      </span>
      <div
        class="grid grid-cols-2 gap-3 sm:grid-cols-4"
        role="radiogroup"
        aria-labelledby="theme-label"
      >
        {#each themes as theme (theme.value)}
          {@const selected = themeStore.current === theme.value}
          <label
            onpointerdown={(event) => (pointer = event)}
            class={[
              'group flex cursor-pointer flex-col gap-2 rounded-xl border p-2 transition-colors has-[:focus-visible]:outline-[1.5px] has-[:focus-visible]:outline-[var(--ring)] has-[:focus-visible]:outline-offset-2',
              selected
                ? 'border-primary bg-primary/[0.04]'
                : 'border-border bg-background/40 hover:border-foreground/20 hover:bg-accent/40',
            ]}
          >
            <input
              type="radio"
              name="theme"
              class="sr-only"
              aria-label={t[theme.labelKey]}
              checked={selected}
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
            <div
              class="relative h-14 w-full overflow-hidden rounded-lg border border-black/10 dark:border-white/10"
              aria-hidden="true"
            >
              {#if theme.value === 'light'}
                <div class="flex h-full flex-col bg-[#ffffff] p-2">
                  <div class="h-1.5 w-10 rounded-full bg-[#e4e4e7]"></div>
                  <div class="mt-2 space-y-1">
                    <div class="h-2.5 w-full rounded bg-[#eeeeef]"></div>
                    <div class="h-1.5 w-3/4 rounded-full bg-[#f0f0f2]"></div>
                  </div>
                  <div class="mt-auto ml-auto h-1.5 w-5 rounded-full bg-[#171717]"></div>
                </div>
              {:else if theme.value === 'dark'}
                <div class="flex h-full flex-col bg-[#19191b] p-2">
                  <div class="h-1.5 w-10 rounded-full bg-[#323238]"></div>
                  <div class="mt-2 space-y-1">
                    <div class="h-2.5 w-full rounded bg-[#28282d]"></div>
                    <div class="h-1.5 w-3/4 rounded-full bg-[#242429]"></div>
                  </div>
                  <div class="mt-auto ml-auto h-1.5 w-5 rounded-full bg-[#f4f4f5]"></div>
                </div>
              {:else if theme.value === 'light-pink'}
                <div class="flex h-full flex-col bg-[#fdfafb] p-2">
                  <div class="h-1.5 w-10 rounded-full bg-[#ebd9df]"></div>
                  <div class="mt-2 space-y-1">
                    <div class="h-2.5 w-full rounded bg-[#f3eaed]"></div>
                    <div class="h-1.5 w-3/4 rounded-full bg-[#f6eef1]"></div>
                  </div>
                  <div class="mt-auto ml-auto h-1.5 w-5 rounded-full bg-[#9f3c5c]"></div>
                </div>
              {:else}
                <div class="grid h-full grid-cols-2">
                  <div class="flex flex-col bg-[#ffffff] p-2 pr-1">
                    <div class="h-1.5 w-5 rounded-full bg-[#e4e4e7]"></div>
                    <div class="mt-2 h-2.5 w-full rounded-l bg-[#eeeeef]"></div>
                    <div class="mt-1 h-1.5 w-4/5 rounded-full bg-[#f0f0f2]"></div>
                  </div>
                  <div class="flex flex-col border-l border-black/10 bg-[#19191b] p-2 pl-1">
                    <div class="h-1.5 w-5 rounded-full bg-[#323238]"></div>
                    <div class="mt-2 h-2.5 w-full rounded-r bg-[#28282d]"></div>
                    <div class="mt-auto ml-auto h-1.5 w-4 rounded-full bg-[#f4f4f5]"></div>
                  </div>
                </div>
              {/if}
              {#if selected}
                <span
                  class="absolute top-1 right-1 flex h-4 w-4 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-xs"
                >
                  <Check class="settings-check-icon h-2.5 w-2.5" />
                </span>
              {/if}
            </div>
            <span
              class={[
                'text-center text-xs transition-colors',
                selected
                  ? 'font-medium text-foreground'
                  : 'text-muted-foreground group-hover:text-foreground',
              ]}
            >
              {t[theme.labelKey]}
            </span>
          </label>
        {/each}
      </div>
    </div>

    <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5 sm:px-5">
      <span class="text-sm font-medium leading-snug text-foreground" id="lang-label">
        {t.language}
      </span>
      <SegmentedControl
        labelledBy="lang-label"
        options={languages}
        value={settings.locale}
        onSelect={(locale) => (settings.locale = locale)}
      />
    </div>
  </Card>
</div>
