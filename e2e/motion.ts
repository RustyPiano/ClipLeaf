import type { Page } from '@playwright/test';

type Sample = {
  x: number;
  y: number;
  width: number;
  height: number;
  opacity: number;
  content: boolean;
  id: number;
};

type Frame = Record<string, Sample>;
type Film = { frames: Frame[]; turn: number | null };
type Mode = 'smooth' | 'instant' | 'still';
type Options = {
  settle?: number;
  timeout?: number;
  frameMs?: number;
  reverse?: { target: string; height: number; click: string };
};

export async function record(
  page: Page,
  targets: Record<string, string>,
  action: () => Promise<unknown>,
  { settle = 200, timeout = 10000, frameMs = 4, reverse }: Options = {}
): Promise<Film> {
  const session = await page.evaluateHandle(
    async ({ targets, settle, timeout, frameMs, reverse }) => {
      const frames: Frame[] = [];
      const held = new Set<Animation>();
      const seen = new WeakSet<Animation>();
      const ids = new WeakMap<Element, number>();
      let nextId = 1;
      let turn: number | null = null;
      let ended = Infinity;
      let stable = 0;
      let previous = '';
      let raf = 0;
      let observer: ResizeObserver;
      let begin: () => void;
      const ready = new Promise<void>((resolve) => (begin = resolve));
      let complete: (error?: string) => void;
      const result = new Promise<string | undefined>((resolve) => (complete = resolve));
      const { animate } = Element.prototype;
      Element.prototype.animate = function (...args) {
        const animation = animate.apply(this, args);
        if (finite(animation)) hold(animation, 0);
        return animation;
      };
      const mutations = new MutationObserver(holdNew);
      function stalled() {
        stop(
          `Motion recording stalled for ${timeout}ms at frame ${frames.length}, pending: ` +
            (document.getAnimations().filter(finite).map(describe).join('; ') || 'none')
        );
      }
      let timer = setTimeout(stalled, timeout);

      function stop(error?: string) {
        clearTimeout(timer);
        cancelAnimationFrame(raf);
        observer?.disconnect();
        mutations.disconnect();
        Element.prototype.animate = animate;
        for (const animation of held) animation.playbackRate = 1;
        held.clear();
        complete(error);
      }

      function finite(animation: Animation) {
        const timing = animation.effect?.getComputedTiming();
        return (
          timing &&
          Number(timing.duration) > 0 &&
          Number.isFinite(timing.endTime) &&
          animation.playState !== 'finished'
        );
      }

      function describe(animation: Animation) {
        const { target } = animation.effect as KeyframeEffect;
        const name = 'transitionProperty' in animation ? animation.transitionProperty : 'animation';
        const end = animation.effect!.getComputedTiming().endTime;
        return `${name} on ${target?.localName}.${target?.classList} ${animation.currentTime}/${end} ${animation.playState} x${animation.playbackRate}`;
      }

      function hold(animation: Animation, time: number) {
        held.add(animation);
        seen.add(animation);
        animation.playbackRate = 0;
        animation.currentTime = time;
      }

      function holdNew() {
        for (const animation of document.getAnimations().filter(finite))
          if (!seen.has(animation)) hold(animation, 0);
      }

      function delayLeft(animation: Animation) {
        return (animation.effect?.getTiming().delay ?? 0) - Number(animation.currentTime);
      }

      function advance() {
        const active = new Set(document.getAnimations().filter(finite));
        for (const animation of held) {
          if (active.has(animation)) continue;
          if (animation.playState !== 'idle' && delayLeft(animation) > 0) {
            active.add(animation);
          } else {
            animation.playbackRate = 1;
            held.delete(animation);
          }
        }
        const delta = Math.max(frameMs, Math.min(...Array.from(active, delayLeft)));
        for (const animation of active) {
          const time = Number(animation.currentTime);
          if (!held.has(animation)) {
            hold(animation, frames.length && !seen.has(animation) ? 0 : time);
            continue;
          }
          const end = Number(animation.effect!.getComputedTiming().endTime);
          if (time + delta < end) {
            animation.currentTime = time + delta;
          } else {
            held.delete(animation);
            animation.currentTime = end - 0.01;
            animation.playbackRate = 1;
            animation.play();
          }
        }
      }

      function hasContent(node: Element, opacity: number): boolean {
        if (opacity < 0.05 || node.classList.contains('sr-only')) return false;
        const box = node.getBoundingClientRect();
        if (box.width && box.height) {
          if (node instanceof HTMLImageElement) return node.complete && node.naturalWidth > 0;
          if (node.matches('svg,canvas,input,textarea,select')) return true;
          for (const child of node.childNodes) {
            if (child.nodeType === Node.TEXT_NODE && child.textContent?.trim()) return true;
          }
        }
        for (const child of node.children) {
          const style = getComputedStyle(child);
          if (
            style.display !== 'none' &&
            style.visibility === 'visible' &&
            hasContent(child, opacity * Number(style.opacity))
          )
            return true;
        }
        return false;
      }

      function sample(selector: string): Sample {
        const node = document.querySelector(selector);
        if (!node) return { x: 0, y: 0, width: 0, height: 0, opacity: 0, content: false, id: 0 };
        if (!ids.has(node)) ids.set(node, nextId++);
        const { x, y, width, height } = node.getBoundingClientRect();
        let opacity = 1;
        for (let parent: Element | null = node; parent; parent = parent.parentElement) {
          const style = getComputedStyle(parent);
          if (style.visibility !== 'visible' || style.display === 'none') {
            opacity = 0;
            break;
          }
          opacity *= Number(style.opacity);
        }
        return {
          x,
          y,
          width,
          height,
          opacity,
          content: hasContent(node, opacity),
          id: ids.get(node)!,
        };
      }

      function capture() {
        observer.disconnect();
        try {
          const frame: Frame = {};
          for (const [name, selector] of Object.entries(targets)) frame[name] = sample(selector);
          holdNew();
          frames.push(frame);
          if (frames.length === 1) {
            mutations.observe(document, { subtree: true, childList: true, attributes: true });
            begin();
          }
          const state = JSON.stringify(frame);
          if (state !== previous) {
            clearTimeout(timer);
            timer = setTimeout(stalled, timeout);
          }
          stable = state === previous && !held.size ? stable + 1 : 0;
          previous = state;
          if (reverse && turn === null && frame[reverse.target].height >= reverse.height) {
            turn = frames.length - 1;
            document.querySelector<HTMLElement>(reverse.click)!.click();
            stable = 0;
          }
          if (
            stable >= 3 &&
            performance.now() - ended >= settle &&
            !document.getAnimations().some(finite)
          ) {
            stop(reverse && turn === null ? 'Reversal condition never reached' : undefined);
          } else {
            raf = requestAnimationFrame(step);
          }
        } catch (error) {
          stop(String(error));
        }
      }

      function step() {
        try {
          advance();
          observer = new ResizeObserver(capture);
          observer.observe(document.documentElement);
        } catch (error) {
          stop(String(error));
        }
      }
      raf = requestAnimationFrame(step);
      const error = await Promise.race([ready, result]);
      if (error) throw new Error(error);
      return {
        stop,
        async done() {
          const error = await result;
          if (error) throw new Error(error);
          return { frames, turn };
        },
        finish() {
          ended = performance.now();
          stable = 0;
        },
      };
    },
    { targets, settle, timeout, frameMs, reverse }
  );
  try {
    const done = session.evaluate((s) => s.done());
    await Promise.race([done, action()]);
    await session.evaluate((s) => s.finish());
    return await done;
  } finally {
    await session.evaluate((s) => s.stop());
    await session.dispose();
  }
}

