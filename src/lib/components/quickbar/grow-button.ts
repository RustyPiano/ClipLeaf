import { prefersReducedMotion } from 'svelte/motion';

export function growButton(node: HTMLButtonElement) {
  let width = node.offsetWidth;
  let animation: Animation | undefined;
  const observer = new ResizeObserver(() => {
    const next = node.offsetWidth;
    if (next === width) return;
    animation?.cancel();
    if (!prefersReducedMotion.current && width > 0 && next > width + 3) {
      const radius = getComputedStyle(node).borderRadius;
      animation = node.animate(
        [
          { clipPath: `inset(0 0 0 ${next - width}px round ${radius})` },
          { clipPath: `inset(0 round ${radius})` },
        ],
        { duration: 150, easing: 'cubic-bezier(.2,.8,.2,1)' }
      );
    }
    width = next;
  });
  observer.observe(node);
  return () => {
    observer.disconnect();
    animation?.cancel();
  };
}
