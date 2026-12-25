export interface Request {
  id: string;
  blob: Blob;
  width: number;
}

export interface Response {
  id: string;
  blob?: Blob;
}

let queue = Promise.resolve();

async function shrink({ id, blob, width }: Request) {
  const response: Response = { id };
  try {
    const bitmap = await createImageBitmap(blob, { resizeWidth: width, resizeQuality: 'medium' });
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    canvas.getContext('2d')!.drawImage(bitmap, 0, 0);
    bitmap.close();
    const type = /jpe?g|hei[cf]/i.test(blob.type) ? 'image/jpeg' : 'image/png';
    response.blob = await canvas.convertToBlob({ type, quality: 0.85 });
  } catch (error) {
    console.warn(error);
  }
  postMessage(response);
}

onmessage = ({ data }: MessageEvent<Request>) => {
  queue = queue.then(() => shrink(data));
};
