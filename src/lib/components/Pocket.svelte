<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { Check, CircleAlert, Copy, Folder, Link, Smartphone, X } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { i18n, type Locale } from '$lib/i18n';
  import { pocket, pocketSendLabel, pocketTitle } from '$lib/i18n/pocket';
  import { fade } from '$lib/motion';
  import type { PocketAction, PocketEntry, PocketPicture, PocketState } from '$lib/types';
  import {
    cardSize,
    grid,
    gridSpot,
    HOME,
    phoneRect,
    pileSpot,
    resizeCard,
  } from '$lib/utils/pocket-layout';

  type Press = { x: number; y: number; part: 'pile' | 'cell' | 'background'; id?: string };

  const PAPER = { width: 80, height: 98 };
  const CARD_SIDE = 98;
  const ICON_SIDE = 84;
  const DRAG_DISTANCE = 3;

  let view = $state.raw<PocketState>();
  let frame = $state.raw(HOME);
  let expanded = $state(false);
  let inside = $state(false);
  let overPile = $state(false);
  let pressed = $state.raw<Press>();
  let hovered = $state<string>();
  let scroll = $state(0);
  let wheeling = $state(false);
  let releasing = $state(false);
  let titleWidth = $state(0);
  let menu = $state(false);
  const pictures = new SvelteMap<string, PocketPicture | null>();

  const labels = $derived(pocket[i18n.locale]);
  const entries = $derived(view?.entries ?? []);
  const targeted = $derived(view?.target === 'card');
  const dragging = $derived((view?.dragged.length ?? 0) > 0);
  const title = $derived(view ? pocketTitle(view, i18n.locale) : '');
  const empty = $derived(entries.length === 0 && !view?.notice);
  const buttonsShown = $derived(inside && !targeted && !dragging && !menu);
  const overflow = $derived(expanded ? grid(entries.length).overflow : 0);
  const strip = $derived(phoneRect(frame));
  const spread = $derived(targeted ? 2.6 : overPile ? 1.8 : 1);
  const lift = $derived(pressed?.part === 'pile' ? 0.96 : overPile && !targeted ? 1.03 : 1);

  function act(action: PocketAction) {
    void invoke('pocket_action', { action }).catch((error) =>
      console.error('Pocket action failed', error)
    );
  }

  function report() {
    void invoke('pocket_layout', {
      card: frame,
      phone: view?.phoneShown ? phoneRect(frame) : null,
    }).catch((error) => console.error('Pocket layout failed', error));
  }

  function layout(next: PocketState) {
    frame = resizeCard(frame, cardSize(next.entries.length, expanded), next.area, next.phoneShown);
    scroll = Math.min(scroll, expanded ? grid(next.entries.length).overflow : 0);
  }

  function setExpanded(value: boolean) {
    if (!view || (value && entries.length < 2) || value === expanded) return;
    expanded = value;
    wheeling = false;
    scroll = 0;
    hovered = undefined;
    overPile = false;
    layout(view);
    report();
  }

  async function loadPicture(id: string) {
    try {
      pictures.set(id, await invoke<PocketPicture | null>('pocket_picture', { id }));
    } catch (error) {
      console.error('Pocket picture failed', error);
    }
  }

  function receive(next: PocketState) {
    if (view && next.revision <= view.revision) return;
    const previous = view;
    i18n.setLocale(next.locale as Locale);
    if (next.visit !== previous?.visit) {
      frame = HOME;
      menu = false;
      expanded = false;
      inside = false;
      overPile = false;
      pressed = undefined;
      hovered = undefined;
      scroll = 0;
    }
    if (previous?.dragged.length && !next.dragged.length) {
      inside = false;
      overPile = false;
      hovered = undefined;
    }
    const known = new Set(previous?.entries.map((entry) => entry.id));
    const added = next.entries.filter((entry) => !known.has(entry.id));
    for (const { id, kind } of added) {
      if (kind === 'file' || kind === 'folder') void loadPicture(id);
    }
    for (const id of pictures.keys()) {
      if (!next.entries.some((entry) => entry.id === id)) pictures.delete(id);
    }
    if (next.entries.length < 2) expanded = false;
    if (next.entries.length === 0) releasing = next.target === 'card';
    view = next;
    const resized =
      next.visit !== previous?.visit ||
      next.entries.length !== previous.entries.length ||
      (next.phoneShown && !previous.phoneShown);
    if (resized && next.shown) {
      wheeling = false;
      layout(next);
      if (added.length > 0) scroll = expanded ? grid(next.entries.length).overflow : 0;
    }
    if (next.shown && (resized || next.phoneShown !== previous?.phoneShown)) report();
  }

  function size(entry: PocketEntry) {
    if (entry.kind === 'text' || entry.kind === 'link') return PAPER;
    const picture = pictures.get(entry.id);
    if (!picture) return { width: ICON_SIDE, height: ICON_SIDE };
    const side = picture.paper ? CARD_SIDE : ICON_SIDE;
    const scale = side / Math.max(picture.width, picture.height);
    return { width: picture.width * scale, height: picture.height * scale };
  }

  function transform(spot: { x: number; y: number; angle: number; scale: number }) {
    return `translate(${spot.x}px, ${spot.y}px) rotate(${spot.angle}deg) scale(${spot.scale})`;
  }

  function arrival() {
    if (!view?.arrival) return transform({ x: 0, y: 54, angle: 0, scale: 0.65 });
    const [x, y] = view.arrival;
    return transform({ x: x - frame.x - frame.width / 2, y: y - frame.y, angle: 0, scale: 0.65 });
  }

  function shorten(name: string, width: number, font: string) {
    const context = document.createElement('canvas').getContext('2d')!;
    context.font = font + ' ' + getComputedStyle(document.body).fontFamily;
    const fits = (text: string) => context.measureText(text).width <= width;
    if (fits(name)) return name;
    const characters = Array.from(name);
    for (let kept = characters.length - 1; kept > 0; kept--) {
      const tail = Math.ceil(kept * 0.6);
      const text =
        characters.slice(0, kept - tail).join('') + '…' + characters.slice(-tail).join('');
      if (tail > 0 && fits(text)) return text;
    }
    return '…';
  }

  function press(event: PointerEvent) {
    const target = event.target as Element;
    if (event.button !== 0) return;
    act({ type: 'touch' });
    if (target.closest('button')) return;
    menu = false;
    const item = target.closest<HTMLElement>('[data-entry]');
    pressed = {
      x: event.clientX,
      y: event.clientY,
      part: item ? (expanded ? 'cell' : 'pile') : 'background',
      id: item?.dataset.entry,
    };
  }

  function move(event: PointerEvent) {
    const item = (event.target as Element).closest<HTMLElement>('[data-entry]');
    inside = true;
    overPile = !expanded && item !== null;
    hovered = expanded ? item?.dataset.entry : undefined;
    if (!pressed || !(event.buttons & 1)) return;
    const { x, y, part, id } = pressed;
    if (Math.hypot(event.clientX - x, event.clientY - y) <= DRAG_DISTANCE) return;
    pressed = undefined;
    if (part === 'background') {
      act({ type: 'move' });
      return;
    }
    act({ type: 'drag', ids: part === 'cell' && id ? [id] : entries.map((entry) => entry.id) });
  }

  function disable() {
    menu = false;
    act({ type: 'disable' });
  }

  function release() {
    const part = pressed?.part;
    pressed = undefined;
    if (part === 'pile') setExpanded(true);
    if (part === 'background') setExpanded(false);
  }

  function openMenu(event: MouseEvent) {
    event.preventDefault();
    if (!dragging) menu = true;
  }

  function leave() {
    inside = false;
    menu = false;
    overPile = false;
    hovered = undefined;
    act({ type: 'leave' });
  }

  function wheel(event: WheelEvent) {
    if (overflow === 0) return;
    wheeling = true;
    scroll = Math.min(Math.max(scroll + event.deltaY, 0), overflow);
  }

  onMount(() => {
    document.documentElement.classList.add('quickbar-window');
    const subscription = listen<PocketState>('pocket', ({ payload }) => receive(payload));
    void subscription
      .then(() => invoke<PocketState>('pocket_state'))
      .then(receive)
      .catch((error) => console.error('Pocket state failed', error));
    return () => {
      void subscription.then((stop) => stop());
    };
  });
