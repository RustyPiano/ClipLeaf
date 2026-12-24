import type { ClipDetail, ClipItem } from '../types';

export const MAX_TEXT_DETAIL_BYTES = 1024 * 1024;

type Field = { name: string; automatic?: 'clipboard' | 'date' };
type Part = { text: string; start: number; field?: number };
export type Template = { fields: Field[]; parts: Part[] };

export function parseTemplate(text: string): Template | null {
  const fields: Field[] = [];
  const parts: Part[] = [];
  const indices = new Map<string, number>();
  let start = 0;
  for (const match of text.matchAll(/\{\{([^{}]*)\}\}/gu)) {
    const at = match.index;
    const end = at + match[0].length;
    if (text[at - 1] === '{' || text[end] === '}') continue;
    if (!/^[\p{L}\p{M}\p{N} _-]+$/u.test(match[1])) continue;
    const name = match[1].trim();
    if (!name || [...name].length > 40) continue;
    const lower = name.toLowerCase();
    const key = lower === 'clipboard' || lower === 'date' ? lower : name;
    let field = indices.get(key);
    if (field === undefined) {
      field = fields.length;
      indices.set(key, field);
      const automatic =
        key === '剪贴板' || key === 'clipboard'
          ? 'clipboard'
          : key === '日期' || key === 'date'
            ? 'date'
            : undefined;
      fields.push({ name, automatic });
    }
    if (start < at) parts.push({ text: text.slice(start, at), start });
    parts.push({ text: match[0], start: at, field });
    start = end;
  }
  if (!fields.length) return null;
  if (start < text.length) parts.push({ text: text.slice(start), start });
  return { fields, parts };
}

export function canBeTemplate(item: ClipItem) {
  return item.isPinned && item.contentType === 'text' && item.contentBytes <= MAX_TEXT_DETAIL_BYTES;
}

export function favoriteTemplate(item: ClipItem, full: ClipDetail | null) {
  return canBeTemplate(item) && full && !full.truncated ? parseTemplate(full.text) : null;
}

export function templateValues(template: Template, clipboard: string, today: Date) {
  return template.fields.map(({ name, automatic }) => {
    if (automatic === 'clipboard') return clipboard;
    if (automatic !== 'date') return '';
    return today.toLocaleDateString(name === '日期' ? 'zh-CN' : 'en-US', { dateStyle: 'long' });
  });
}

export const MAX_MERGE_BYTES = 50_000_000;

export function templateFits(template: Template, values: string[]) {
  const encoder = new TextEncoder();
  const widths = values.map((value) => encoder.encode(value).length);
  let remaining = MAX_MERGE_BYTES;
  for (const { text, field } of template.parts) {
    remaining -= field === undefined ? encoder.encode(text).length : widths[field];
    if (remaining < 0) return false;
  }
  return true;
}

export function emptyField(values: string[], warned?: number) {
  if (warned !== undefined) return;
  const index = values.findIndex((value) => !value.trim());
  if (index >= 0) return index;
}

export function fillTemplate(template: Template, values: string[]) {
  return template.parts
    .map(({ text, field }) => (field === undefined ? text : values[field]))
    .join('');
}
