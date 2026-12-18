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

export const CELL_ROW_HEIGHT_REM = 2;

const CJK_OR_WIDE =
  /[\u1100-\u115f\u2e80-\u9fff\uac00-\ud7a3\uf900-\ufaff\ufe10-\ufe6f\uff00-\uff60\uffe0-\uffe6]/;

function charWidth(ch: string) {
  if (ch === '\n' || ch === '\r' || ch === '\t' || ch === ' ') return 4.5;
  if (CJK_OR_WIDE.test(ch)) return 13.2;
  if (/[iIl1!|.,;:'"`]/.test(ch)) return 4.5;
  if (/[MW@#%&]/.test(ch)) return 10.5;
  if (/[A-Z]/.test(ch)) return 8.8;
  return 7.6;
}

export function numberGutterPx(cellCount: number) {
  if (cellCount >= 1000) return 50;
  if (cellCount >= 100) return 42;
  return 34;
}

export function columnWidths(content: Content, numbered: boolean) {
  const { columns, cells, text } = content;
  if (!columns) return [];
  const single = columns === 1;
  const minWidth = single ? (numbered ? 168 : 120) : numbered ? 92 : 68;
  const maxWidth = single ? 320 : 240;
  const chrome = 10 + (numbered ? numberGutterPx(cells.length) : 10) + 14;
  const maxText = maxWidth - chrome;
  const widths = new Array<number>(columns).fill(0);
  for (let i = 0; i < cells.length; i++) {
    const col = i % columns;
    if (widths[col] >= maxText) continue;
    const { start, end } = cells[i];
    let width = 0;
    for (let pos = start; pos < end; pos++) {
      width += charWidth(text[pos]);
      if (width >= maxText) {
        width = maxText;
        break;
      }
    }
    if (width > widths[col]) widths[col] = width;
  }
  return widths.map((width) => Math.round(Math.min(maxWidth, Math.max(minWidth, width + chrome))));
}

export function pointOffset(body: HTMLElement, x: number, y: number) {
  const cell = document.elementFromPoint(x, y)?.closest<HTMLElement>('[role="cell"]');
  if (cell && body.contains(cell)) {
    const rect = cell.getBoundingClientRect();
    y = rect.top + rect.height / 2;
  }
  if (document.caretPositionFromPoint) {
    const point = document.caretPositionFromPoint(x, y);
    return point && textOffset(body, point.offsetNode, point.offset);
  }
  const range = document.caretRangeFromPoint(x, y);
  return range && textOffset(body, range.startContainer, range.startOffset);
}
