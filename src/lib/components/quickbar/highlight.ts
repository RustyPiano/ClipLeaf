export function createHighlight() {
  let id: string | undefined;
  let top = 0;
  let changedAt = 0;
  return (node: HTMLElement, nextId: string, nextTop: number) => {
    if (nextId !== id) {
      const now = performance.now();
      const near = Math.abs(nextTop - top) <= 200;
      node.toggleAttribute('data-glide', id !== undefined && near && now - changedAt > 100);
      changedAt = now;
    } else if (nextTop !== top) node.removeAttribute('data-glide');
    node.style.transform = `translateY(${nextTop}px)`;
    id = nextId;
    top = nextTop;
  };
}
