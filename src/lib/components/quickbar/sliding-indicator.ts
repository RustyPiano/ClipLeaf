export function slidingIndicator(group: HTMLElement) {
  let selected: HTMLElement | undefined;

  function position(animate: boolean) {
    const button = group.querySelector<HTMLElement>('button[aria-pressed="true"]');
    if (!button) return;
    const left = button.offsetLeft;
    const width = button.offsetWidth;
    group.toggleAttribute('data-sliding', animate && !!selected && button !== selected);
    group.style.setProperty('--indicator-x', left + 'px');
    group.style.setProperty('--indicator-width', width + 'px');
    selected = button;
  }

  const resize = new ResizeObserver(() => position(false));
  resize.observe(group);
  for (const button of group.querySelectorAll('button')) resize.observe(button);
  const selection = new MutationObserver(() => position(true));
  selection.observe(group, { subtree: true, attributeFilter: ['aria-pressed'] });
  position(false);
  return () => {
    selection.disconnect();
    resize.disconnect();
  };
}
