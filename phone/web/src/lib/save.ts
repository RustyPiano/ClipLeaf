import type { Entry } from './types';

export function download({ id, url, name }: Entry) {
  if (!url) throw new Error(`Entry ${id} has no url`);
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
}

export async function save(entries: Entry[]) {
  const files = entries.map(({ blob, name, mime }) => new File([blob!], name, { type: mime }));
  if (!navigator.canShare?.({ files })) {
    entries.forEach(download);
    return;
  }
  try {
    await navigator.share({ files });
  } catch (error) {
    if (!(error instanceof DOMException && error.name === 'AbortError')) throw error;
  }
}