export function expectMotion({ frames, turn }: Film, modes: Record<string, Mode>) {
  for (const [name, mode] of Object.entries(modes)) {
    if (!Object.hasOwn(frames[0], name)) throw new Error('Unknown motion target: ' + name);
    const samples = frames.map((frame) => frame[name]);
    function fail(property: keyof Sample, type: string, index: number): never {
      const start = Math.max(0, index - 3);
      const values = samples.slice(start, index + 4).map((sample, i) => {
        const value = sample[property];
        return start + i + '=' + (typeof value === 'number' ? +value.toFixed(4) : value);
      });
      throw new Error(`${name}.${property} ${type} at frame ${index} (${values.join(', ')})`);
    }
    const first = samples.findIndex((s) => s.content);
    const last = samples.findLastIndex((s) => s.content);
    for (let i = first + 1; i < last; i++) {
      if (!samples[i].content) fail('content', 'blank', i);
    }
    const ends = turn === null ? [samples.length - 1] : [turn, samples.length - 1];
    let start = 0;
    for (const end of ends) {
      let change = -1;
      for (const key of ['opacity', 'x', 'y', 'width', 'height', 'id', 'content'] as const) {
        if (mode === 'smooth' && (key === 'id' || key === 'content')) continue;
        const points = [];
        for (let i = start; i <= end; i++) {
          const sample = samples[i];
          const collapsed = key === 'height' && sample.width > 0 && sample.height === 0;
          if (!sample.opacity && !collapsed && !['opacity', 'content', 'id'].includes(key))
            continue;
          points.push({ value: Number(sample[key]), index: i });
        }
        if (points.length < 2) continue;
        const total = points.at(-1)!.value - points[0].value;
        const alpha = key === 'opacity';
        const tolerance = alpha ? 0.02 : 0.5;
        let extreme = points[0].value;
        for (let i = 1; i < points.length; i++) {
          const { value, index } = points[i];
          const delta = Math.abs(value - points[i - 1].value);
          if (mode === 'smooth') {
            extreme = total >= 0 ? Math.max(extreme, value) : Math.min(extreme, value);
            if (Math.abs(value - extreme) > tolerance) fail(key, 'rebound', index);
            if (Math.abs(total) > (alpha ? 0.1 : 2) && delta > Math.abs(total) * 0.35)
              fail(key, 'jump', index);
          }
          if (delta === 0) continue;
          if (mode === 'still') fail(key, 'moved', index);
          if (mode === 'instant' && change !== -1 && change !== index)
            fail(key, 'not instant', index);
          change = index;
        }
      }
      if (mode === 'smooth' && change === -1) fail('opacity', 'never changed', end);
      start = end;
    }
  }
}
