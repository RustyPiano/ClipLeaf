import {
  defaultView,
  fit,
  limitPan,
  maximumScale,
  toImage,
  toScreen,
  zoom,
  type Insets,
  type Point,
  type Rect,
  type View,
} from '$lib/annotation/model';
import { motionDuration, motionEasing } from '$lib/motion';
import { quickbarAction } from '$lib/utils/quickbar-shortcuts';

type Frame = { area: Rect; insets?: Insets; limit?: number; fillLimit?: number };
type GestureEvent = MouseEvent & { scale: number };

const STEP = 1.5;
const MARGIN = 16;

export class Viewport {
  private frame: () => Frame;
  private locked: () => boolean;
  private node?: HTMLElement;
  private animation?: Animation;
  private request = 0;
  private target = $state.raw<View>();
  private fitted = $state(true);
  private moving = $state.raw<View>();
  width = $state(0);
  height = $state(0);

  private whole = $derived.by(() => {
    const { area, insets, limit } = this.frame();
    return fit(area, this.width, this.height, insets, limit);
  });
  private home = $derived.by(() => {
    const { area, insets, limit, fillLimit } = this.frame();
    return defaultView(area, this.width, this.height, insets, limit, fillLimit);
  });
  private settled = $derived.by(() => {
    const { home, target, width, height } = this;
    if (!target) return home;
    const { area, insets } = this.frame();
    if (!this.fitted) return limitPan(target, area, width, height, insets);
    const center = { x: width / 2, y: height / 2 };
    const origin = toImage(center, target);
    const x = center.x - origin.x * home.scale;
    const y = center.y - origin.y * home.scale;
    return limitPan({ scale: home.scale, x, y }, area, width, height, insets);
  });
  readonly view = $derived(this.moving ?? this.settled);
  readonly zoomed = $derived(this.settled.scale > this.home.scale * 1.001);
  readonly canZoomIn = $derived(this.settled.scale < maximumScale(this.whole));
  readonly canZoomOut = $derived(this.settled.scale > this.whole.scale);
  readonly pannable = $derived.by(() => {
    const { area, insets } = this.frame();
    const { scale } = this.view;
    const start = limitPan(
      { scale, x: Infinity, y: Infinity },
      area,
      this.width,
      this.height,
      insets
    );
    const end = limitPan(
      { scale, x: -Infinity, y: -Infinity },
      area,
      this.width,
      this.height,
      insets
    );
    return start.x - end.x > 0.5 || start.y - end.y > 0.5;
  });

  constructor(frame: () => Frame, locked = () => false) {
    this.frame = frame;
    this.locked = locked;
  }

  attach = (node: HTMLElement) => {
    this.node = node;
    let pinched = 1;
    const wheel = (event: WheelEvent) => {
      const lines = event.deltaMode ? 16 : 1;
      if (event.ctrlKey || event.metaKey) {
        event.preventDefault();
        const delta = Math.max(-60, Math.min(60, event.deltaY * lines));
        this.zoomNow(this.point(event), Math.exp(-delta * 0.012));
      } else if (this.pannable) {
        event.preventDefault();
        const sideways = event.shiftKey && !event.deltaX;
        const x = (sideways ? event.deltaY : event.deltaX) * lines;
        const y = sideways ? 0 : event.deltaY * lines;
        if (!this.locked()) this.pan(this.view, -x, -y);
      }
    };
    const pinch = (event: Event) => {
      event.preventDefault();
      const { scale } = event as GestureEvent;
      if (event.type === 'gesturestart') pinched = 1;
      this.zoomNow(this.point(event as GestureEvent), scale / pinched);
      pinched = scale;
    };
    node.addEventListener('wheel', wheel, { passive: false });
    node.addEventListener('gesturestart', pinch);
    node.addEventListener('gesturechange', pinch);
    return () => {
      this.stop();
      node.removeEventListener('wheel', wheel);
      node.removeEventListener('gesturestart', pinch);
      node.removeEventListener('gesturechange', pinch);
    };
  };

