import type { Content, Span } from '$lib/split/model';

export type Unit =
  'line' | 'sentence' | 'paragraph' | 'cell' | 'file' | 'area' | 'format' | 'character';

export function selectionLabel(unit: Unit, count: number, chinese: boolean) {
  if (chinese) {
    const names = {
      line: '行',
      sentence: '句',
      paragraph: '段',
      cell: '格',
      file: '个文件',
      area: '处',
      format: '种格式',
      character: '字',
    };
    return `已选 ${count} ${names[unit]}`;
  }
  return `${count} ${unit}${count === 1 ? '' : 's'} selected`;
}

export function selectionRange(start: number, end: number, columns: number) {
  const selection = new Set<number>();
  const width = columns || 1;
  const first = Math.floor(Math.min(start, end) / width);
  const last = Math.floor(Math.max(start, end) / width);
  const left = Math.min(start % width, end % width);
  const right = Math.max(start % width, end % width);
  for (let row = first; row <= last; row++) {
    for (let col = left; col <= right; col++) selection.add(row * width + col);
  }
  return selection;
}

export function selectedRows(table: Content, indices: number[]) {
  const rows: string[][] = [];
  let previous = -1;
  for (const index of indices) {
    const row = Math.floor(index / table.columns);
    if (row !== previous) rows.push([]);
    const cell = table.cells[index];
    rows[rows.length - 1].push(table.text.slice(cell.start, cell.end));
    previous = row;
  }
  return rows;
}

export function textParts(text: string, sentences: boolean) {
  const parts: Span[] = [];
  let start = 0;
  const boundary = sentences ? /(?:[。！？；!?]+|\.(?=\s|$))\s*/gu : /\r\n?|[\n\u2028\u2029]/gu;
  for (const match of text.matchAll(boundary)) {
    const end = match.index + match[0].length;
    parts.push({ start, end });
    start = end;
    if (parts.length > 10000) return [];
  }
  if (start < text.length) parts.push({ start, end: text.length });
  return parts;
}

export function textSize(text: string) {
  if (text.length > 200) return '';
  const lines = text.split('\n').length;
  let size = 0;
  for (const char of text) size += char.charCodeAt(0) > 255 ? 1 : 0.55;
  if (size > 110 || lines > 5) return '';
  if (size <= 14 && lines === 1) return 'short';
  if (size <= 44 && lines <= 2) return 'medium';
  return 'excerpt';
}

export function colorInk(hex: string) {
  const [r, g, b] = [1, 3, 5].map((index) => {
    const value = parseInt(hex.slice(index, index + 2), 16) / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.179 ? '255 255 255' : '0 0 0';
}
