import type { AnnotationSource, AnnotationUpdate } from '$lib/types';
import { invoke } from '@tauri-apps/api/core';
import {
  arrowGeometry,
  colors,
  metrics,
  pixels,
  type AnnotationDocument,
  type Color,
  type Rect,
  type TextShape,
} from './model';

export async function loadAnnotation(id: string) {
  const { document, original, synced } = await invoke<AnnotationSource>('get_annotation', { id });
  const image = new Image();
  image.src = original;
  await image.decode();
  const saved: AnnotationDocument | null = document === null ? null : JSON.parse(document);
  return { image, document: saved, synced };
}

export function imageArea(image: HTMLImageElement): Rect {
  return { x: 0, y: 0, width: image.naturalWidth, height: image.naturalHeight };
}

export function textFont(size: number) {
  return `600 ${size}px/1.25 system-ui, sans-serif`;
}

export function textStroke(color: Color, size: number) {
  return { color: color === 'yellow' ? 'rgba(0,0,0,0.75)' : '#fff', width: size * 0.14 };
}

export function textBounds(ctx: CanvasRenderingContext2D, shape: TextShape, size: number): Rect {
  ctx.font = textFont(size);
  ctx.textBaseline = 'middle';
  const lines = shape.text.split('\n');
  const pad = textStroke(shape.color, size).width / 2;
  const height = size * 1.25;
  let left = 0,
    right = 0,
    top = 0,
    bottom = lines.length * height;
  lines.forEach((line, i) => {
    const m = ctx.measureText(line);
    const y = (i + 0.5) * height;
    left = Math.min(left, -m.actualBoundingBoxLeft);
    right = Math.max(right, m.width, m.actualBoundingBoxRight);
    top = Math.min(top, y - m.actualBoundingBoxAscent);
    bottom = Math.max(bottom, y + m.actualBoundingBoxDescent);
  });
  return {
    x: shape.at.x + left - pad,
    y: shape.at.y + top - pad,
    width: right - left + 2 * pad,
    height: bottom - top + 2 * pad,
  };
}

export function draw(
  ctx: CanvasRenderingContext2D,
  image: HTMLImageElement,
  doc: AnnotationDocument
) {
  const { line, font } = metrics(imageArea(image));
  ctx.drawImage(image, 0, 0);
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  ctx.font = textFont(font);
  ctx.textBaseline = 'middle';
  for (const shape of doc.shapes) {
    ctx.lineWidth = line;
    ctx.fillStyle = ctx.strokeStyle = colors[shape.color];
    if ('rect' in shape) {
      const { x, y, width, height } = shape.rect;
      if (shape.type === 'mask') ctx.fillRect(x, y, width, height);
      else ctx.strokeRect(x, y, width, height);
    } else if (shape.type === 'text') {
      const stroke = textStroke(shape.color, font);
      ctx.lineWidth = stroke.width;
      ctx.strokeStyle = stroke.color;
      shape.text.split('\n').forEach((text, i) => {
        const y = shape.at.y + (i + 0.5) * font * 1.25;
        ctx.strokeText(text, shape.at.x, y);
        ctx.fillText(text, shape.at.x, y);
      });
    } else if (shape.type === 'arrow') {
      const { points, radius } = arrowGeometry(shape.points, line);
      if (!radius) continue;
      ctx.beginPath();
      for (const p of points) ctx.lineTo(p.x, p.y);
      ctx.closePath();
      ctx.lineWidth = radius * 2;
      ctx.stroke();
      ctx.fill();
    } else {
      ctx.beginPath();
      for (const p of shape.points) ctx.lineTo(p.x, p.y);
      ctx.stroke();
    }
  }
}

function composite(image: HTMLImageElement, doc: AnnotationDocument) {
  const area = doc.crop ? pixels(doc.crop) : imageArea(image);
  const canvas = document.createElement('canvas');
  canvas.width = area.width;
  canvas.height = area.height;
  const ctx = canvas.getContext('2d')!;
  ctx.translate(-area.x, -area.y);
  draw(ctx, image, doc);
  return canvas;
}

export function removeAnnotation(id: string) {
  return invoke<AnnotationUpdate>('remove_annotation', { id });
}

export async function saveAnnotation(id: string, image: HTMLImageElement, doc: AnnotationDocument) {
  if (!doc.shapes.length && !doc.crop) return removeAnnotation(id);
  const canvas = composite(image, doc);
  const { width, height } = canvas;
  const { data } = canvas.getContext('2d')!.getImageData(0, 0, width, height);
  const json = new TextEncoder().encode(JSON.stringify(doc));
  const body = new Uint8Array(12 + json.length + data.byteLength);
  const header = new DataView(body.buffer);
  header.setUint32(0, json.length);
  header.setUint32(4, width);
  header.setUint32(8, height);
  body.set(json, 12);
  body.set(data, 12 + json.length);
  return invoke<AnnotationUpdate>('save_annotation', body, { headers: { 'clip-id': id } });
}
