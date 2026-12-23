import Papa from 'papaparse';

export type Span = { start: number; end: number };
export type Content = {
  text: string;
  cells: Span[];
  columns: number;
  blocks?: ReadonlyMap<string, 'heading' | 'bullet'>;
};

const blocks = new Set([
  'DIV',
  'P',
  'LI',
  'UL',
  'OL',
  'SECTION',
  'ARTICLE',
  'HEADER',
  'FOOTER',
  'BLOCKQUOTE',
  'PRE',
  'H1',
  'H2',
  'H3',
  'H4',
  'H5',
  'H6',
  'HR',
  'ADDRESS',
  'ASIDE',
  'MAIN',
  'DL',
  'DT',
  'DD',
  'FIGURE',
  'FIGCAPTION',
]);

function cellText(cell: Element) {
  let text = '';
  let space = false;
  let line = false;
  function visit(node: Node) {
    if (node.nodeType === Node.TEXT_NODE) {
      for (const part of (node.nodeValue ?? '').split(/([ \t\r\n\f]+)/)) {
        if (!part) continue;
        if (/^[ \t\r\n\f]/.test(part)) {
          space = true;
          continue;
        }
        if (text && !text.endsWith('\n')) text += line ? '\n' : space ? ' ' : '';
        text += part.replaceAll('\u00a0', ' ');
        space = line = false;
      }
      return;
    }
    if (
      node.nodeType !== Node.ELEMENT_NODE ||
      ['SCRIPT', 'STYLE', 'TEMPLATE', 'NOSCRIPT'].includes(node.nodeName)
    )
      return;
    if (node.nodeName === 'BR') {
      text += '\n';
      space = line = false;
      return;
    }
    const block = blocks.has(node.nodeName);
    if (block) line = true;
    node.childNodes.forEach(visit);
    if (block) line = true;
  }
  visit(cell);
  return text;
}

function htmlRows(html: string) {
  const doc = new DOMParser().parseFromString('', 'text/html');
  const template = doc.createElement('template');
  template.innerHTML = html;
  const tables = [...template.content.querySelectorAll('table')].filter(
    (table) => !table.parentElement?.closest('table')
  );
  const blocks = new Map<string, 'heading' | 'bullet'>();
  if (tables.length) {
    for (const table of tables) table.remove();
    for (const node of template.content.querySelectorAll('script,style,title,noscript'))
      node.remove();
    if (
      template.content.textContent?.trim() ||
      tables.some((table) => table.caption?.textContent?.trim())
    )
      return null;
  } else {
    for (const node of template.content.querySelectorAll('h1,h2,h3,h4,h5,h6,li')) {
      const value = node.textContent?.trim();
      if (value) blocks.set(value, node.tagName === 'LI' ? 'bullet' : 'heading');
    }
  }
  const rows: (HTMLTableCellElement | null)[][] = [];
  let width = 0;
  for (const table of tables) {
    const source = [...table.rows];
    const grid = source.map((): (HTMLTableCellElement | null)[] => []);
    for (const [y, row] of source.entries()) {
      let x = 0;
      for (const cell of row.cells) {
        while (grid[y][x] !== undefined) x++;
        const bottom = Math.min(source.length, y + (cell.rowSpan || source.length));
        const right = x + cell.colSpan;
        width = Math.max(width, right);
        if (width * (rows.length + source.length) > 1048576)
          throw new RangeError('Table too large');
        for (let r = y; r < bottom; r++) {
          for (let c = x; c < right; c++) grid[r][c] = null;
        }
        grid[y][x] = cell;
        x = right;
      }
    }
    for (const row of grid) rows.push(row);
  }
  return { rows, width, count: tables.length, blocks };
}

export function tableContent(values: string[], columns: number): Content {
  let text = '';
  const cells = values.map((value, index) => {
    if (index) text += index % columns ? '\t' : '\n';
    const start = text.length;
    text += value;
    return { start, end: text.length };
  });
  return { text, cells, columns };
}

export function splitContent(text: string, html: string | null = null): Content {
  const table = html ? htmlRows(html) : null;
  const plain: Content = { text, cells: [], columns: 0, blocks: table?.blocks };
  if (html && !table) return plain;
  if (!table?.count && !text.includes('\t')) return plain;
  if (table?.count && table.rows.length * table.width <= 1) return plain;
  const { data, errors } = Papa.parse<string[]>(text, { delimiter: '\t' });
  while (
    data.length > (table?.rows.length ?? 0) &&
    data.at(-1)?.length === 1 &&
    data.at(-1)?.[0] === ''
  )
    data.pop();
  const columns = data[0]?.length ?? 0;
  const regular = !errors.length && data.every((row) => row.length === columns);
  if (table?.count) {
    if (
      table.count !== 1 ||
      !regular ||
      table.rows.length !== data.length ||
      table.width !== columns
    )
      return tableContent(
        table.rows.flatMap((row) =>
          Array.from({ length: table.width }, (_, i) => (row[i] ? cellText(row[i]) : ''))
        ),
        table.width
      );
    for (const [y, row] of table.rows.entries()) {
      for (const [x, cell] of row.entries()) if (cell === null) data[y][x] = '';
    }
  } else if (!regular || columns < 2) return plain;
  return tableContent(data.flat(), columns);
}

export function trimmed(text: string, start: number, end: number): Span | null {
  const raw = text.slice(start, end);
  const value = raw.trim();
  if (!value) return null;
  start += raw.length - raw.trimStart().length;
  return { start, end: start + value.length };
}

function parts(text: string, separator: RegExp) {
  const ranges: Span[] = [];
  let start = 0;
  for (const match of text.matchAll(separator)) {
    const span = trimmed(text, start, match.index!);
    if (span) ranges.push(span);
    start = match.index! + match[0].length;
  }
  const last = trimmed(text, start, text.length);
  if (last) ranges.push(last);
  return ranges;
}

const punctuation = { comma: /[,，]/g, enumeration: /、/g, semicolon: /[;；]/g, pipe: /\|/g };
export type Mode = 'cells' | 'lines' | keyof typeof punctuation | 'space' | 'manual';

function sameSpans(a: Span[], b: Span[]) {
  return (
    a.length === b.length &&
    a.every((span, i) => span.start === b[i].start && span.end === b[i].end)
  );
}

export function splitModes({ text, cells }: Content) {
  const modes = new Map<Mode, Span[]>();
  const add = (mode: Mode, spans: Span[]) => {
    if (spans.length >= 2 && ![...modes.values()].some((other) => sameSpans(other, spans)))
      modes.set(mode, spans);
  };
  add('cells', cells);
  add('lines', parts(text, /\r\n|[\r\n\u2028\u2029]/g));
  const marks = (Object.keys(punctuation) as (keyof typeof punctuation)[])
    .map((key) => ({ key, spans: parts(text, punctuation[key]) }))
    .filter((mark) => mark.spans.length >= 2)
    .sort((a, b) => b.spans.length - a.spans.length);
  for (const { key, spans } of marks.slice(0, 2)) add(key, spans);
  if (!marks.length && !/[\r\n\u2028\u2029]/.test(text)) add('space', parts(text, /[ \u3000]+/g));
  modes.set('manual', []);
  const initial: Mode = modes.has('cells') ? 'cells' : modes.has('lines') ? 'lines' : 'manual';
  return { modes, initial };
}

export function addSelection(previous: Span[], span: Span) {
  return [...previous.filter((p) => p.end <= span.start || p.start >= span.end), span];
}
