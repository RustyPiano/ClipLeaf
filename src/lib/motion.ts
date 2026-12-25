import { prefersReducedMotion } from 'svelte/motion';

type Speed = 'fast' | 'base' | 'slow';
type Curve = '--qb-ease' | '--qb-ease-resize';

const EDGE = 20;
const easings = new Map<string, (t: number) => number>();
let paused = false;

export function pauseMotion(value: boolean) {
  paused = value;
}

function token(name: string) {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

export function motionOff() {
  return paused || prefersReducedMotion.current;
}

export function motionDuration(speed: Speed) {
  if (motionOff()) return 0;
  const value = token('--motion-' + speed);
  return parseFloat(value) * (value.endsWith('ms') ? 1 : 1000);
}

export function motionEasing(curve: Curve = '--qb-ease') {
  return token(curve);
}

function easingFunction(curve: Curve) {
  const easing = motionEasing(curve);
  let run = easings.get(easing);
  if (!run) {
    const effect = new KeyframeEffect(null, null, { duration: 1, fill: 'both', easing });
    const timing = new Animation(effect, null);
    run = (t) => {
      timing.currentTime = t;
      return effect.getComputedTiming().progress!;
    };
    easings.set(easing, run);
  }
  return run;
}

export function resizeDuration(distance: number) {
  if (motionOff()) return 0;
  return Math.round(Math.min(Math.max(170 + distance * 0.3, 180), 300));
}

function leadingSpace(node: HTMLElement) {
  const previous = node.previousElementSibling;
  if (!previous) return 0;
  const parent = getComputedStyle(node.parentElement!);
  if (parent.display.includes('flex')) return parseFloat(parent.rowGap) || 0;
  return node.nextElementSibling ? 0 : parseFloat(getComputedStyle(previous).marginBottom);
}

export function expand(node: HTMLElement, { animate = true }: { animate?: boolean } = {}) {
  if (!animate || motionOff()) return { duration: 0 };
  const style = getComputedStyle(node);
  const height = parseFloat(style.height);
  const border = parseFloat(style.borderTopWidth) + parseFloat(style.borderBottomWidth);
  const lead = leadingSpace(node);
  const top = parseFloat(style.marginTop);
  const sizes = (['padding-top', 'padding-bottom', 'margin-bottom'] as const).map(
    (name) => [name, parseFloat(style.getPropertyValue(name))] as const
  );
  const opacity = parseFloat(style.opacity);
  return {
    duration: resizeDuration(height),
    easing: easingFunction('--qb-ease-resize'),
    css: (t: number, u: number) =>
      [
        'overflow:clip',
        'min-height:0',
        'flex-shrink:0',
        `height:${t * height + u * border}px`,
        `margin-top:${t * top - u * (lead + border)}px`,
        ...sizes.map(([name, size]) => `${name}:${t * size}px`),
        `opacity:${t * opacity}`,
        `mask:linear-gradient(#000 calc(100% - ${EDGE}px),transparent) 0 0 / 100% calc(100% + ${t * EDGE}px) no-repeat`,
      ].join(';'),
  };
}

export function fade(node: HTMLElement, { speed = 'base' }: { speed?: Speed } = {}) {
  const opacity = parseFloat(getComputedStyle(node).opacity);
  return {
    duration: motionDuration(speed),
    css: (t: number) => `opacity:${t * opacity}`,
  };
}

export function fadeAfterLeave(node: HTMLElement) {
  const lead = motionDuration('fast') * 0.8;
  const { duration, css } = fade(node);
  const total = lead + duration;
  return { duration: total, css: (t: number) => css(Math.max(0, (t * total - lead) / duration)) };
}

export function pop(node: HTMLElement, { distance }: { distance: number }) {
  const shrink = node.inert ? 0 : 0.04;
  return {
    duration: motionDuration(node.inert ? 'fast' : 'base'),
    easing: easingFunction('--qb-ease'),
    css: (t: number, u: number) =>
      `opacity:${t};translate:0 ${u * distance}px;scale:${1 - u * shrink}`,
  };
}

export function leaveInPlace(
  node: HTMLElement,
  { align = 'start' }: { align?: 'start' | 'end' } = {}
) {
  const { offsetLeft, offsetTop, offsetWidth, offsetHeight } = node;
  const end = (node.offsetParent as HTMLElement).offsetWidth - offsetLeft - offsetWidth;
  node.ariaHidden = 'true';
  Object.assign(node.style, {
    position: 'absolute',
    left: align === 'start' ? offsetLeft + 'px' : 'auto',
    right: align === 'end' ? end + 'px' : 'auto',
    top: offsetTop + 'px',
    width: offsetWidth + 'px',
    height: offsetHeight + 'px',
    margin: '0',
    pointerEvents: 'none',
  });
  return fade(node, { speed: 'fast' });
}

function isResizing(content: HTMLElement) {
  return content
    .getAnimations({ subtree: true })
    .some(
      ({ effect, playState }) =>
        playState === 'running' &&
        (effect as KeyframeEffect).getKeyframes().some((frame) => 'height' in frame)
    );
}

function boxHeight(node: HTMLElement) {
  return parseFloat(getComputedStyle(node).height);
}

export function followHeight(node: HTMLElement, enabled = () => true) {
  const content = node.firstElementChild as HTMLElement;
  let height = boxHeight(content);
  let animation: Animation | undefined;
  function release() {
    animation?.cancel();
    animation = undefined;
    node.style.removeProperty('overflow');
  }
  function yieldToContent() {
    if (!animation) return;
    if (isResizing(content)) release();
    else requestAnimationFrame(yieldToContent);
  }
  const sizes = new ResizeObserver(() => {
    height = boxHeight(content);
  });
  const changes = new MutationObserver(() => {
    const next = boxHeight(content);
    if (next === height) return;
    const style = getComputedStyle(node);
    const frame = parseFloat(style.borderTopWidth) + parseFloat(style.borderBottomWidth);
    const from = animation?.playState === 'running' ? parseFloat(style.height) : height + frame;
    release();
    height = next;
    const duration = resizeDuration(Math.abs(next + frame - from));
    if (!duration || !enabled() || isResizing(content)) return;
    node.style.overflow = 'clip';
    animation = node.animate([{ height: from + 'px' }, { height: next + frame + 'px' }], {
      duration,
      easing: motionEasing('--qb-ease-resize'),
    });
    animation.onfinish = release;
    requestAnimationFrame(yieldToContent);
  });
  sizes.observe(content);
  changes.observe(content, {
    subtree: true,
    childList: true,
    characterData: true,
    attributeFilter: ['class', 'style'],
  });
  return () => {
    sizes.disconnect();
    changes.disconnect();
    animation?.cancel();
  };
}
