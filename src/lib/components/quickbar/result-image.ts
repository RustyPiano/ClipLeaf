import type { ImagePreview } from '$lib/types';

export type ResultImage = ImagePreview & { element: HTMLImageElement };

export async function decodeResult(preview: ImagePreview, label: string): Promise<ResultImage> {
  const element = new Image();
  element.alt = label;
  element.className = 'max-h-full max-w-full object-contain';
  element.src = preview.url;
  await element.decode();
  return { ...preview, element };
}

export function showResult(image: ResultImage) {
  return (node: HTMLElement) => {
    node.replaceChildren(image.element);
  };
}
