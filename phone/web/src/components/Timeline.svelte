<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { ArrowDown } from 'lucide-svelte';
  import { fade, motionEasing, motionOff, resizeDuration } from '$lib/motion';
  import type { Row } from '../lib/rows';
  import { t } from '../lib/i18n';
  import { previews } from '../lib/previews';
  import Caption from './Caption.svelte';
  import FileItem from './FileItem.svelte';
  import PhotoGroup from './PhotoGroup.svelte';
  import TextItem from './TextItem.svelte';
  import Viewer from './Viewer.svelte';

  let {
    rows,
    linked,
    onretry,
  }: {
    rows: Row[];
    linked: boolean;
    onretry?: (id: string) => void;
  } = $props();

  type Place = { top: number; height: number; shift: number; opacity: number };

  let scroller: HTMLElement;
  let list: HTMLElement;
  let following = true;
  let position = 0;
  let lastId: string | undefined;
  let places: Map<Element, Place> | undefined;
  let atBottom = $state(true);
  let seen = $state(0);
  let viewing = $state<string>();
  const expanded = new SvelteSet<string>();
  const moves = new WeakMap<Element, Animation>();

  const count = $derived(rows.reduce((total, row) => total + row.entries.length, 0));
  const unseen = $derived(!atBottom && count > seen);
  const latestSent = $derived(rows.findLast((row) => row.from === 'phone'));
  const captioned = $derived(
    latestSent?.entries.some(({ status }) => /failed|unavailable/.test(status))
      ? undefined
      : latestSent
  );
  const viewed = $derived(
    viewing && rows.find((row) => row.entries.some(({ id }) => id === viewing))
  );
  const shape = $derived(
    rows
      .flatMap((row) => row.entries)
      .map(({ id, status }) => [id, status, previews.get(id)?.ratio, expanded.has(id)].join())
      .join(' ')
  );

  function measure() {
    return new Map(
      Array.from(list.children, (item): [Element, Place] => {
        const { top, height } = item.getBoundingClientRect();
        const place = { top, height, shift: 0, opacity: 1 };
        if (moves.get(item)?.playState === 'running') {
          const style = getComputedStyle(item);
          place.shift = new DOMMatrix(style.transform).f;
          place.opacity = parseFloat(style.opacity);
        }
        return [item, place];
      })
    );
  }

  $effect.pre(() => {
    void shape;
    const last = untrack(() => rows.at(-1)?.entries.at(-1));
    if (last && last.id !== lastId && last.from === 'phone') following = true;
    lastId = last?.id;
    if (scroller) places = measure();
  });

  $effect(() => {
    void shape;
    if (places) untrack(() => settle(places!));
  });

  function settle(before: Map<Element, Place>) {
    const view = scroller.getBoundingClientRect();
    if (following) stick();
    else {
      const anchor = [...before].find(
        ([item, { top, height }]) => item.isConnected && top + height > view.top
      );
      if (anchor) scroller.scrollTop += anchor[0].getBoundingClientRect().top - anchor[1].top;
    }
    if (motionOff()) return;
    const items = [...measure()].map(([item, { top, shift, height }]) => {
      const old = before.get(item);
      const end = top - shift;
      return {
        item,
        top: end,
        height,
        opacity: old?.opacity ?? 0,
        shift: old && old.top - end,
        grown: old ? Math.max(0, height - old.height) : 0,
        moved: !old || Math.abs(old.top - old.shift - end) > 0.5 || height !== old.height,
      };
    });
    if (!items.some(({ moved }) => moved)) return;
    const reach = (distance: number) => Math.min(Math.max(distance, -view.height), view.height);
    const push = Math.max(
      reach(items.findLast(({ shift }) => shift !== undefined)?.shift ?? 0),
      12
    );
    const changes = items
      .map((change) => ({ ...change, shift: reach(change.shift ?? push) }))
      .filter(
        ({ top, height, shift, grown, opacity }) =>
          (Math.abs(shift) > 0.5 || grown > 0.5 || opacity < 1) &&
          Math.min(top, top + shift) < view.bottom &&
          Math.max(top, top + shift) + height > view.top
      );
    const duration = resizeDuration(
      Math.max(0, ...changes.map(({ shift, grown }) => Math.max(Math.abs(shift), grown)))
    );
    for (const { item } of items) moves.get(item)?.cancel();
    for (const { item, shift, grown, opacity } of changes) {
      const reveal = (hidden: number) => grown > 0 && { clipPath: `inset(0 -100vw ${hidden}px)` };
      const frames = [
        { transform: `translateY(${shift}px)`, opacity, ...reveal(grown) },
        { transform: 'none', opacity: 1, ...reveal(0) },
      ];
      moves.set(item, item.animate(frames, { duration, easing: motionEasing() }));
    }
  }

  function stick() {
    if (!following) return;
    scroller.scrollTop = scroller.scrollHeight;
    seen = count;
  }

  function onscroll() {
    const { scrollTop, scrollHeight, clientHeight } = scroller;
    if (scrollHeight - scrollTop - clientHeight < 48) following = true;
    else if (scrollTop < position) following = false;
    position = scrollTop;
    atBottom = following;
    if (following) seen = count;
  }

  function observe(node: HTMLElement) {
    const observer = new ResizeObserver(stick);
    observer.observe(node);
    observer.observe(list);
    return () => observer.disconnect();
  }

  function jump() {
    following = true;
    scroller.scrollTo({
      top: scroller.scrollHeight,
      behavior: motionOff() ? 'auto' : 'smooth',
    });
  }

  function expand(id: string) {
    following = false;
    expanded.add(id);
  }

  function tile(id: string) {
    return list.querySelector<HTMLElement>(`[data-photo="${id}"]`);
  }

  function openPhoto(id: string) {
    history.pushState({ photo: id }, '');
    viewing = id;
  }

  function turnPhoto(id: string) {
    viewing = id;
    tile(id)?.scrollIntoView({ block: 'nearest' });
  }

  async function closePhoto() {
    const button = tile(viewing!)?.querySelector('button');
    viewing = undefined;
    await tick();
    button?.focus({ preventScroll: true });
  }
