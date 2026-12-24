<script lang="ts">
  import { fade, motionDuration } from '$lib/motion';
  import { Maximize, Minus, Plus } from 'lucide-svelte';
  import { quickbarAction } from '$lib/utils/quickbar-shortcuts';
  import { onMount, tick, untrack } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { cubicOut } from 'svelte/easing';
  import { clipDetails } from '$lib/stores/clip-details.svelte';
  import ImageTextLayer from '../components/preview/ImageTextLayer.svelte';
  import type { imageSelection } from '$lib/utils/image-text';
  import { selectionLabel } from '../components/preview/parts';
  import { i18n } from '$lib/i18n';
  import { userError } from '$lib/utils/user-error';
  import { toastStore } from '$lib/stores/toast.svelte';
  import { confirmStore } from '$lib/stores/confirm.svelte';
  import { clipboardStore } from '$lib/stores/clipboard.svelte';
  import { selectionStore } from '$lib/stores/selection.svelte';
  import { clipActions } from '$lib/stores/clip-actions.svelte';
  import type { ClipItem, ImageTextLine, PasteMode } from '$lib/types';
  import EditorShell from '../components/quickbar/EditorShell.svelte';
  import Toolbar, { tools } from './Toolbar.svelte';
  import {
    loadAnnotation,
    saveAnnotation,
    draw,
    imageArea,
    textBounds,
    textFont,
    textStroke,
  } from './canvas';
  import {
    colors,
    bounds,
    bounded,
    inside,
    handles,
    hitTest,
    rectangle,
    pixels,
    resize,
    transform,
    constrain,
    metrics,
    history,
    commit,
    replace,
    undo,
    redo,
    fit,
    toImage,
    toScreen,
    zoom,
    limitPan,
    type Point,
    type Tool,
    type View,
    type Color,
    type TextShape,
    type AnnotationDocument,
  } from './model';

  let {
    item,
    close,
    selectText,
    initialSelection,
  }: {
    item: ClipItem;
    close: () => void;
    selectText: boolean;
    initialSelection?: { rows: number[]; range: ReturnType<typeof imageSelection> | null };
  } = $props();
  const sourceId = untrack(() => item.id);
  let image = $state.raw<HTMLImageElement>();
  const empty: AnnotationDocument = { shapes: [], crop: null };
  let saved = $state.raw(empty);
  let synced = $state(false);
  let timeline = $state.raw(history(empty));
  let draft = $state.raw<AnnotationDocument>();
  const doc = $derived(draft ?? timeline.current);
  let tool = $state<Tool>(untrack(() => (selectText ? 'select' : 'rect')));
  let ocr = $state<ImageTextLayer>();
  let recognized = $state.raw<ImageTextLine[]>([]);
  const initial = untrack(() => (selectText ? initialSelection : undefined));
  let chosen = $state.raw(new Set(initial?.rows));
  let range = $state.raw(initial?.range ?? null);
  let selected = $state(-1);
  let editing = $state<TextShape>();
  const changed = $derived(
    timeline.current !== saved &&
      (timeline.current.shapes.length !== saved.shapes.length ||
        JSON.stringify(timeline.current) !== JSON.stringify(saved))
  );
  const canSave = $derived(changed || (editing && textChanged(editing)));
  let input = $state<HTMLTextAreaElement>();
  let space = $state(false);
  let busy = $state(false);
  let error = $state('');
  let canvas = $state<HTMLCanvasElement>();
  let overlay: HTMLCanvasElement;
  let width = $state(0),
    height = $state(0);
  const full = $derived(image ? imageArea(image) : { x: 0, y: 0, width: 1, height: 1 });
  const area = $derived(tool === 'crop' ? full : (doc.crop ?? full));
  const minimum = $derived(fit(area, width, height));
  let custom = $state.raw<View>();
  const view = $derived(
    custom && custom.scale > minimum.scale ? limitPan(custom, area, width, height) : minimum
  );
  const lines = $derived.by(() => {
    if (!changed) return recognized;
    const source = saved.crop ?? full;
    const masks = doc.shapes.flatMap((shape) => (shape.type === 'mask' ? [shape.rect] : []));
    return recognized.flatMap(({ text, segments }) => {
      const transformed = segments.map((segment) => {
        const x = source.x + source.width * segment.x;
        const y = source.y + source.height * segment.y;
        const right = x + source.width * segment.width;
        const bottom = y + source.height * segment.height;
        if (
          x < area.x ||
          y < area.y ||
          right > area.x + area.width ||
          bottom > area.y + area.height ||
          masks.some(
            (mask) =>
              x < mask.x + mask.width &&
              right > mask.x &&
              y < mask.y + mask.height &&
              bottom > mask.y
          )
        )
          return null;
        return {
          ...segment,
          x: (x - area.x) / area.width,
          y: (y - area.y) / area.height,
          width: (right - x) / area.width,
          height: (bottom - y) / area.height,
        };
      });
      if (transformed.includes(null)) return [];
      return [{ text, segments: transformed.filter((s) => s !== null) }];
    });
  });
  const selectedText = $derived(
    range?.text ??
      [...chosen]
        .sort((a, b) => a - b)
        .map((row) => lines[row]?.text)
        .join('\n')
  );
  const selectionStatus = $derived(
    selectedText
      ? selectionLabel(
          chosen.size ? 'area' : 'character',
          chosen.size || Array.from(selectedText).length,
          i18n.locale === 'zh-CN'
        )
      : ''
  );
  function clearText() {
    ocr?.clearSelection();
    chosen = new Set();
  }
  function selectLine(row: number | null) {
    const next = new Set(row === null ? [] : chosen);
    if (row !== null && !next.delete(row)) next.add(row);
    chosen = next;
  }
  function imageFly(node: HTMLElement) {
    const frame = document.querySelector<HTMLElement>('[data-preview-image]');
    if (
      !frame ||
      frame.dataset.previewImage !== sourceId ||
      prefersReducedMotion.current ||
      !clipboardStore.quickbarOpen
    )
      return { duration: 0 };
    const start = frame.getBoundingClientRect();
    const rect = node.getBoundingClientRect();
    const origin = toScreen(area, view);
    const ratio = start.width / (area.width * view.scale);
    const x = start.left - rect.left - origin.x * ratio;
    const y = start.top - rect.top - origin.y * ratio;
    return {
      duration: motionDuration('slow'),
      easing: cubicOut,
      css: (_t: number, u: number) =>
        `transform-origin:0 0;transform:translate(${x * u}px,${y * u}px) scale(${1 + (ratio - 1) * u})`,
    };
  }
  const { line, font } = $derived(metrics(full));
  const shape = $derived(doc.shapes[selected]);
  const box = $derived(
    tool === 'crop' ? (doc.crop ?? full) : shape && !editing ? bounds(shape, line, measure) : null
  );
  const grips = $derived(
    !box || shape?.type === 'text'
      ? []
      : tool !== 'crop' && shape?.type === 'arrow'
        ? shape.points
        : handles(box, tool === 'crop')
  );
  let pointer = $state.raw<Point>();
  const cursor = $derived.by(() => {
    if (space) return 'grab';
    if (tool === 'select') return view.scale > minimum.scale ? 'grab' : 'default';
    const fallback = tool === 'text' ? 'text' : 'crosshair';
    if (!pointer) return fallback;
    const p = toImage(pointer, view);
    if (!inside(p, area)) return fallback;
    const handle = handleAt(p);
    if (handle >= 0) {
      if (shape?.type === 'arrow') {
        const [a, b] = shape.points;
        const direction = Math.round(Math.atan2(b.y - a.y, b.x - a.x) / (Math.PI / 4));
        return ['ew-resize', 'nwse-resize', 'ns-resize', 'nesw-resize'][(direction + 4) % 4];
      }
      if (handle >= 4) return handle % 2 ? 'ew-resize' : 'ns-resize';
      return handle % 2 ? 'nesw-resize' : 'nwse-resize';
    }
    return tool !== 'crop' && hit(p) >= 0 ? 'move' : fallback;
  });
  let ink = $state<Color>((localStorage.getItem('annotation-color') as Color | null) ?? 'red');
  let cover = $state<Color>((localStorage.getItem('annotation-cover') as Color | null) ?? 'black');
  const activeColor = $derived(editing?.color ?? shape?.color ?? (tool === 'mask' ? cover : ink));
  let drag:
    { pointer: number; start: Point; handle: number; pan?: View; points: Point[] } | undefined;

  $effect(() => {
    void clipboardStore.imageRevision;
    return clipDetails.watchImageText(item.id, true, (lines) => (recognized = lines));
  });

  onMount(() => {
    const surface = overlay;

    let disposed = false;
    let pinchScale = 1;
    function pinch(event: Event) {
      event.preventDefault();
      if (drag) return;
      const gesture = event as MouseEvent & { scale: number };
      if (event.type === 'gesturestart') pinchScale = 1;
      custom = zoom(view, position(gesture), gesture.scale / pinchScale, minimum);
      pinchScale = gesture.scale;
    }
    surface.addEventListener('gesturestart', pinch);
    surface.addEventListener('gesturechange', pinch);
    void loadAnnotation(item.id)
      .then((result) => {
        if (disposed) return;
        synced = result.synced;
        saved = result.document ?? empty;
        timeline = history(saved);
        image = result.image;
      })
      .catch((reason) => {
        if (disposed) return;
        toastStore.add(userError(reason, 'loadContentFailed'), 'error');
        close();
      });
    return () => {
      disposed = true;
      surface.removeEventListener('gesturestart', pinch);
      surface.removeEventListener('gesturechange', pinch);
    };
  });

  function measure(text: TextShape) {
    return textBounds(overlay.getContext('2d')!, text, font);
  }

  function prepare(layer: HTMLCanvasElement) {
    const ratio = window.devicePixelRatio;
    const w = Math.round(width * ratio),
      h = Math.round(height * ratio);
    if (layer.width !== w) layer.width = w;
    if (layer.height !== h) layer.height = h;
    const ctx = layer.getContext('2d')!;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, width, height);
    return ctx;
  }

  function render(original: HTMLImageElement) {
    if (!canvas) return;
    const ctx = prepare(canvas);
    ctx.save();
    ctx.translate(view.x, view.y);
    ctx.scale(view.scale, view.scale);
    ctx.beginPath();
    ctx.rect(area.x, area.y, area.width, area.height);
    ctx.clip();
    draw(ctx, original, editing ? replace(doc, selected, null) : doc);
    ctx.restore();
    const ui = prepare(overlay);
    if (!box) return;
    const { x, y } = toScreen(box, view);
    const w = box.width * view.scale,
      h = box.height * view.scale;
    ui.beginPath();
    ui.rect(x, y, w, h);
    if (tool === 'crop') {
      ui.rect(view.x, view.y, full.width * view.scale, full.height * view.scale);
      ui.fillStyle = 'rgba(0,0,0,.5)';
      ui.fill('evenodd');
      ui.strokeStyle = 'white';
      ui.strokeRect(x, y, w, h);
    } else {
      ui.save();
      ui.setLineDash([4, 3]);
      ui.strokeStyle = '#3274ea';
      ui.strokeRect(x - 2, y - 2, w + 4, h + 4);
      ui.restore();
    }
    ui.fillStyle = 'white';
    ui.strokeStyle = '#3274ea';
    for (const point of grips) {
      const center = toScreen(point, view);
      ui.beginPath();
      ui.arc(center.x, center.y, 4, 0, Math.PI * 2);
      ui.fill();
      ui.stroke();
    }
  }

  $effect(() => {
    const original = image;
    if (!original || !width || !height) return;
    void [view, doc, box, grips, editing, area];
    const frame = requestAnimationFrame(() => render(original));
    return () => cancelAnimationFrame(frame);
  });

  function change(next: AnnotationDocument) {
    timeline = commit(timeline, next);
  }

  function textChanged(text: TextShape) {
    if (!text.text.trim()) return !!shape;
    return shape?.type !== 'text' || text.text !== shape.text || text.color !== shape.color;
  }

  function finishText() {
    if (!editing) return;
    const text = { ...editing };
    editing = undefined;
    const blank = !text.text.trim();
    if (textChanged(text)) change(replace(doc, selected, blank ? null : text));
    if (blank) selected = -1;
  }

  function beginText(text: TextShape) {
    editing = { ...text };
    void tick().then(() => input?.focus());
  }

  function choose(next: Tool) {
    finishText();
    clearText();
    if ((tool === 'crop') !== (next === 'crop')) custom = undefined;
    tool = next;
    selected = -1;
  }

  function paint(color: Color) {
    if (shape?.type === 'mask' || (!shape && tool === 'mask')) {
      cover = color;
      localStorage.setItem('annotation-cover', color);
    } else {
      ink = color;
      localStorage.setItem('annotation-color', color);
    }
    if (editing) editing.color = color;
    else if (shape && shape.color !== color) change(replace(doc, selected, { ...shape, color }));
  }

  function step(forward = false) {
    finishText();
    clearText();
    const next = forward ? redo(timeline) : undo(timeline);
    if (next.current.crop !== timeline.current.crop) custom = undefined;
    timeline = next;
    selected = -1;
  }

  function position(event: MouseEvent) {
    const rect = overlay.getBoundingClientRect();
    return {
      x: ((event.clientX - rect.left) * width) / rect.width,
      y: ((event.clientY - rect.top) * height) / rect.height,
    };
  }

  function handleAt(point: Point) {
    let closest = -1;
    let distance = 8 / view.scale;
    for (const [i, p] of grips.entries()) {
      const d = Math.hypot(p.x - point.x, p.y - point.y);
      if (d <= distance) {
        closest = i;
        distance = d;
      }
    }
    return closest;
  }

  function hit(p: Point) {
    return hitTest(doc.shapes, p, 4 / view.scale, line, measure);
  }

  function down(event: PointerEvent) {
    if (!image || event.button !== 0 || drag || !event.isPrimary) return;
    event.preventDefault();
    finishText();
    overlay.focus({ preventScroll: true });
    const screen = position(event);
    const point = toImage(screen, view);
    if (space || tool === 'select') {
      if (!space && tool === 'select') clearText();
      drag = { pointer: event.pointerId, start: screen, handle: -1, pan: view, points: [] };
    } else {
      const outside = !inside(point, area);
      const start = bounded(point, area);
      const handle = outside ? -1 : handleAt(start);
      if (outside) {
        selected = -1;
        if (tool === 'text') return;
      } else if (tool !== 'crop' && handle < 0) selected = hit(start);
      if (tool === 'text' && selected < 0) {
        selected = doc.shapes.length;
        beginText({ type: 'text', at: start, color: ink, text: '' });
        return;
      }
      drag = { pointer: event.pointerId, start, handle, points: [start] };
    }
    pointer = undefined;
    overlay.setPointerCapture(event.pointerId);
  }

  function move(event: PointerEvent) {
    if (!drag) {
      pointer = position(event);
      return;
    }
    if (drag.pointer !== event.pointerId) return;
    const { start, handle, pan, points } = drag;
    const screen = position(event);
    if (pan) {
      custom = { ...pan, x: pan.x + screen.x - start.x, y: pan.y + screen.y - start.y };
      return;
    }
    let end = bounded(toImage(screen, view), area);
    const base = timeline.current;
    if (tool === 'crop') {
      const rect = handle < 0 ? rectangle(start, end) : resize(base.crop ?? full, handle, end);
      if (!rect.width || !rect.height) {
        draft = undefined;
        return;
      }
      const crop = pixels(rect);
      draft = {
        ...base,
        crop: crop.width === full.width && crop.height === full.height ? null : crop,
      };
    } else if (selected >= 0) {
      const original = base.shapes[selected];
      if (original.type === 'arrow' && handle >= 0) {
        const fixed = original.points[1 - handle];
        if (fixed.x === end.x && fixed.y === end.y) return;
        if (event.shiftKey) end = constrain(fixed, end, 'arrow');
      }
      const next = transform(original, bounds(original, line, measure), handle, start, end, full);
      if ('rect' in next && (!next.rect.width || !next.rect.height)) return;
      draft = replace(base, selected, next);
    } else if (tool === 'pen' || tool === 'arrow') {
      if (end.x === start.x && end.y === start.y && points.length === 1) {
        draft = undefined;
        return;
      }
      if (tool === 'pen') points.push(end);
      if (tool === 'arrow' && event.shiftKey) end = constrain(start, end, 'arrow');
      draft = replace(base, base.shapes.length, {
        type: tool,
        points: tool === 'pen' ? points : [start, end],
        color: ink,
      });
    } else if (tool === 'rect' || tool === 'mask') {
      if (event.shiftKey && tool === 'rect') end = constrain(start, end, 'rect');
      const rect = rectangle(start, end);
      if (!rect.width || !rect.height) {
        draft = undefined;
        return;
      }
      draft = replace(base, base.shapes.length, {
        type: tool,
        rect: tool === 'mask' ? pixels(rect) : rect,
        color: tool === 'mask' ? cover : ink,
      });
    }
  }

  function endDrag(cancel = false) {
    if (!drag) return;
    if (draft && !cancel) {
      if (selected < 0 && tool !== 'crop') selected = draft.shapes.length - 1;
      change(draft);
    }
    if (overlay.hasPointerCapture(drag.pointer)) overlay.releasePointerCapture(drag.pointer);
    draft = undefined;
    drag = undefined;
  }

  function doubleClick(event: MouseEvent) {
    if (tool === 'select') {
      custom = undefined;
      return;
    }
    const p = toImage(position(event), view);
    const index = inside(p, area) ? hit(p) : -1;
    const target = doc.shapes[index];
    if (index < 0) custom = undefined;
    else if (tool !== 'crop' && target.type === 'text') {
      selected = index;
      beginText(target);
    }
  }

  function wheel(event: WheelEvent) {
    event.preventDefault();
    if (drag) return;
    const m = event.deltaMode ? 16 : 1;
    if (event.ctrlKey || event.metaKey)
      custom = zoom(
        view,
        position(event),
        Math.exp(-Math.max(-60, Math.min(60, event.deltaY * m)) * 0.012),
        minimum
      );
    else if (view.scale > minimum.scale) {
      const horizontal = event.shiftKey && !event.deltaX;
      custom = {
        ...view,
        x: view.x - (horizontal ? event.deltaY : event.deltaX) * m,
        y: view.y - (horizontal ? 0 : event.deltaY) * m,
      };
    }
  }

  function zoomCenter(factor: number) {
    custom = zoom(view, { x: width / 2, y: height / 2 }, factor, minimum);
  }

  function key(event: KeyboardEvent) {
    const mod = event.metaKey || event.ctrlKey;
    const name = event.key.toLowerCase();
    const action = quickbarAction(event);
    if (editing) {
      if (name === 'escape') {
        editing = undefined;
        selected = -1;
      } else if (name === 'enter' && !event.shiftKey) finishText();
      else return;
    } else if (name === 'escape' && drag) endDrag(true);
    else if (drag) {
      event.preventDefault();
      return;
    } else if (action === 'resetZoom') custom = undefined;
    else if (mod && ['=', '+', '-'].includes(name)) zoomCenter(name === '-' ? 1 / 1.5 : 1.5);
    else if (action === 'undo') step(false);
    else if (action === 'redo') step(true);
    else if (!mod && /^[1-6]$/.test(name)) choose(tools[Number(name) - 1]);
    else if (action === 'copy') {
      if (!event.repeat) void finish('copy');
    } else if (name === ' ' && !(event.target instanceof HTMLButtonElement)) {
      if (!event.repeat && view.scale === minimum.scale && !canSave) void cancel();
      else space = true;
    } else if (name === 'delete' || name === 'backspace') {
      if (shape) change(replace(doc, selected, null));
      selected = -1;
    } else return;
    event.preventDefault();
  }

  async function cancel() {
    if (canSave) {
      const discard = await confirmStore.ask({
        title: i18n.t.discardChanges,
        cancelLabel: i18n.t.keepEditing,
        confirmLabel: i18n.t.discard,
        destructive: true,
      });
      if (!discard) return;
    }
    close();
  }

  async function finish(mode?: PasteMode) {
    if (busy) return;
    if (!image) {
      close();
      return;
    }
    busy = true;
    error = '';
    endDrag();
    finishText();
    const revision = selectionStore.beginUse();
    const text = tool === 'select' ? selectedText : '';
    try {
      const current = timeline.current;
      let output = item;
      if (changed) {
        const patch = await saveAnnotation(sourceId, image, current);
        clipboardStore.annotationChanged(sourceId, patch);
        if (!overlay?.isConnected) return;
        output = { ...output, ...patch };
        recognized = [];
        clearText();
        range = null;
        saved = current;
      }
      if (mode && selectionStore.isCurrentUse(revision)) {
        const used = text
          ? await clipActions.useDraft(text, mode)
          : await clipActions.useClip(output, mode);
        if (!used) return;
      }
      close();
    } catch (reason) {
      error = userError(reason, 'annotationFailed');
    } finally {
      busy = false;
    }
  }

  export function hasDraft() {
    return !busy && canSave;
  }

  export function hide() {
    confirmStore.cancel();
    space = false;
    selectionStore.cancelUse();
    void finish();
  }
