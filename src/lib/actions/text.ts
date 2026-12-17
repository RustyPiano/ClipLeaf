import type { ClipItem } from '$lib/types';

const pad = (n: number) => String(n).padStart(2, '0');

function localDate(date: Date) {
  return [date.getFullYear(), pad(date.getMonth() + 1), pad(date.getDate())].join('-');
}

export function outputName(item: ClipItem, chinese: boolean, jpeg = false) {
  const image = item.contentType === 'image';
  const suffix = image ? (jpeg ? '.jpg' : '.png') : '.txt';
  const label = cleanName(item.label ?? '', 255 - suffix.length);
  if (label)
    return label.toLowerCase().endsWith(suffix)
      ? label.slice(0, -suffix.length) + suffix
      : label + suffix;
  const date = new Date((item.copiedAt ?? item.timestamp) * 1000);
  const title = image ? (chinese ? '截图' : 'Screenshot') : chinese ? '文本' : 'Text';
  const time = pad(date.getHours()) + '.' + pad(date.getMinutes());
  return `${title} ${localDate(date)} ${time}${suffix}`;
}

const newline = /\r\n|[\r\n\u2028\u2029]/;
const latin = /\p{Script=Latin}/u;

export function canJoin(text: string) {
  return /\S[ \t]*(?:\r\n|[\r\n\u2028])[ \t]*\S/.test(text);
}

export function isJsonContainer(text: string) {
  if (!/^\s*[[{]/.test(text)) return false;
  try {
    JSON.parse(text);
    return true;
  } catch (error) {
    if (error instanceof SyntaxError) return false;
    throw error;
  }
}

export function formatJson(text: string, pretty: boolean) {
  const compact = text.replace(/"(?:[^"\\]|\\.)*"|\s+/g, (token) =>
    token.startsWith('"') ? token : ''
  );
  if (!pretty) return compact;
  let indent = '';
  return compact.replace(/"(?:[^"\\]|\\.)*"|\[\]|\{\}|[[\]{}:,]/g, (token) => {
    switch (token) {
      case '[':
      case '{':
        indent += '  ';
        return token + '\n' + indent;
      case ']':
      case '}':
        indent = indent.slice(2);
        return '\n' + indent + token;
      case ',':
        return ',\n' + indent;
      case ':':
        return ': ';
      default:
        return token;
    }
  });
}

export function hasLines(text: string) {
  const match = newline.exec(text);
  return !!match && match.index + match[0].length < text.length;
}

export function transformLines(text: string, sort: boolean) {
  const separator = text.match(newline)![0];
  const lines = text.split(newline);
  const trailing = lines[lines.length - 1] === '';
  if (trailing) lines.pop();
  const result = sort ? lines.sort((a, b) => a.localeCompare(b)) : [...new Set(lines)];
  return result.join(separator) + (trailing ? separator : '');
}

export function hasLatin(text: string) {
  return latin.test(text);
}

export function capitalizeWords(text: string) {
  return text.replace(
    /\p{Script=Latin}[\p{Script=Latin}\p{M}]*(?:['’][\p{Script=Latin}\p{M}]+)*/gu,
    (word) => word.replace(/^\p{Script=Latin}/u, (letter) => letter.toUpperCase())
  );
}

export function timestampDate(text: string) {
  if (!/^(?:\d{10}|\d{13})$/.test(text)) return null;
  const date = new Date(Number(text) * (text.length === 10 ? 1000 : 1));
  const day = localDate(date);
  const time = [date.getHours(), date.getMinutes(), date.getSeconds()].map(pad).join(':');
  return (
    day +
    ' ' +
    time +
    (text.length === 13 ? '.' + String(date.getMilliseconds()).padStart(3, '0') : '')
  );
}

export function fileName(text: string) {
  if (!/^.{1,500}$/su.test(text)) return '';
  return cleanName(text, 255);
}

function cleanName(text: string, limit: number) {
  const name = text
    .replace(/\r\n|[\r\n\u2028\u2029]/g, ' ')
    .replace(/:/g, ' - ')
    .replace(/[<>"/\\|?*\p{Cc}]/gu, '')
    .replace(/ +/g, ' ')
    .replace(/^[\s.]+/, '');
  const encoder = new TextEncoder();
  let bytes = 0;
  let prefix = '';
  for (const char of name) {
    bytes += encoder.encode(char).length;
    if (bytes > limit) {
      const lastSpace = prefix.lastIndexOf(' ');
      if (char !== ' ' && lastSpace > 0) prefix = prefix.slice(0, lastSpace);
      break;
    }
    prefix += char;
  }
  prefix = prefix.replace(/[\s.]+$/g, '');
  return /^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(prefix) ? '' : prefix;
}
