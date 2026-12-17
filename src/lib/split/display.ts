import type { Content, Span } from './model';

type Part = Span & { index?: number; last?: boolean };

export function displayParts(content: Content, spans: Span[]) {
  const ordered = spans
    .map((span, index) => ({ ...span, index }))
    .sort((a, b) => a.start - b.start);
  const chunks = content.columns ? content.cells : [{ start: 0, end: content.text.length }];
  let cursor = 0;
  return chunks.map(({ start, end }) => {
    const parts: Part[] = [];
    while (cursor < ordered.length && ordered[cursor].start < end) {
      const span = ordered[cursor];
      if (span.start > start) parts.push({ start, end: span.start });
      if (span.end > start) {
        parts.push({
          start: Math.max(start, span.start),
          end: Math.min(end, span.end),
          index: span.index,
          last: span.end <= end,
        });
        start = Math.min(end, span.end);
      }
      if (span.end > end) break;
      cursor++;
    }
    if (start < end) parts.push({ start, end });
    return parts;
  });
}

export function textOffset(body: HTMLElement, node: Node, offset: number) {
  const parent = node instanceof Element ? node : node.parentElement;
  const chunk = parent?.closest<HTMLElement>('[data-start]');
  if (!chunk || !body.contains(chunk)) return null;
  const range = document.createRange();
  range.setStart(chunk, 0);
  range.setEnd(node, offset);
  return Number(chunk.dataset.start) + range.toString().length;
}

export function pointOffset(body: HTMLElement, x: number, y: number) {
  if (document.caretPositionFromPoint) {
    const point = document.caretPositionFromPoint(x, y);
    return point && textOffset(body, point.offsetNode, point.offset);
  }
  const range = document.caretRangeFromPoint(x, y);
  return range && textOffset(body, range.startContainer, range.startOffset);
}
