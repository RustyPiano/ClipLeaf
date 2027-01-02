import type { Entry } from '../types';

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true });
const chunk = 16384;
export const maxFile = 1024 ** 3;
export const maxText = 1024 ** 2;

export interface Pipe {
  read(length: number): Promise<Uint8Array>;
  write(bytes: Uint8Array): Promise<void>;
}

export interface Job {
  entry: Entry;
  blob?: Blob;
  parts: Blob[];
  attempts: number;
}

function number(value: number) {
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setUint32(0, value);
  return bytes;
}

async function readNumber(pipe: Pipe) {
  const bytes = await pipe.read(4);
  return new DataView(bytes.buffer, bytes.byteOffset).getUint32(0);
}

export async function writeJSON(pipe: Pipe, value: unknown, max = 65536) {
  const data = encoder.encode(JSON.stringify(value));
  if (data.length > max) throw new RangeError();
  await pipe.write(number(data.length));
  await pipe.write(data);
}

export async function readJSON(pipe: Pipe) {
  const size = await readNumber(pipe);
  if (!size || size > 65536) throw new RangeError();
  return JSON.parse(decoder.decode(await pipe.read(size)));
}

export class Rejected extends Error {}

async function accepted(pipe: Pipe) {
  if ((await pipe.read(1))[0] !== 1) throw new Rejected();
}

export async function transfer(pipe: Pipe, job: Job, progress: () => void) {
  const { entry, blob, parts } = job;
  const { id, kind, size, mime, name } = entry;
  if (blob) {
    await writeJSON(pipe, { op: 'upload', header: { id, kind, size, mime, name } }, 4096);
    await accepted(pipe);
    entry.transferred = await readNumber(pipe);
    if (entry.transferred > size) throw new RangeError();
  } else {
    await writeJSON(pipe, { op: 'download', id, offset: entry.transferred });
    await accepted(pipe);
  }
  let last = 0;
  while (entry.transferred < size) {
    const start = entry.transferred;
    const end = Math.min(size, start + chunk);
    if (blob) {
      const bytes = new Uint8Array(await blob.slice(start, end).arrayBuffer());
      if (bytes.length !== end - start) throw new Error('Incomplete file');
      await pipe.write(bytes);
    } else {
      const bytes = await pipe.read(end - start);
      parts.push(new Blob([bytes as Uint8Array<ArrayBuffer>]));
    }
    entry.transferred = end;
    if (performance.now() - last >= 80) {
      progress();
      last = performance.now();
    }
  }
  await accepted(pipe);
  if (!blob) {
    const contents = new Blob(parts, { type: mime });
    if (kind === 'text') entry.text = decoder.decode(await contents.arrayBuffer());
    else {
      entry.url = URL.createObjectURL(contents);
      entry.blob = contents;
    }
    entry.status = 'done';
    parts.length = 0;
    await pipe.write(Uint8Array.of(1));
  }
}