  point(event: MouseEvent): Point {
    const rect = this.node!.getBoundingClientRect();
    return {
      x: ((event.clientX - rect.left) * this.width) / rect.width,
      y: ((event.clientY - rect.top) * this.height) / rect.height,
    };
  }

  pan(from: View, x: number, y: number) {
    const { area, insets } = this.frame();
    const next = { ...from, x: from.x + x, y: from.y + y };
    this.stop();
    this.aim(limitPan(next, area, this.width, this.height, insets));
  }

  step(direction: 1 | -1) {
    const center = { x: this.width / 2, y: this.height / 2 };
    this.glide(zoom(this.settled, center, STEP ** direction, this.whole));
  }

  toggle(point: Point) {
    const { home, settled, whole } = this;
    if (settled.scale !== home.scale) return this.reset();
    const scale = home.scale < 1 ? 1 : home.scale * 2;
    this.glide(zoom(settled, point, scale / settled.scale, whole));
  }

  reset(animate = true) {
    if (animate) return this.glide(undefined);
    this.stop();
    this.target = undefined;
  }

  reveal(rect: Rect) {
    const { settled } = this;
    const { insets = { left: 0, top: 0, right: 0, bottom: 0 } } = this.frame();
    const { x, y } = toScreen(rect, settled);
    const shift = (start: number, size: number, from: number, to: number) => {
      if (start < from || size > to - from) return from - start;
      return Math.min(0, to - size - start);
    };
    const right = this.width - insets.right;
    const bottom = this.height - insets.bottom;
    const dx = shift(x, rect.width * settled.scale, insets.left, right);
    const dy = shift(y, rect.height * settled.scale, insets.top, bottom);
    if (dx || dy) this.glide({ ...settled, x: settled.x + dx, y: settled.y + dy });
  }

  rescale(ratio: number) {
    if (this.target) this.target = { ...this.target, scale: this.target.scale * ratio };
  }

  arrive(from: View, corner: Point) {
    const { scale } = this.home;
    const start = toImage(corner, from);
    this.moving = from;
    this.glide({ scale, x: MARGIN - start.x * scale, y: MARGIN - start.y * scale });
  }

  key(event: KeyboardEvent) {
    const modified = (event.metaKey || event.ctrlKey) && !event.altKey;
    if (quickbarAction(event) === 'resetZoom') this.reset();
    else if (modified && (event.key === '=' || event.key === '+')) this.step(1);
    else if (modified && event.key === '-') this.step(-1);
    else return false;
    event.preventDefault();
    return true;
  }

  private zoomNow(point: Point, factor: number) {
    if (this.locked()) return;
    const from = this.view;
    this.stop();
    this.settle(zoom(from, point, factor, this.whole));
  }

  private settle(target: View | undefined) {
    const { home, whole } = this;
    if (target && target.scale <= whole.scale && home.scale === whole.scale) target = undefined;
    this.aim(target);
  }

  private aim(target: View | undefined) {
    this.fitted = !target || Math.abs(target.scale / this.home.scale - 1) < 0.001;
    this.target = target;
  }

  private glide(target: View | undefined) {
    const from = this.view;
    this.stop();
    this.settle(target);
    const duration = motionDuration('slow');
    const { settled } = this;
    if (!duration || !this.node) return;
    if (from.scale === settled.scale && from.x === settled.x && from.y === settled.y) return;
    const animation = this.node.animate(null, { duration, easing: motionEasing() });
    const advance = () => {
      const progress = animation.effect!.getComputedTiming().progress;
      if (animation.playState === 'finished' || typeof progress !== 'number') return this.stop();
      const to = this.settled;
      this.moving = {
        scale: from.scale + (to.scale - from.scale) * progress,
        x: from.x + (to.x - from.x) * progress,
        y: from.y + (to.y - from.y) * progress,
      };
      this.request = requestAnimationFrame(advance);
    };
    this.animation = animation;
    this.moving = from;
    this.request = requestAnimationFrame(advance);
  }

  stop() {
    cancelAnimationFrame(this.request);
    this.animation?.cancel();
    this.animation = undefined;
    this.moving = undefined;
  }
}
