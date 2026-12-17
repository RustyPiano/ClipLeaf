import type { ImageTextLine, ImageTextSegment } from '$lib/types';

type PreviewSegment = ImageTextSegment & { matched: boolean; row: number };

export function imageTextBody(lines: ImageTextLine[]) {
  return lines.map((line) => line.text).join('\n');
}

export function imageTextLayout(lines: ImageTextLine[], ranges: [number, number][] = []) {
  const segments: PreviewSegment[] = [];
  let offset = 0;
  let range = 0;
  for (const [row, line] of lines.entries()) {
    for (const segment of line.segments) {
      const start = offset + segment.start;
      const end = offset + segment.end;
      while (range < ranges.length && ranges[range][1] <= start) range++;
      const matched = range < ranges.length && ranges[range][0] < end;
      segments.push({ ...segment, start, end, matched, row });
    }
    offset += line.text.length + 1;
  }
  return { text: imageTextBody(lines), segments };
}

export function imageTextBands(
  segments: PreviewSegment[],
  included: (segment: PreviewSegment, index: number) => boolean
) {
  const bands: {
    row: number;
    last: number;
    x: number;
    y: number;
    right: number;
    bottom: number;
  }[] = [];
  for (const [index, segment] of segments.entries()) {
    if (!included(segment, index)) continue;
    const { row, x, y } = segment;
    const right = x + segment.width;
    const bottom = y + segment.height;
    const previous = bands.at(-1);
    if (previous && previous.row === row && previous.last === index - 1) {
      previous.last = index;
      previous.x = Math.min(previous.x, x);
      previous.y = Math.min(previous.y, y);
      previous.right = Math.max(previous.right, right);
      previous.bottom = Math.max(previous.bottom, bottom);
    } else {
      bands.push({ row, last: index, x, y, right, bottom });
    }
  }
  return bands;
}

export function imageSelection(
  layout: ReturnType<typeof imageTextLayout>,
  anchor: number,
  focus: number
) {
  const first = Math.min(anchor, focus);
  const last = Math.max(anchor, focus);
  return {
    first,
    last,
    text: layout.text.slice(layout.segments[first].start, layout.segments[last].end),
  };
}

export function imageWord(layout: ReturnType<typeof imageTextLayout>, index: number) {
  const words = new Intl.Segmenter(undefined, { granularity: 'word' }).segment(layout.text);
  const word = words.containing(layout.segments[index].start)!;
  const end = word.index + word.segment.length;
  const inWord = (segment: PreviewSegment) => segment.start < end && segment.end > word.index;
  return imageSelection(
    layout,
    layout.segments.findIndex(inWord),
    layout.segments.findLastIndex(inWord)
  );
}

export function nearestSegment(segments: ImageTextSegment[], rect: DOMRect, x: number, y: number) {
  const px = x - rect.left;
  const py = y - rect.top;
  let best = -1;
  let distance = Infinity;
  for (const [index, segment] of segments.entries()) {
    const left = segment.x * rect.width;
    const top = segment.y * rect.height;
    const dx = Math.max(left - px, px - left - segment.width * rect.width, 0);
    const dy = Math.max(top - py, py - top - segment.height * rect.height, 0);
    const squared = dx * dx + dy * dy;
    if (squared < distance) {
      best = index;
      distance = squared;
      if (!distance) break;
    }
  }
  return best;
}
