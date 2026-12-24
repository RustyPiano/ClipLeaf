<script lang="ts">
  import { tick } from 'svelte';
  import {
    ArrowLeft,
    Settings,
    Keyboard,
    ClipboardList,
    Database,
    Info,
    Laptop,
    Smartphone,
    Loader2,
  } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import { settingsText } from '$lib/i18n/settings';
  import type { SettingsTab } from '$lib/types';

  let {
    activeTab,
    tabLabels,
    filtered,
    saving,
    onBack,
    onSelect,
    query = $bindable(),
  }: {
    activeTab: SettingsTab;
    tabLabels: Record<SettingsTab, string>;
    filtered: SettingsTab[];
    saving: boolean;
    onBack: () => void;
    onSelect: (tab: SettingsTab) => void;
    query: string;
  } = $props();

  const t = $derived(i18n.t);
  const labels = $derived(settingsText[i18n.locale]);
  const icons = {
    general: Settings,
    shortcuts: Keyboard,
    clipboard: ClipboardList,
    storage: Database,
    phone: Smartphone,
    devices: Laptop,
    about: Info,
  };
  function gap(id: SettingsTab, index: number) {
    return index > 0 && !query && (id === 'phone' || id === 'about');
  }
  const offset = $derived.by(() => {
    let y = 0;
    for (const [index, tab] of filtered.entries()) {
      if (gap(tab, index)) y += 13;
      if (tab === activeTab) return y;
      y += 40;
    }
    return null;
  });

  let search: HTMLInputElement;
  let nav: HTMLElement;

  export function isSearching() {
    return document.activeElement === search;
  }

  export function focusSearch() {
    search.focus({ preventScroll: true });
  }

  async function handleKey(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229 || !filtered.length) return;
    if (event.key === 'Enter' && event.target === search) {
      event.preventDefault();
      nav.querySelector<HTMLButtonElement>('[aria-current]')?.focus();
      return;
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    event.preventDefault();
    const current = filtered.indexOf(activeTab);
    const next =
      (current + (event.key === 'ArrowDown' ? 1 : -1) + filtered.length) % filtered.length;
    onSelect(filtered[next]);
    await tick();
    const currentButton = nav?.querySelector<HTMLButtonElement>('[aria-current]');
    currentButton?.scrollIntoView({ block: 'nearest' });
    if (event.target !== search) currentButton?.focus({ preventScroll: true });
  }
</script>

<aside>
  <div class="search">
    <button
      type="button"
      class="back"
      aria-label={labels.back}
      title={labels.back + ' Esc'}
      onclick={onBack}
    >
      <ArrowLeft size={16} />
    </button>
    <input
      type="text"
      bind:this={search}
      value={query}
      placeholder={labels.search}
      aria-label={labels.search}
      aria-controls="settings-tabs"
      autocomplete="off"
      spellcheck="false"
      oninput={(event) => {
        if (!(event instanceof InputEvent && event.isComposing)) query = event.currentTarget.value;
      }}
      oncompositionend={(event) => (query = event.currentTarget.value)}
      onkeydown={handleKey}
    />
  </div>
  <div class="subject">{t.settings}</div>
  <nav id="settings-tabs" bind:this={nav} aria-label={t.settings}>
    {#if offset !== null}<div
        class="indicator"
        style:transform={`translateY(${offset}px)`}
        aria-hidden="true"
      ></div>{/if}
    {#each filtered as tab, i (tab)}
      {@const Icon = icons[tab]}
      <button
        type="button"
        aria-current={activeTab === tab ? 'page' : undefined}
        class="settings-no-press"
        class:gap={gap(tab, i)}
        onkeydown={handleKey}
        onclick={() => onSelect(tab)}
      >
        <Icon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="truncate">{tabLabels[tab]}</span>
      </button>
    {/each}
  </nav>
  <p
    class="mt-auto flex items-center gap-1.5 px-3 py-2 text-xs text-muted-foreground"
    role="status"
  >
    {#if saving}<Loader2 class="size-3 animate-spin" aria-hidden="true" />{t.saving}{/if}
  </p>
</aside>

<style>
  aside {
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    padding: 0 8px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 54px;
    flex: none;
    padding: 4px 0 0 10px;
  }
  .search input {
    min-width: 0;
    flex: 1;
    height: 100%;
    font-size: 16px;
    background: none;
    outline: none;
  }
  .search input:focus-visible {
    outline: none;
  }
  .search input::placeholder,
  .subject,
  .back {
    color: var(--muted-foreground);
  }
  .back {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    margin-left: -6px;
    border-radius: 8px;
  }
  .subject {
    display: flex;
    align-items: center;
    height: 34px;
    flex: none;
    padding: 0 10px;
    font-size: 13px;
  }
  nav {
    position: relative;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: none;
    padding: 4px 0 8px;
  }
  nav button {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    font-size: 14px;
    width: 100%;
  }
  button:hover:not([aria-current]) {
    background: var(--qb-hover);
    color: var(--foreground);
  }
  .indicator {
    position: absolute;
    overflow-anchor: none;
    left: 0;
    right: 0;
    top: 4px;
    height: 40px;
    border-radius: 10px;
    background: var(--qb-selection);
    pointer-events: none;
  }
  @media (max-width: 470px) {
    aside {
      display: grid;
      grid-template-columns: minmax(0, 1fr) auto;
      align-items: center;
    }
    nav {
      grid-column: 1 / -1;
      grid-row: 2;
    }
    p[role='status'] {
      grid-column: 2;
      grid-row: 1;
      margin: 0;
    }
    .indicator {
      display: none;
    }
    button[aria-current] {
      background: var(--qb-selection);
    }
  }
  button.gap {
    margin-top: 13px;
  }
  button.gap::before {
    content: '';
    position: absolute;
    left: 12px;
    right: 12px;
    top: -7px;
    border-top: 1px solid var(--border);
  }
  @media (max-width: 619px) {
    .search {
      padding-left: 2px;
      gap: 2px;
    }
    .search input {
      font-size: 13px;
    }
    nav button {
      gap: 6px;
      padding: 0 6px;
      font-size: 13px;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .indicator {
      transition: transform 120ms var(--qb-ease);
    }
  }
</style>
