import { SvelteMap } from 'svelte/reactivity';
import type { Entry } from './types';
import type { Request, Response } from './preview-worker';

export interface Preview {
  ratio?: number;
  url?: string;
  failed?: boolean;
}

export const previews = new SvelteMap<string, Preview>();
export const maxWidth = 280;
export const maxHeight = 352;

const worker = new Worker(new URL('./preview-worker.ts', import.meta.url), { type: 'module' });
const waiting = new Map<string, (blob?: Blob) => void>();

worker.onmessage = ({ data }: MessageEvent<Response>) => {
  waiting.get(data.id)!(data.blob);
  waiting.delete(data.id);
};

function shrink(request: Request) {
  return new Promise<Blob | undefined>((resolve) => {
    waiting.set(request.id, resolve);
    worker.postMessage(request);
  });
}

export function frame(ratio: number) {
  const shown = Math.min(Math.max(ratio, 0.5), 2.5);
  const width = Math.min(maxWidth, maxHeight * shown);
  return { width, height: width / shown };
}

export async function loadPreview({ id, blob, url }: Entry) {
  if (!blob || !url || previews.has(id)) return;
  previews.set(id, {});
  const image = new Image();
  try {
    await new Promise((resolve, reject) => {
      image.onload = resolve;
      image.onerror = reject;
      image.src = url;
    });
  } catch {
    previews.set(id, { failed: true });
    return;
  }
  const { naturalWidth, naturalHeight } = image;
  const ratio = naturalWidth / naturalHeight;
  previews.set(id, { ratio });
  const box = frame(ratio);
  const width = Math.round(Math.min(naturalWidth, Math.max(box.width, box.height * ratio) * 2));
  const small = await shrink({ id, blob, width });
  const preview = new Image();
  preview.src = small ? URL.createObjectURL(small) : url;
  await preview.decode();
  previews.set(id, { ratio, url: preview.src });
}
