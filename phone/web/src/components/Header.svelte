<script lang="ts">
  import { fade } from '$lib/motion';
  import type { LinkState } from '../lib/types';
  import { t } from '../lib/i18n';

  let {
    link,
    ondisconnect,
  }: {
    link: LinkState;
    ondisconnect: () => void;
  } = $props();

  const title = $derived(link.kind === 'connecting' ? 'ClipLeaf' : (link.computer ?? 'ClipLeaf'));
</script>

<header
  class="shrink-0 border-b border-border bg-chrome pt-[env(safe-area-inset-top)] pr-[env(safe-area-inset-right)] pl-[env(safe-area-inset-left)]"
>
  <div
    class={[
      'relative mx-auto flex h-[3.75rem] max-w-2xl flex-col items-center justify-center transition-[padding] duration-(--motion-slow)',
      link.kind === 'closed' ? 'px-4' : 'px-28 pb-5',
    ]}
  >
    <h1
      class="grid max-w-full justify-items-center text-[17px] leading-[22px] font-semibold *:[grid-area:1/1]"
    >
      {#key title}
        <span transition:fade class="max-w-full truncate">{title}</span>
      {/key}
    </h1>
    {#if link.kind !== 'closed'}
      <p
        out:fade
        class="absolute bottom-[9px] flex items-center gap-1.5 text-[13px] leading-[18px] text-muted-foreground"
        role="status"
      >
        <span
          class={[
            'size-[7px] shrink-0 rounded-full transition-colors duration-(--motion-slow)',
            link.kind === 'connected' && 'bg-success',
            link.kind === 'reconnecting' && 'bg-warning motion-safe:animate-pulse',
            link.kind === 'connecting' && 'bg-muted-foreground/50 motion-safe:animate-pulse',
          ]}
          aria-hidden="true"
        ></span>
        {#key link.kind}
          <span in:fade>{t[link.kind]}</span>
        {/key}
      </p>
      <button
        out:fade
        type="button"
        class="press absolute top-1/2 right-1.5 h-11 -translate-y-1/2 rounded-full px-3 text-[15px] text-muted-foreground active:bg-secondary"
        onclick={ondisconnect}
      >
        {t.disconnect}
      </button>
    {/if}
  </div>
</header>
