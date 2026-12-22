import { convertFileSrc } from '@tauri-apps/api/core';

export function clipImageUrl(kind: 'thumb' | 'image', id: string, version: string) {
  return `${convertFileSrc(kind, 'clip')}/${encodeURIComponent(id)}?v=${encodeURIComponent(version)}`;
}
