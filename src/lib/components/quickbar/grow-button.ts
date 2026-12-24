import { motionDuration, motionEasing, motionOff } from '$lib/motion';

export function growButton(node: HTMLButtonElement) {
  let width = node.offsetWidth;
  let animation: Animation | undefined;
  const observer = new ResizeObserver(() => {
    const next = node.offsetWidth;
    if (next === width) return;
    animation?.cancel();
    if (!motionOff() && width > 0 && next > width + 3) {
      const radius = getComputedStyle(node).borderRadius;
      animation = node.animate(
        [
          { clipPath: `inset(0 0 0 ${next - width}px round ${radius})` },
          { clipPath: `inset(0 round ${radius})` },
        ],
        { duration: motionDuration('base'), easing: motionEasing() }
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
