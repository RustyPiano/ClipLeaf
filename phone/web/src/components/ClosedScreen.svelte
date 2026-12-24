<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion';
  import { fade } from 'svelte/transition';
  import {
    MonitorUp,
    QrCode,
    RefreshCw,
    ScanQrCode,
    TimerOff,
    Unplug,
    WifiOff,
  } from 'lucide-svelte';
  import type { ClosedReason } from '../lib/types';
  import { t } from '../lib/i18n';

  let { reason, computer }: { reason: ClosedReason; computer?: string } = $props();

  const icons = {
    invalid: ScanQrCode,
    used: QrCode,
    expired: TimerOff,
    ended: Unplug,
    unreachable: WifiOff,
    'update-computer': MonitorUp,
    reload: RefreshCw,
  } satisfies Record<ClosedReason, typeof Unplug>;

  const Icon = $derived(icons[reason]);
  const copy = $derived(t.closed[reason]);
  const title = $derived(reason === 'ended' && computer ? t.endedWith(computer) : copy.title);
  const action = $derived(
    reason === 'reload' ? t.refresh : reason === 'unreachable' ? t.tryAgain : undefined
  );
</script>

<main
  in:fade={{ duration: prefersReducedMotion.current ? 0 : 140 }}
  class="flex flex-1 flex-col items-center justify-center bg-chrome px-8 pt-[env(safe-area-inset-top)] pb-[calc(env(safe-area-inset-bottom)+8vh)] text-center"
>
  <div class="mb-5 grid size-14 place-items-center rounded-2xl bg-secondary text-muted-foreground">
    <Icon class="size-[26px]" strokeWidth={1.6} aria-hidden="true" />
  </div>
  <div class="max-w-[20rem]" role="alert">
    <h1 class="text-[20px] leading-7 font-semibold text-balance">{title}</h1>
    <p class="mt-2 text-[15px] leading-[22px] text-pretty text-muted-foreground">
      {#each copy.detail.split(/(“[^”]+”)/) as part, index (index)}
        {#if part.startsWith('“')}
          <span class="whitespace-nowrap">{part}</span>
        {:else}
          {part}
        {/if}
      {/each}
    </p>
  </div>
  {#if action}
    <button
      type="button"
      class="mt-7 h-11 min-w-32 rounded-full bg-primary px-6 text-[15px] font-medium text-primary-foreground active:opacity-80"
      onclick={() => location.reload()}
    >
      {action}
    </button>
  {/if}
</main>
