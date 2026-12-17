import { invoke } from '@tauri-apps/api/core';
import {
  arrowHead,
  colors,
  metrics,
  pixels,
  type AnnotationDocument,
  type Rect,
  type TextShape,
} from './model';

export async function loadAnnotation(id: string) {
  const { document, original } = await invoke<{
    document: AnnotationDocument | null;
    original: string;
  }>('get_annotation', { id });
  const image = new Image();
  image.src = original;
  await image.decode();
  return { image, document };
}

export function imageArea(image: HTMLImageElement): Rect {
  return { x: 0, y: 0, width: image.naturalWidth, height: image.naturalHeight };
}

export function textFont(size: number) {
  return `600 ${size}px/1.25 system-ui, sans-serif`;
}

export function textBounds(ctx: CanvasRenderingContext2D, shape: TextShape, size: number): Rect {
  ctx.font = textFont(size);
  const lines = shape.text.split('\n');
  let width = 0;
  for (const line of lines) width = Math.max(width, ctx.measureText(line).width);
  return { ...shape.at, width, height: lines.length * size * 1.25 };
}

export function draw(
  ctx: CanvasRenderingContext2D,
  image: HTMLImageElement,
  doc: AnnotationDocument
) {
  const { line, font } = metrics(imageArea(image));
  ctx.drawImage(image, 0, 0);
  ctx.lineWidth = line;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  ctx.font = textFont(font);
  ctx.textBaseline = 'middle';
  for (const shape of doc.shapes) {
    ctx.fillStyle = ctx.strokeStyle = colors[shape.color];
    if ('rect' in shape) {
      const { x, y, width, height } = shape.rect;
      if (shape.type === 'mask') ctx.fillRect(x, y, width, height);
      else ctx.strokeRect(x, y, width, height);
    } else if (shape.type === 'text') {
      shape.text
        .split('\n')
        .forEach((text, i) => ctx.fillText(text, shape.at.x, shape.at.y + (i + 0.5) * font * 1.25));
    } else {
      ctx.beginPath();
      for (const p of shape.points) ctx.lineTo(p.x, p.y);
      if (shape.type === 'arrow') {
        const [a, b] = arrowHead(shape.points, line);
        const tip = shape.points[1];
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(tip.x, tip.y);
        ctx.lineTo(b.x, b.y);
      }
      ctx.stroke();
    }
  }
}

export function composite(image: HTMLImageElement, doc: AnnotationDocument) {
  const area = doc.crop ? pixels(doc.crop) : imageArea(image);
  const canvas = document.createElement('canvas');
  canvas.width = area.width;
  canvas.height = area.height;
  const ctx = canvas.getContext('2d')!;
  ctx.translate(-area.x, -area.y);
  draw(ctx, image, doc);
  return canvas;
}

function thumbnail(source: HTMLCanvasElement | HTMLImageElement) {
  const canvas = document.createElement('canvas');
  const scale = Math.min(1, 240 / source.width, 120 / source.height);
  canvas.width = Math.max(1, Math.round(source.width * scale));
  canvas.height = Math.max(1, Math.round(source.height * scale));
  canvas.getContext('2d')!.drawImage(source, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL();
}

export async function saveAnnotation(id: string, image: HTMLImageElement, doc: AnnotationDocument) {
  if (!doc.shapes.length && !doc.crop) {
    const content = thumbnail(image);
    await invoke('remove_annotation', { id });
    return { content, hasAnnotation: false };
  }
  const canvas = composite(image, doc);
  const content = thumbnail(canvas);
  const png = await new Promise<Blob>((resolve, reject) =>
    canvas.toBlob(
      (blob) => (blob ? resolve(blob) : reject(new Error('PNG encoding failed'))),
      'image/png'
    )
  );
  const json = new TextEncoder().encode(JSON.stringify(doc));
  const body = new Uint8Array(4 + json.length + png.size);
  new DataView(body.buffer).setUint32(0, json.length);
  body.set(json, 4);
  body.set(new Uint8Array(await png.arrayBuffer()), 4 + json.length);
  await invoke('save_annotation', body, { headers: { 'clip-id': id } });
  return { content, hasAnnotation: true };
}
