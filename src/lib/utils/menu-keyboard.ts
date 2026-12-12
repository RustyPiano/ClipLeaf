export function handleMenuKey(event: KeyboardEvent, root: HTMLElement, close: () => void) {
  if (event.key === 'Escape') {
    event.preventDefault();
    close();
    return;
  }
  if (!['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(event.key)) return;
  event.preventDefault();
  const options = [...root.querySelectorAll<HTMLButtonElement>('[role=menuitem]:enabled')];
  if (!options.length) return;
  const current = options.findIndex((node) => node === document.activeElement);
  let next: number;
  if (event.key === 'Home') next = 0;
  else if (event.key === 'End') next = options.length - 1;
  else if (event.key === 'ArrowDown') next = (current + 1) % options.length;
  else next = current <= 0 ? options.length - 1 : current - 1;
  options[next].focus();
}
