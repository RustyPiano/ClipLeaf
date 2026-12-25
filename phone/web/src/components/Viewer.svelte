<script lang="ts">
  import { untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { Tween } from 'svelte/motion';
  import { Download, Image as ImageIcon, X } from 'lucide-svelte';
  import { motionEasing, motionOff } from '$lib/motion';
  import type { Entry } from '../lib/types';
  import { t } from '../lib/i18n';
  import { previews } from '../lib/previews';
  import { save } from '../lib/save';

  type Point = { x: number; y: number };
  type View = Point & { scale: number };

  let {
    entries,
    current,
    tile,
    onturn,
    onclosed,
  }: {
    entries: Entry[];
    current: string;
    tile: (id: string) => HTMLElement | null;
    onturn: (id: string) => void;
    onclosed: () => void;
  } = $props();

  const gap = 20;
  const rest: View = { x: 0, y: 0, scale: 1 };
  const moveTime = motionOff() ? 0 : 240;

  let dialog: HTMLDialogElement;
  let backdrop: HTMLElement;
  let controls: HTMLElement;
  let picture = $state<HTMLElement>();
  let area = $state({ width: innerWidth, height: innerHeight });
  let original = $state.raw<{ id: string; image: HTMLImageElement }>();
  let closing = false;

  const view = new Tween(rest, { easing: cubicOut });
  const slide = new Tween(0, { easing: cubicOut });

  const index = $derived(entries.findIndex(({ id }) => id === current));
  const active = $derived(entries[index]);
  const fit = $derived(fitOf(active));
  const closer = $derived(Math.max(2, area.width / fit.width));
  const dimmed = $derived(
    view.current.scale > 1 ? 1 : 1 - Math.min(Math.abs(view.current.y) / (area.height * 0.6), 1)
  );

  function fitOf({ id }: Entry) {
    const ratio = previews.get(id)?.ratio ?? 1;
    const width = Math.min(area.width, area.height * ratio);
    return { width, height: width / ratio };
  }

  function measure() {
    area = { width: dialog.clientWidth, height: dialog.clientHeight };
  }

  function atTile() {
    const target = tile(current);
    if (!target) return;
    const box = target.getBoundingClientRect();
    const ratio = fit.width / fit.height;
    const width = Math.max(box.width, box.height * ratio);
    const height = width / ratio;
    const scale = width / fit.width;
    const hidden = height - box.height;
    const above = ratio < 0.5 ? 0 : hidden / 2;
    const x = box.x + box.width / 2 - area.width / 2;
    const y = box.y - above + height / 2 - area.height / 2;
    const side = (width - box.width) / 2 / scale;
    const radius = parseFloat(getComputedStyle(target).borderTopLeftRadius) / scale;
    return {
      transform: `translate(${x}px, ${y}px) scale(${scale})`,
      clipPath: `inset(${above / scale}px ${side}px ${(hidden - above) / scale}px round ${radius}px)`,
    };
  }

  function animate(opening: boolean) {
    const { transform } = getComputedStyle(picture!);
    const whole = { transform, clipPath: 'inset(0 round 0)' };
    const away = atTile() ?? { ...whole, opacity: 0 };
    const hidden = { opacity: 0 };
    const shown = { opacity: 1 };
    const frames = [
      { node: picture!, away, whole },
      { node: backdrop, away: hidden, whole: shown },
      { node: controls, away: hidden, whole: shown },
    ];
    const animations = frames.map(({ node, away, whole }) =>
      node.animate(opening ? [away, whole] : [whole, away], {
        duration: moveTime,
        easing: motionEasing(),
        fill: opening ? 'none' : 'forwards',
      })
    );
    return Promise.all(animations.map(({ finished }) => finished));
  }

  function open(node: HTMLDialogElement) {
    node.showModal();
    node.focus();
    measure();
    untrack(() => void animate(true));
  }

  async function close(event: PopStateEvent) {
    if (closing) return;
    closing = true;
    if (!event.hasUAVisualTransition) await animate(false);
    onclosed();
  }

  const leave = () => history.back();

  $effect(() => {
    const { id, url } = active;
    const image = new Image();
    let wanted = true;
    image.src = url!;
    image.alt = '';
    image.draggable = false;
    image.className = 'absolute inset-0 size-full';
    image.decode().then(
      () => {
        if (wanted) original = { id, image };
      },
      () => {}
    );
    return () => {
      wanted = false;
    };
  });

  function limit({ x, y, scale }: View): View {
    const side = Math.max(0, (fit.width * scale - area.width) / 2);
    const end = Math.max(0, (fit.height * scale - area.height) / 2);
    return {
      x: Math.min(Math.max(x, -side), side),
      y: Math.min(Math.max(y, -end), end),
      scale,
    };
  }

  function zoom(from: View, scale: number, start: Point, end = start): View {
    const factor = scale / from.scale;
    const middle = { x: area.width / 2, y: area.height / 2 };
    return {
      x: end.x - middle.x - (start.x - middle.x - from.x) * factor,
      y: end.y - middle.y - (start.y - middle.y - from.y) * factor,
      scale,
    };
  }

  function turn(step: number) {
    const next = entries[index + step];
    if (!next) return;
    onturn(next.id);
    view.set(rest, { duration: 0 });
    slide.set(slide.current + step * (area.width + gap), { duration: 0 });
    slide.set(0, { duration: moveTime });
  }

  const pointers = new Map<number, Point>();
  let gesture: 'slide' | 'dismiss' | 'pan' | 'pinch' | undefined;
  let start = { x: 0, y: 0, spread: 0, view: rest, slide: 0 };
  let trail: (Point & { time: number })[] = [];
  let lastTap = { x: 0, y: 0, time: 0 };

  function center() {
    const [a, b = a] = pointers.values();
    return {
      x: (a.x + b.x) / 2,
      y: (a.y + b.y) / 2,
      spread: Math.hypot(a.x - b.x, a.y - b.y),
    };
  }

  function begin() {
    start = { ...center(), view: view.current, slide: slide.current };
    trail = [];
  }

  function onpointerdown(event: PointerEvent) {
    if (closing || pointers.size === 2 || event.button) return;
    pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    view.set(view.current, { duration: 0 });
    slide.set(slide.current, { duration: 0 });
    if (pointers.size === 1) gesture = undefined;
    else if (gesture !== 'slide') {
      gesture = 'pinch';
      slide.set(0, { duration: moveTime });
    }
    begin();
  }

  function onpointermove(event: PointerEvent) {
    if (closing || !pointers.has(event.pointerId)) return;
    pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    const now = center();
    const x = now.x - start.x;
    const y = now.y - start.y;
    trail = [
      ...trail.filter(({ time }) => event.timeStamp - time < 80),
      { ...now, time: event.timeStamp },
    ];
    if (gesture === 'pinch') {
      const wanted = (start.view.scale * now.spread) / start.spread;
      const most = closer * 2;
      const scale =
        wanted > most ? most * (wanted / most) ** 0.3 : wanted < 1 ? wanted ** 0.5 : wanted;
      view.set(zoom(start.view, scale, start, now), { duration: 0 });
      return;
    }
    if (!gesture) {
      if (Math.hypot(x, y) < 8) return;
      if (view.current.scale > 1) gesture = 'pan';
      else gesture = Math.abs(x) > Math.abs(y) ? 'slide' : 'dismiss';
      if (gesture !== 'slide') slide.set(0, { duration: moveTime });
      begin();
      return;
    }
    if (gesture === 'slide') {
      const offset = start.slide + x;
      const open = entries[index - Math.sign(offset)];
      slide.set(open ? offset : offset / 3, { duration: 0 });
    } else if (gesture === 'pan') {
      const free = { ...start.view, x: start.view.x + x, y: start.view.y + y };
      const held = limit(free);
      view.set(
        { ...held, x: held.x + (free.x - held.x) / 3, y: held.y + (free.y - held.y) / 3 },
        { duration: 0 }
      );
    } else {
      const down = y > 0 ? y : y / 3;
      const scale = 1 - Math.min(Math.max(y, 0) / area.height, 1) * 0.5;
      view.set({ x: y > 0 ? x : 0, y: down, scale }, { duration: 0 });
    }
  }

  function speed() {
    const first = trail[0];
    const last = trail.at(-1);
    const time = first && last ? last.time - first.time : 0;
    if (!time) return { x: 0, y: 0 };
    return { x: (last!.x - first.x) / time, y: (last!.y - first.y) / time };
  }

  function tap(event: PointerEvent) {
    const point = { x: event.clientX, y: event.clientY, time: event.timeStamp };
    const twice =
      point.time - lastTap.time < 300 && Math.hypot(point.x - lastTap.x, point.y - lastTap.y) < 30;
    lastTap = twice ? { x: 0, y: 0, time: 0 } : point;
    if (!twice) return;
    const wider = view.current.scale > 1;
    view.set(wider ? rest : limit(zoom(rest, closer, point)), { duration: moveTime });
  }

  function onpointerup(event: PointerEvent) {
    if (!pointers.delete(event.pointerId) || closing) return;
    if (pointers.size) {
      if (gesture === 'pinch') gesture = view.current.scale > 1 ? 'pan' : 'pinch';
      begin();
      if (gesture === 'pan') return;
    }
    const { x, y } = speed();
    if (gesture === 'slide') {
      const offset = slide.current;
      const far = Math.abs(offset) > area.width * 0.35;
      const quick = Math.abs(x) > 0.35 && x * offset > 0;
      const step = -Math.sign(offset);
      if (event.type === 'pointerup' && (far || quick) && entries[index + step]) turn(step);
      else slide.set(0, { duration: moveTime });
    } else if (gesture === 'dismiss') {
      if (
        event.type === 'pointerup' &&
        y > -0.1 &&
        (view.current.y > area.height * 0.14 || y > 0.5)
      )
        leave();
      else view.set(rest, { duration: moveTime });
    } else if (gesture) {
      const { scale } = view.current;
      const settled = Math.min(Math.max(scale, 1), closer * 2);
      const middle = { x: area.width / 2, y: area.height / 2 };
      const thrown = {
        ...view.current,
        x: view.current.x + x * 120,
        y: view.current.y + y * 120,
      };
      view.set(limit(settled === scale ? thrown : zoom(view.current, settled, middle)), {
        duration: moveTime,
      });
    } else {
      slide.set(0, { duration: moveTime });
      if (event.type === 'pointerup' && !pointers.size) tap(event);
    }
    if (!pointers.size) gesture = undefined;
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'ArrowLeft') turn(-1);
    else if (event.key === 'ArrowRight') turn(1);
  }
