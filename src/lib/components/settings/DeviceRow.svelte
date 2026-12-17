<script lang="ts">
  import { tick } from 'svelte';
  import { Ellipsis, Laptop, Monitor } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import { deviceText } from '$lib/i18n/devices';
  import { formatClipTime } from '$lib/utils/clip-items';
  import { getNow } from '$lib/utils/now.svelte';
  import { handleMenuKey } from '$lib/utils/menu-keyboard';
  import type { SyncDevice, SyncStatus } from '$lib/types';

  let {
    device,
    rename,
    remove,
  }: {
    device: SyncDevice | SyncStatus['device'];
    rename: () => void;
    remove: () => void;
  } = $props();

  const labels = $derived(deviceText[i18n.locale]);
  const remote = $derived('id' in device ? device : null);
  const title = $derived(i18n.format(labels.menu, { name: device.name }));
  let open = $state(false);
  let toggle: HTMLButtonElement;
  let menu = $state<HTMLDivElement>()!;

  function lastSeen(seconds: number | null) {
    if (seconds === null) return labels.offline;
    const time = formatClipTime(seconds * 1000, getNow(), i18n.locale, {
      justNow: i18n.t.justNow,
      minutesAgo: (n) => i18n.format(i18n.t.minutesAgo, { n }),
      yesterday: i18n.t.yesterday,
    });
    return i18n.format(labels.lastSeen, { time });
  }

  async function showMenu() {
    open = true;
    await tick();
    menu?.querySelector('button')?.focus();
  }

  function dismiss() {
    open = false;
    toggle.focus();
  }
</script>

<div class="flex items-center gap-3 p-4">
  {#if remote}
    <Monitor class="h-5 w-5 shrink-0 text-muted-foreground" />
  {:else}
    <Laptop class="h-5 w-5 shrink-0 text-muted-foreground" />
  {/if}
  <div class="min-w-0 flex-1 space-y-1">
    <p class="truncate text-sm font-medium" title={device.name}>{device.name}</p>
    <p class="flex items-center gap-1.5 text-xs text-muted-foreground">
      {#if !remote}
        {labels.thisComputer}
      {:else if remote.connected}
        <span class="h-1.5 w-1.5 rounded-full bg-emerald-600"></span>{labels.connected}
      {:else}
        {lastSeen(remote.lastSeen)}
      {/if}
    </p>
  </div>
  <div class="relative">
    <button
      bind:this={toggle}
      type="button"
      aria-label={title}
      aria-haspopup="menu"
      aria-expanded={open}
      class="flex h-8 w-8 items-center justify-center rounded-md text-muted-foreground hover:bg-accent"
      onmousedown={(event) => event.preventDefault()}
      onclick={() => (open ? dismiss() : showMenu())}
    >
      <Ellipsis class="h-4 w-4" />
    </button>
    {#if open}
      <div
        bind:this={menu}
        role="menu"
        aria-label={title}
        tabindex="-1"
        class="absolute right-0 top-full z-10 min-w-28 rounded-lg border border-border bg-card p-1 text-sm shadow-lg"
        onkeydown={(event) => handleMenuKey(event, menu, dismiss)}
        onfocusout={(event) => {
          if (!menu.contains(event.relatedTarget as Node | null)) open = false;
        }}
      >
        <button
          type="button"
          role="menuitem"
          class="block w-full rounded-md px-3 py-1.5 text-left hover:bg-accent focus:bg-accent"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => {
            dismiss();
            rename();
          }}
        >
          {labels.rename}
        </button>
        <button
          type="button"
          role="menuitem"
          class="block w-full rounded-md px-3 py-1.5 text-left text-destructive hover:bg-accent focus:bg-accent"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => {
            dismiss();
            remove();
          }}
        >
          {remote ? labels.remove : labels.leave}
        </button>
      </div>
    {/if}
  </div>
</div>