</script>

<svelte:window
  onkeyup={(e) => {
    if (e.key === ' ') space = false;
  }}
  onresize={() => (custom = undefined)}
  onblur={() => {
    space = false;
    if (!clipboardStore.keepOpen) hide();
  }}
/>
<EditorShell
  label={i18n.t.annotate}
  {busy}
  {error}
  ready={!!image}
  disabled={tool === 'select' && !!chosen.size && !selectedText}
  onKey={key}
  onExit={cancel}
  onSave={() => void finish()}
  {canSave}
  onUse={(mode) => void finish(mode)}
>
  <div class="flex h-full flex-col">
    <div
      class="relative min-h-0 flex-1 overflow-hidden"
      role="presentation"
      onwheel={wheel}
      bind:clientWidth={width}
      bind:clientHeight={height}
    >
      {#if image && width && height}
        {@const origin = toScreen(area, view)}
        <div class="pointer-events-none absolute inset-0" in:imageFly|global>
          <div
            class="absolute shadow-md"
            style:left={origin.x + 'px'}
            style:top={origin.y + 'px'}
            style:width={area.width * view.scale + 'px'}
            style:height={area.height * view.scale + 'px'}
          ></div>
          <canvas bind:this={canvas} class="absolute inset-0 size-full" aria-hidden="true"></canvas>
        </div>
      {/if}
      <canvas
        bind:this={overlay}
        tabindex="-1"
        class="absolute inset-0 size-full touch-none outline-none"
        style:cursor
        aria-label={i18n.t.image}
        onpointerdown={down}
        onpointermove={move}
        onpointerleave={() => (pointer = undefined)}
        onpointerup={(e) => {
          if (e.pointerId === drag?.pointer) endDrag();
          pointer = position(e);
        }}
        onpointercancel={(e) => {
          if (e.pointerId === drag?.pointer) endDrag(true);
        }}
        ondblclick={doubleClick}
      ></canvas>
      {#if image && tool === 'select'}
        {@const origin = toScreen(area, view)}
        <div
          class="pointer-events-none absolute"
          inert={space}
          style:left={origin.x + 'px'}
          style:top={origin.y + 'px'}
          style:width={area.width * view.scale + 'px'}
          style:height={area.height * view.scale + 'px'}
        >
          <ImageTextLayer
            bind:this={ocr}
            bind:selection={range}
            {lines}
            selected={chosen}
            onSelect={selectLine}
          />
        </div>
      {/if}
      {#if editing}
        {@const point = toScreen(editing.at, view)}
        {@const stroke = textStroke(editing.color, font * view.scale)}
        {@const padding = Math.ceil(stroke.width / 2)}
        <textarea
          bind:this={input}
          bind:value={editing.text}
          aria-label={i18n.t.annotate}
          rows={editing.text.split('\n').length}
          wrap="off"
          spellcheck="false"
          class="absolute resize-none bg-transparent outline-dashed"
          style:left={point.x - padding + 'px'}
          style:top={point.y - padding + 'px'}
          style:padding={padding + 'px'}
          style:color={colors[editing.color]}
          style:paint-order="stroke fill"
          style:-webkit-text-stroke={stroke.width + 'px ' + stroke.color}
          style:font={textFont(font * view.scale)}
          style:width={Math.max(
            20,
            Math.min(width - point.x, measure(editing).width * view.scale + 16)
          ) + 'px'}></textarea>
      {/if}
      {#if image && !editing}
        {@const zh = i18n.locale === 'zh-CN'}
        <div
          class="absolute right-3 bottom-3 grid gap-px rounded-[11px] bg-card p-[3px] text-[10px] tabular-nums shadow-md"
        >
          <button
            type="button"
            aria-label={zh ? '放大' : 'Zoom in'}
            class="pressable zoom"
            disabled={view.scale >= minimum.scale * 8}
            onclick={() => zoomCenter(1.5)}
          >
            <Plus size={16} />
          </button>
          <button
            type="button"
            aria-label={i18n.t.resetZoom}
            class="pressable zoom"
            onclick={() => (custom = undefined)}
          >
            {#if view.scale === minimum.scale}<Maximize size={15} />{:else}{Math.round(
                (view.scale / minimum.scale) * 100
              )}%{/if}
          </button>
          <button
            type="button"
            aria-label={zh ? '缩小' : 'Zoom out'}
            class="pressable zoom"
            disabled={view.scale === minimum.scale}
            onclick={() => zoomCenter(1 / 1.5)}
          >
            <Minus size={16} />
          </button>
        </div>
      {/if}
      {#if tool === 'mask' && synced}
        <p
          transition:fade
          role="status"
          class="pointer-events-none absolute top-2 left-1/2 -translate-x-1/2 rounded-full border bg-card px-3 py-1 text-xs whitespace-nowrap text-muted-foreground"
        >
          {i18n.t.coverLocal}
        </p>
      {/if}
    </div>
  </div>
  {#snippet tools()}
    <Toolbar
      {tool}
      selectedText={selectionStatus}
      clearSelection={clearText}
      uncrop={doc.crop
        ? () => {
            change({ ...doc, crop: null });
            custom = undefined;
          }
        : undefined}
      color={activeColor}
      canUndo={timeline.past.length > 0}
      {choose}
      {paint}
      canRedo={timeline.future.length > 0}
      {step}
    />
  {/snippet}
</EditorShell>

<style>
  .zoom {
    display: grid;
    place-items: center;
    width: 34px;
    height: 30px;
    border-radius: 8px;
  }
  .zoom:enabled:hover {
    background: var(--qb-hover);
  }
  .zoom:disabled {
    opacity: 0.35;
  }
</style>