</script>

<svelte:window onpopstate={close} onresize={measure} />

<dialog
  bind:this={dialog}
  {@attach open}
  tabindex="-1"
  class="fixed inset-0 m-0 h-full max-h-none w-full max-w-none overflow-hidden bg-transparent text-white outline-none select-none"
  aria-label={active.name}
  oncancel={(event) => {
    event.preventDefault();
    leave();
  }}
  {onkeydown}
>
  <div class="absolute inset-0" style:opacity={dimmed}>
    <div bind:this={backdrop} class="size-full bg-black"></div>
  </div>
  <div
    class="absolute inset-0 touch-none overflow-hidden"
    role="presentation"
    {onpointerdown}
    {onpointermove}
    {onpointerup}
    onpointercancel={onpointerup}
  >
    {#each entries.slice(Math.max(0, index - 1), index + 2) as entry (entry.id)}
      {@const preview = previews.get(entry.id)}
      {@const box = fitOf(entry)}
      {@const shown = entry.id === current ? view.current : rest}
      {@const offset = (entries.indexOf(entry) - index) * (area.width + gap) + slide.current}
      <div
        class="absolute inset-0 grid place-items-center"
        style:transform="translateX({offset}px)"
      >
        <div
          {@attach (node: HTMLElement) => {
            if (entry.id === current) picture = node;
          }}
          class="relative"
          style:width="{box.width}px"
          style:height="{box.height}px"
          style:transform="translate({shown.x}px, {shown.y}px) scale({shown.scale})"
          data-picture={entry.id === current ? '' : undefined}
        >
          {#if original?.id === entry.id}
            {@const { image } = original}
            <div class="contents" {@attach (node) => node.append(image)}></div>
          {:else if preview?.url}
            <img src={preview.url} alt="" draggable="false" class="absolute inset-0 size-full" />
          {:else}
            <span
              class="flex size-full flex-col items-center justify-center gap-3 px-8 text-center text-[15px] text-white/60"
            >
              <ImageIcon class="size-10" strokeWidth={1.25} aria-hidden="true" />
              <span class="max-w-full break-all">{entry.name}</span>
            </span>
          {/if}
        </div>
      </div>
    {/each}
  </div>
  <div
    class="pointer-events-none absolute inset-0 transition-opacity duration-(--motion-base) *:pointer-events-auto"
    style:opacity={dimmed < 1 ? 0 : 1}
  >
    <div bind:this={controls} class="pointer-events-none size-full *:pointer-events-auto">
      <button
        type="button"
        class="press absolute top-[max(env(safe-area-inset-top),0.75rem)] left-[max(env(safe-area-inset-left),0.75rem)] grid size-11 place-items-center rounded-full bg-[#2c2c2e]/80 active:bg-[#3a3a3c]"
        aria-label={t.close}
        onclick={leave}
      >
        <X class="size-5" strokeWidth={2} aria-hidden="true" />
      </button>
      {#if entries.length > 1}
        <p
          class="pointer-events-none! absolute top-[max(env(safe-area-inset-top),0.75rem)] left-1/2 flex h-11 -translate-x-1/2 items-center text-[15px] font-medium tabular-nums"
        >
          {index + 1} / {entries.length}
        </p>
      {/if}
      {#if active.from === 'computer'}
        <button
          type="button"
          class="press absolute bottom-[max(env(safe-area-inset-bottom),1.25rem)] left-1/2 flex h-11 -translate-x-1/2 items-center gap-2 rounded-full bg-[#2c2c2e]/80 px-5 text-[15px] font-medium active:bg-[#3a3a3c]"
          onclick={() => save([active])}
        >
          <Download class="size-4" strokeWidth={2} aria-hidden="true" />
          {t.save}
        </button>
      {/if}
    </div>
  </div>
</dialog>

<style>
  dialog::backdrop {
    display: none;
  }
</style>