</script>

<svelte:document oncontextmenu={(event) => event.preventDefault()} />

{#if view && view.visit > 0}
  {#key view.visit}
    <div
      class="frame card"
      class:gone={!view.shown}
      class:targeted
      style:--enter={view.fromLeft ? '-18px' : '18px'}
      style:left="{frame.x}px"
      style:top="{frame.y}px"
      style:width="{frame.width}px"
      style:height="{frame.height}px"
      role="group"
      aria-label={title ? `${labels.name}, ${title}` : labels.name}
      onpointerenter={() => act({ type: 'enter' })}
      onpointerdown={press}
      onpointermove={move}
      onpointerup={release}
      onpointercancel={() => (pressed = undefined)}
      onpointerleave={leave}
      onwheel={wheel}
      oncontextmenu={openMenu}
    >
      <div class="hint" class:gone={!empty || menu}>
        <p class="font-medium text-foreground">{labels.name}</p>
        <p class="line">
          {#key releasing}
            <span in:fade={{ speed: 'fast' }} out:fade={{ speed: 'fast' }}>
              {releasing ? labels.release : view.intro ? labels.intro : labels.empty}
            </span>
          {/key}
        </p>
        {#if view.intro}<p class="mt-1 text-[11px]">{labels.introTip}</p>{/if}
      </div>

      <div
        class="clip"
        class:above={overflow > 0 && scroll > 0}
        class:below={overflow > 0 && scroll < overflow}
      >
        <div class="stack" class:wheeling style:transform="translateY({-scroll}px)">
          {#each entries as entry, index (entry.id)}
            {@const { width, height } = size(entry)}
            {@const longest = Math.max(width, height)}
            {@const picture = pictures.get(entry.id)}
            {@const hidden = view.dragged.includes(entry.id)}
            {@const spot = expanded
              ? gridSpot(index, entries.length, longest)
              : pileSpot(entries.length - 1 - index, spread, lift)}
            <div
              class="item"
              class:hidden
              class:buried={!spot.visible}
              style:--from={arrival()}
              style:transform={transform(spot)}
              style:z-index={index}
              data-entry={entry.id}
            >
              {#if entry.kind === 'text' || entry.kind === 'link'}
                <div class="paper sheet" style:width="{width}px" style:height="{height}px">
                  {#if entry.kind === 'link'}<Link class="mb-1 size-3.5 shrink-0" />{/if}
                  <span>{entry.text}</span>
                </div>
              {:else if picture}
                <img
                  src={picture.url}
                  alt=""
                  draggable="false"
                  class:paper={picture.paper}
                  style:width="{width}px"
                  style:height="{height}px"
                />
              {:else}
                <div style:width="{width}px" style:height="{height}px"></div>
              {/if}
            </div>
            <div
              class="name"
              class:gone={!expanded || hidden}
              style:transform="translate({spot.x}px, {spot.y + 42}px)"
            >
              {shorten(entry.name, 76, '11px')}
            </div>
            {#if expanded}
              <button
                type="button"
                class="round remove"
                class:gone={hovered !== entry.id || dragging}
                style:transform="translate({spot.x + 32}px, {spot.y - 31}px)"
                style:z-index={entries.length}
                data-entry={entry.id}
                aria-label={labels.remove}
                onclick={() => act({ type: 'remove', ids: [entry.id] })}
              >
                <X class="size-2.5" strokeWidth={2.75} />
              </button>
            {/if}
          {/each}
        </div>
      </div>

      <button
        type="button"
        class="round close"
        class:gone={!buttonsShown}
        aria-label={labels.close}
        onclick={() => act({ type: 'close' })}
      >
        <X class="size-3" strokeWidth={2.5} />
      </button>
      <button
        type="button"
        class="round copy"
        class:gone={entries.length === 0 || (!buttonsShown && view.notice?.[0] !== 'copied')}
        aria-label={labels.copy}
        onclick={() => act({ type: 'copy' })}
      >
        {#if view.notice?.[0] === 'copied'}
          <Check class="size-3 text-[var(--success-accent)]" strokeWidth={2.75} />
        {:else}
          <Copy class="size-3" strokeWidth={2.25} />
        {/if}
      </button>

      <button
        type="button"
        class="title"
        class:gone={empty}
        class:pill={buttonsShown && entries.length > 1}
        class:faint={dragging && view.dragged.length === entries.length}
        disabled={entries.length < 2}
        aria-expanded={expanded}
        style:width="{Math.min(titleWidth + 23, frame.width - 24)}px"
        onclick={() => setExpanded(!expanded)}
      >
        <span class="measure" bind:offsetWidth={titleWidth} aria-hidden="true">{title}</span>
        {#key title}
          <span class="text" in:fade={{ speed: 'fast' }} out:fade={{ speed: 'fast' }}>
            {shorten(title, frame.width - 48, '500 12px')}
          </span>
        {/key}
      </button>

      {#if menu}
        <div class="menu" transition:fade={{ speed: 'fast' }}>
          <button type="button" class="disable" onclick={disable}>{labels.disable}</button>
          <p>{labels.disableNote}</p>
        </div>
      {/if}
    </div>

    <div
      class="frame phone"
      class:gone={!view.phoneShown}
      class:targeted={view.target === 'phone'}
      style:left="{strip.x}px"
      style:top="{strip.y}px"
      style:width="{strip.width}px"
      style:height="{strip.height}px"
      role="status"
    >
      {#key view.send}
        <span class="message" in:fade={{ speed: 'fast' }} out:fade={{ speed: 'fast' }}>
          {#if view.send === 'done'}
            <Check class="size-5 shrink-0 text-[var(--success-accent)]" />
          {:else if view.send === 'failed'}
            <CircleAlert class="size-5 shrink-0" />
          {:else if view.send === 'folders'}
            <Folder class="size-5 shrink-0" />
          {:else}
            <Smartphone class="size-5 shrink-0" />
          {/if}
          <span class="truncate">{pocketSendLabel(view.send, view.phone, i18n.locale)}</span>
        </span>
      {/key}
      <button
        type="button"
        class="round cancel"
        class:gone={view.send !== 'sending'}
        aria-label={labels.cancelSend}
        onclick={() => act({ type: 'cancel' })}
      >
        <X class="size-2.5" strokeWidth={2.75} />
      </button>
      <span class="track" class:gone={view.send !== 'sending'}>
        <span style:transform="scaleX({view.progress / 100})"></span>
      </span>
    </div>
  {/key}
{/if}

<style>
  .frame {
    --spring: linear(
      0,
      0.091 5%,
      0.2662 10%,
      0.4448 15%,
      0.5969 20%,
      0.7154 25%,
      0.8032 30%,
      0.8661 35%,
      0.91 40%,
      0.9401 45%,
      0.9605 50%,
      0.9831 60%,
      0.9929 70%,
      0.9971 80%,
      1
    );
    position: fixed;
    overflow: hidden;
    border: 1px solid var(--quickbar-border);
    background: var(--quickbar-bg);
    color: var(--foreground);
    box-shadow:
      0 1px 3px rgb(0 0 0 / 12%),
      0 6px 18px rgb(0 0 0 / 16%);
    user-select: none;
  }
  .card {
    border-radius: 20px;
  }
  .phone {
    border-radius: 16px;
  }
  .targeted {
    border-color: color-mix(in srgb, var(--pin-accent) 55%, transparent);
    background: var(--qb-pick);
  }
  .gone {
    opacity: 0;
    pointer-events: none;
  }
  .message,
  .title .text,
  .line span {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .hint,
  .menu {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    font-size: 13px;
    color: var(--muted-foreground);
  }
  .line {
    position: relative;
    width: 100%;
    height: 20px;
    white-space: nowrap;
  }
  .menu {
    gap: 8px;
    background: var(--quickbar-bg);
    font-size: 11px;
  }
  .disable {
    border-radius: 8px;
    padding: 6px 14px;
    background: color-mix(in srgb, var(--foreground) 9%, transparent);
    color: var(--foreground);
    font-size: 13px;
    font-weight: 500;
  }
  .disable:hover {
    background: color-mix(in srgb, var(--foreground) 17%, transparent);
  }
  .clip {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .above,
  .below {
    --top: #000;
    --bottom: #000;
    mask-image: linear-gradient(
      transparent 39px,
      var(--top) 40px,
      #000 54px,
      #000 calc(100% - 56px),
      var(--bottom) calc(100% - 42px),
      transparent calc(100% - 41px)
    );
  }
  .above {
    --top: transparent;
  }
  .below {
    --bottom: transparent;
  }
  .stack {
    position: absolute;
    left: 50%;
    top: 0;
  }
  .item {
    position: absolute;
    display: grid;
    width: 0;
    height: 0;
    place-items: center;
    place-content: center;
    pointer-events: auto;
  }
  .item.buried,
  .item.hidden {
    opacity: 0;
    pointer-events: none;
  }
  .item img {
    max-width: none;
  }
  .paper {
    box-shadow:
      0 0 0 0.5px rgb(128 128 128 / 35%),
      0 2px 5px rgb(0 0 0 / 22%);
  }
  .sheet {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    padding: 9px;
    background: var(--card);
    color: var(--foreground);
    font-size: 8.5px;
    line-height: 1.4;
  }
  .sheet span {
    overflow: hidden;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  .name {
    position: absolute;
    left: -38px;
    top: -7px;
    width: 76px;
    text-align: center;
    white-space: nowrap;
    font-size: 11px;
    line-height: 15px;
    color: var(--muted-foreground);
  }
  .round {
    position: absolute;
    display: grid;
    width: 22px;
    height: 22px;
    place-items: center;
    border-radius: 50%;
    background: color-mix(in srgb, var(--foreground) 9%, transparent);
  }
  .round::after {
    position: absolute;
    inset: -5px;
    content: '';
  }
  .round:hover {
    background: color-mix(in srgb, var(--foreground) 17%, transparent);
  }
  .round:active {
    scale: 0.88;
  }
  .close {
    left: 9px;
    top: 9px;
  }
  .copy {
    right: 9px;
    top: 9px;
  }
  .cancel {
    right: 10px;
    top: 17px;
    width: 20px;
    height: 20px;
  }
  .remove {
    left: -9px;
    top: -9px;
    width: 18px;
    height: 18px;
    pointer-events: auto;
    background: color-mix(in srgb, var(--foreground) 16%, var(--quickbar-bg));
  }
  .remove:hover {
    background: color-mix(in srgb, var(--foreground) 28%, var(--quickbar-bg));
  }
  .remove.gone {
    pointer-events: none;
  }
  .title {
    position: absolute;
    bottom: 14px;
    left: 50%;
    height: 22px;
    translate: -50% 0;
    border-radius: 11px;
    font-size: 12px;
    font-weight: 500;
    line-height: 22px;
  }
  .title .text {
    white-space: nowrap;
  }
  .title.pill {
    background: color-mix(in srgb, var(--foreground) 7%, transparent);
  }
  .title.faint {
    opacity: 0.35;
  }
  .measure {
    position: absolute;
    visibility: hidden;
    white-space: nowrap;
  }
  .message {
    gap: 8px;
    padding: 0 16px;
    font-size: 13px;
    font-weight: 500;
  }
  .track {
    position: absolute;
    inset: auto 0 0;
    height: 3px;
    background: color-mix(in srgb, var(--foreground) 8%, transparent);
  }
  .track span {
    display: block;
    height: 100%;
    transform-origin: left;
    background: var(--pin-accent);
  }
  @media (prefers-reduced-motion: no-preference) {
    .frame {
      transition:
        left 480ms var(--spring),
        top 480ms var(--spring),
        width 480ms var(--spring),
        height 480ms var(--spring),
        translate 480ms var(--spring),
        opacity 160ms ease-out,
        background-color 180ms ease-out,
        border-color 180ms ease-out;
    }
    .item,
    .name,
    .remove {
      transition:
        transform 480ms var(--spring),
        opacity 180ms ease-out;
    }
    .item.hidden,
    .name.gone {
      transition-duration: 480ms, 100ms;
    }
    .item img {
      animation: appear 180ms ease-out;
    }
    .stack {
      transition: transform 480ms var(--spring);
    }
    .stack.wheeling {
      transition: transform 120ms ease-out;
    }
    .round,
    .title {
      transition:
        width 240ms var(--qb-ease),
        opacity 150ms ease-out,
        scale 120ms ease-out,
        background-color 150ms ease-out;
    }
    .remove {
      transition:
        transform 480ms var(--spring),
        opacity 150ms ease-out,
        scale 120ms ease-out,
        background-color 150ms ease-out;
    }
    .hint,
    .track {
      transition: opacity 100ms ease-out;
    }
    .track span {
      transition: transform 160ms linear;
    }
    @starting-style {
      .frame {
        opacity: 0;
      }
      .card {
        translate: var(--enter) 0;
      }
      .item {
        transform: var(--from);
      }
    }
    @keyframes appear {
      from {
        opacity: 0;
      }
    }
  }
</style>
