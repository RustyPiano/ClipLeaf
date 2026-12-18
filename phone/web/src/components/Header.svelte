<script lang="ts">
  import type { LinkState } from '../lib/types';
  import { t } from '../lib/i18n';

  let {
    link,
    ondisconnect,
  }: {
    link: Exclude<LinkState, { kind: 'closed' }>;
    ondisconnect: () => void;
  } = $props();

  const title = $derived(link.kind === 'connecting' ? 'ClipLeaf' : link.computer);
</script>

<header
  class="shrink-0 border-b border-border bg-chrome pt-[env(safe-area-inset-top)] pr-[env(safe-area-inset-right)] pl-[env(safe-area-inset-left)]"
>
  <div
    class="relative mx-auto flex h-[3.75rem] max-w-2xl flex-col items-center justify-center px-28"
  >
    <h1 class="max-w-full truncate text-[17px] leading-[22px] font-semibold">{title}</h1>
    <p
      class="mt-0.5 flex items-center gap-1.5 text-[13px] leading-[18px] text-muted-foreground"
      role="status"
    >
      <span
        class={[
          'size-[7px] shrink-0 rounded-full',
          link.kind === 'connected' && 'bg-success',
          link.kind === 'reconnecting' && 'bg-warning motion-safe:animate-pulse',
          link.kind === 'connecting' && 'bg-muted-foreground/50 motion-safe:animate-pulse',
        ]}
        aria-hidden="true"
      ></span>
      {t[link.kind]}
    </p>
    <button
      type="button"
      class="absolute top-1/2 right-1.5 -translate-y-1/2 rounded-full px-3 py-2 text-[15px] text-muted-foreground active:bg-secondary"
      onclick={ondisconnect}
    >
      {t.disconnect}
    </button>
  </div>
</header>