</script>

<div class="relative h-full">
  <div
    bind:this={scroller}
    {onscroll}
    {@attach observe}
    class="h-full overflow-y-auto overscroll-contain pr-[max(env(safe-area-inset-right),0.75rem)] pl-[max(env(safe-area-inset-left),0.75rem)] [overflow-anchor:none]"
  >
    <ol
      bind:this={list}
      class="mx-auto flex min-h-full max-w-2xl flex-col overflow-y-clip py-4"
      aria-label={t.history}
    >
      {#each rows as row, index (row.id)}
        {@const [entry] = row.entries}
        <li
          class={[
            'relative flex min-w-0 flex-col',
            row.from === 'phone' ? 'items-end pl-[12%]' : 'items-start pr-[12%]',
            index > 0 && (rows[index - 1].from === row.from ? 'pt-2' : 'pt-4'),
          ]}
        >
          {#if row.kind === 'text'}
            <TextItem
              {entry}
              expanded={expanded.has(entry.id)}
              onexpand={() => expand(entry.id)}
              {onretry}
            />
          {:else if row.kind === 'file'}
            <FileItem {entry} {linked} {onretry} />
          {:else}
            <PhotoGroup entries={row.entries} {linked} {viewing} onopen={openPhoto} {onretry} />
          {/if}
          {#if row.from === 'phone' && (row === captioned || (row.kind === 'text' && entry.status !== 'done'))}
            <Caption {row} {linked} {onretry} />
          {/if}
        </li>
      {/each}
    </ol>
  </div>
  {#if unseen}
    <button
      transition:fade
      type="button"
      class="press absolute bottom-3 left-1/2 grid size-11 -translate-x-1/2 place-items-center rounded-full border border-border bg-card text-foreground shadow-sm active:bg-secondary"
      aria-label={t.newItems}
      onclick={jump}
    >
      <ArrowDown class="size-[18px]" strokeWidth={2} aria-hidden="true" />
    </button>
  {/if}
</div>
{#if viewing && viewed}
  <Viewer
    entries={viewed.entries.filter(({ url }) => url)}
    current={viewing}
    {tile}
    onturn={turnPhoto}
    onclosed={closePhoto}
  />
{/if}
