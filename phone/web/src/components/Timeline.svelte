<script lang="ts">
  import { ArrowDown } from 'lucide-svelte';
  import { fade, fly } from 'svelte/transition';
  import { prefersReducedMotion } from 'svelte/motion';
  import type { Entry } from '../lib/types';
  import { t } from '../lib/i18n';
  import ComputerItem from './ComputerItem.svelte';
  import PhoneItem from './PhoneItem.svelte';

  let {
    entries,
    linked,
    onretry,
  }: {
    entries: Entry[];
    linked: boolean;
    onretry?: (id: string) => void;
  } = $props();

  let scroller: HTMLElement;
  let following = true;
  let lastId: string | undefined;
  let atBottom = $state(true);
  let seen = $state(0);

  const unseen = $derived(!atBottom && entries.length > seen);

  $effect.pre(() => {
    const last = entries.at(-1);
    if (last && last.id !== lastId && last.from === 'phone') following = true;
    lastId = last?.id;
  });

  function stick() {
    if (!following) return;
    scroller.scrollTop = scroller.scrollHeight;
    seen = entries.length;
  }

  function onscroll() {
    following = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 48;
    atBottom = following;
    if (following) seen = entries.length;
  }

  function observe(node: HTMLElement) {
    const observer = new ResizeObserver(stick);
    observer.observe(node);
    observer.observe(node.firstElementChild!);
    return () => observer.disconnect();
  }

  function jump() {
    following = true;
    scroller.scrollTo({
      top: scroller.scrollHeight,
      behavior: prefersReducedMotion.current ? 'auto' : 'smooth',
    });
  }
</script>

<div class="relative min-h-0 flex-1">
  <div
    bind:this={scroller}
    {onscroll}
    {@attach observe}
    class="h-full overflow-y-auto overscroll-contain pr-[max(env(safe-area-inset-right),0.75rem)] pl-[max(env(safe-area-inset-left),0.75rem)]"
  >
    <ol class="mx-auto flex max-w-2xl flex-col py-4" aria-label={t.history}>
      {#each entries as entry, index (entry.id)}
        <li
          class={[
            'flex min-w-0',
            entry.from === 'phone' ? 'justify-end pl-[12%]' : 'justify-start pr-[12%]',
            index > 0 && (entries[index - 1].from === entry.from ? 'mt-2' : 'mt-4'),
          ]}
          in:fly={{ y: 10, duration: prefersReducedMotion.current ? 0 : 200 }}
        >
          {#if entry.from === 'computer'}
            <ComputerItem {entry} {onretry} />
          {:else}
            <PhoneItem {entry} {linked} {onretry} />
          {/if}
        </li>
      {/each}
    </ol>
  </div>
  {#if unseen}
    <button
      transition:fade={{ duration: prefersReducedMotion.current ? 0 : 100 }}
      type="button"
      class="absolute bottom-3 left-1/2 grid size-10 -translate-x-1/2 place-items-center rounded-full border border-border bg-card text-foreground shadow-sm active:bg-secondary"
      aria-label={t.newItems}
      onclick={jump}
    >
      <ArrowDown class="size-[18px]" strokeWidth={2} aria-hidden="true" />
    </button>
  {/if}
</div>
