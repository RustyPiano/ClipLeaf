import { FORMATS, FORMAT_IDS } from './layout';
import { LANGS, STORIES } from './story';

const params = new URLSearchParams(location.search);

function pick<T extends string>(name: string, allowed: T[]): T {
  const value = params.get(name) ?? allowed[0];
  if (!allowed.includes(value as T)) throw new Error(`Unknown ${name}: ${value}`);
  return value as T;
}

export const lang = pick('lang', LANGS);
const formatId = pick('format', FORMAT_IDS);
export const story = STORIES[lang];
export const format = FORMATS[formatId];
