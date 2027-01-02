import type { Entry } from './types';

export interface Row {
  id: string;
  from: Entry['from'];
  kind: Entry['kind'];
  entries: Entry[];
}

const watched = ['status', 'transferred', 'text', 'url'] as const;

export function keepEntries(before: Entry[], after: Entry[]) {
  const known = new Map(before.map((entry) => [entry.id, entry]));
  return after.map((entry) => {
    const old = known.get(entry.id);
    return old && watched.every((key) => old[key] === entry[key]) ? old : entry;
  });
}

function arriving({ from, kind, status }: Entry) {
  return from === 'computer' && kind === 'text' && !/done|failed|unavailable/.test(status);
}

export function groupRows(entries: Entry[], before: Row[]) {
  const rows: Row[] = [];
  for (const entry of entries) {
    if (arriving(entry)) continue;
    const { id, from, kind } = entry;
    const last = rows.at(-1);
    if (kind === 'image' && last?.kind === 'image' && last.from === from) last.entries.push(entry);
    else rows.push({ id, from, kind, entries: [entry] });
  }
  const known = new Map(before.map((row) => [row.id, row]));
  return rows.map((row) => {
    const old = known.get(row.id);
    const same =
      old?.entries.length === row.entries.length &&
      old.entries.every((entry, index) => entry === row.entries[index]);
    return same ? old : row;
  });
}
