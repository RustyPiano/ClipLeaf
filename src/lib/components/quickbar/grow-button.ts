import { prefersReducedMotion } from 'svelte/motion';

export function growButton(node: HTMLButtonElement) {
  let width = node.offsetWidth;
  let animation: Animation | undefined;
  let frame = 0;
  const observer = new ResizeObserver(() => {
    if (animation?.playState === 'running') return;
    const next = node.offsetWidth;
    if (!prefersReducedMotion.current && width > 0 && next > width + 3) {
      const previous = width;
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        animation = node.animate([{ width: previous + 'px' }, { width: next + 'px' }], {
          duration: 150,
          easing: 'cubic-bezier(.2,.8,.2,1)',
        });
      });
    }
    width = next;
  });
  observer.observe(node);
  return () => {
    observer.disconnect();
    cancelAnimationFrame(frame);
    animation?.cancel();
  };
}
