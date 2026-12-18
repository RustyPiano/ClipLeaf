import { Buffer } from 'node:buffer';
import { randomBytes } from 'node:crypto';
import { crc32, deflateSync } from 'node:zlib';

function chunk(type: string, data: Buffer) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const payload = Buffer.concat([Buffer.from(type), data]);
  const checksum = Buffer.alloc(4);
  checksum.writeUInt32BE(crc32(payload));
  return Buffer.concat([length, payload, checksum]);
}

function image() {
  const signature = Buffer.from('89504e470d0a1a0a', 'hex');
  const header = Buffer.alloc(13);
  header.writeUInt32BE(1000, 0);
  header.writeUInt32BE(1000, 4);
  header[8] = 8;
  const pixels = randomBytes(1001 * 1000);
  for (let i = 0; i < pixels.length; i += 1001) pixels[i] = 0;
  const contents = Buffer.concat([
    signature,
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(pixels)),
  ]);
  const end = chunk('IEND', Buffer.alloc(0));
  const padding = Buffer.alloc(1024 * 1024 - contents.length - end.length - 12, 32);
  padding.write('Comment\0');
  return Buffer.concat([contents, chunk('tEXt', padding), end]);
}

export const samples = [
  { name: '文字.txt', mimeType: 'text/plain', buffer: Buffer.from('互传'.repeat(33) + 'OK') },
  { name: '图片.png', mimeType: 'image/png', buffer: image() },
  { name: '文件.bin', mimeType: 'application/octet-stream', buffer: randomBytes(5 * 1024 * 1024) },
];
