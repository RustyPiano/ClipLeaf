<script lang="ts">
  import { tick } from 'svelte';
  import { pop } from '$lib/motion';
  import { Ellipsis, Laptop, LogOut, Monitor, Pencil, Trash2 } from 'lucide-svelte';
  import { i18n } from '$lib/i18n';
  import { deviceText } from '$lib/i18n/devices';
  import { formatClipTime } from '$lib/utils/clip-items';
  import { getNow } from '$lib/utils/now.svelte';
  import { handleMenuKey } from '$lib/utils/menu-keyboard';
  import type { SyncDevice, SyncStatus } from '$lib/types';

  let {
    device,
    number,
    rename,
    remove,
  }: {
    device: SyncDevice | SyncStatus['device'];
    number: string;
    rename: () => void;
    remove: () => void;
  } = $props();

  const labels = $derived(deviceText[i18n.locale]);
  const remote = $derived('connected' in device ? device : null);
  const title = $derived(i18n.format(labels.menu, { name: device.name + number }));
  const stale = $derived(
    remote !== null &&
      !remote.connected &&
      remote.lastSeen !== null &&
      remote.lastSeen < getNow() / 1000 - 2592000
  );
  let open = $state(false);
  let openUpward = $state(false);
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

  async function showMenu(focusLast = false) {
    const rect = toggle.getBoundingClientRect();
    openUpward = window.innerHeight - rect.bottom < 108 && rect.top > 108;
    open = true;
    await tick();
    const items = menu?.querySelectorAll<HTMLButtonElement>('[role=menuitem]');
    if (!items?.length) return;
    (focusLast ? items[items.length - 1] : items[0]).focus();
  }

  function dismiss() {
    open = false;
    toggle.focus();
  }
</script>

<div class="flex items-center gap-3.5">
  {#if remote}
    <Monitor class="h-5 w-5 shrink-0 text-muted-foreground" strokeWidth={1.75} aria-hidden="true" />
  {:else}
    <Laptop class="h-5 w-5 shrink-0 text-muted-foreground" strokeWidth={1.75} aria-hidden="true" />
  {/if}
  <div class="min-w-0 flex-1 space-y-0.5">
    <p
      class="truncate text-sm font-medium leading-snug text-foreground"
      data-tip={device.name}
      data-tip-clipped
    >
      {device.name}
    </p>
    <p class="flex items-center gap-1.5 text-xs leading-snug text-muted-foreground">
      {#if !remote}
        <span class="truncate">{labels.thisComputer}</span>
      {:else if remote.connected}
        <span
          class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--success-accent)]"
          aria-hidden="true"
        ></span>
        <span class="truncate">{labels.connected}</span>
      {:else}
        <span class="truncate">{lastSeen(remote.lastSeen)}</span>
      {/if}
      {#if number}
        <span class="shrink-0">{number}</span>
      {/if}
    </p>
    {#if stale}
      <p class="text-xs leading-snug text-muted-foreground">{labels.stale}</p>
    {/if}
  </div>
  <div class="relative shrink-0">
    <button
      bind:this={toggle}
      type="button"
      aria-label={title}
      aria-haspopup="menu"
      aria-expanded={open}
      class={[
        'pressable flex h-8 w-8 items-center justify-center rounded-lg transition-colors',
        open
          ? 'bg-accent text-foreground'
          : 'text-muted-foreground hover:bg-accent hover:text-foreground',
      ]}
      onmousedown={(event) => event.preventDefault()}
      onkeydown={(event) => {
        if (!open && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
          event.preventDefault();
          void showMenu(event.key === 'ArrowUp');
        }
      }}
      onclick={() => (open ? dismiss() : void showMenu())}
    >
      <Ellipsis class="h-4 w-4" aria-hidden="true" />
    </button>
    {#if open}
      <div
        bind:this={menu}
        transition:pop={{ distance: openUpward ? 4 : -4 }}
        role="menu"
        aria-label={title}
        tabindex="-1"
        class={[
          'inert:pointer-events-none absolute right-0 z-20 min-w-32 whitespace-nowrap rounded-xl border border-border bg-card p-1 text-sm text-card-foreground shadow-lg',
          openUpward ? 'bottom-full mb-1 origin-bottom-right' : 'top-full mt-1 origin-top-right',
        ]}
        onkeydown={(event) => handleMenuKey(event, menu, dismiss)}
        onfocusout={(event) => {
          if (!menu.contains(event.relatedTarget as Node | null)) open = false;
        }}
      >
        <button
          type="button"
          role="menuitem"
          class="flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-foreground transition-colors hover:bg-accent focus:bg-accent focus:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => {
            dismiss();
            rename();
          }}
        >
          <Pencil
            class="h-3.5 w-3.5 shrink-0 text-muted-foreground"
            strokeWidth={1.75}
            aria-hidden="true"
          />
          <span>{labels.rename}</span>
        </button>
        <hr class="my-1 border-border" />
        <button
          type="button"
          role="menuitem"
          class="flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-destructive transition-colors hover:bg-destructive/10 focus:bg-destructive/10 focus:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-destructive/40"
          onmousedown={(event) => event.preventDefault()}
          onclick={() => {
            dismiss();
            remove();
          }}
        >
          {#if remote}
            <Trash2 class="h-3.5 w-3.5 shrink-0" strokeWidth={1.75} aria-hidden="true" />
          {:else}
            <LogOut class="h-3.5 w-3.5 shrink-0" strokeWidth={1.75} aria-hidden="true" />
          {/if}
          <span>{remote ? labels.remove : labels.leave}</span>
        </button>
      </div>
    {/if}
  </div>
</div>
