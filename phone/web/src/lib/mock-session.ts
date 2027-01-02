import type { ClosedReason, Entry, LinkState, Session, Snapshot } from './types';

const chinese = navigator.language.toLowerCase().startsWith('zh');
const computer = 'MacBook Pro';
const minute = 60_000;

const copy = chinese
  ? {
      meeting: '周四下午三点改到 402 会议室，投影已经调好了。',
      reply: '收到，我把签好的表发过去。',
      form: '报名表.pdf',
      signed: '报名表-已签字.pdf',
      video: '发布会演示.mp4',
      archive: '现场照片.zip',
      sheet: '预算.xlsx',
      address: '上海市徐汇区漕溪北路 88 号 12 楼',
      wifi: '访客网络密码：clipleaf-2026',
      paragraph:
        '发布会流程：九点签到，九点半开场。第一部分介绍新版本的同步和手机互传，第二部分现场演示截图标注和拆分粘贴。演示用的电脑提前连好投影和网络，备用电脑放在讲台右侧。每位讲者控制在十五分钟以内，结束后留五分钟回答问题。',
    }
  : {
      meeting: "Thursday's review moved to 3 PM in room 402. The projector is ready.",
      reply: 'Got it. Sending the signed form now.',
      form: 'Registration.pdf',
      signed: 'Registration-signed.pdf',
      video: 'Launch demo.mp4',
      archive: 'Event photos.zip',
      sheet: 'Budget.xlsx',
      address: '88 Market Street, Floor 12, San Francisco',
      wifi: 'Guest Wi-Fi password: clipleaf-2026',
      paragraph:
        'Launch schedule: check-in at 9:00, opening at 9:30. The first part covers sync and phone transfer, and the second part demos screenshot markup and split paste. Connect the demo computer to the projector and network ahead of time, and keep the backup computer on the right side of the stage. Each speaker has fifteen minutes, followed by five minutes of questions.',
    };

let serial = 0;

function photo(width: number, height: number, hue: number) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const pen = canvas.getContext('2d')!;
  const sky = pen.createLinearGradient(0, 0, 0, height);
  sky.addColorStop(0, `hsl(${hue} 55% 72%)`);
  sky.addColorStop(0.62, `hsl(${hue + 35} 70% 86%)`);
  sky.addColorStop(1, `hsl(${hue + 55} 80% 90%)`);
  pen.fillStyle = sky;
  pen.fillRect(0, 0, width, height);
  pen.fillStyle = `hsl(${hue + 60} 100% 96%)`;
  pen.beginPath();
  pen.arc(width * 0.68, height * 0.42, height * 0.11, 0, Math.PI * 2);
  pen.fill();
  const ridges = [
    { base: 0.62, light: 62, amplitude: 0.1 },
    { base: 0.74, light: 46, amplitude: 0.08 },
    { base: 0.86, light: 32, amplitude: 0.05 },
  ];
  for (const [index, ridge] of ridges.entries()) {
    pen.fillStyle = `hsl(${hue - 10} 28% ${ridge.light}%)`;
    pen.beginPath();
    pen.moveTo(0, height);
    for (let x = 0; x <= width; x += width / 24) {
      const wave = Math.sin(x / (width / (3 + index)) + index * 1.7) * ridge.amplitude;
      pen.lineTo(x, height * (ridge.base + wave));
    }
    pen.lineTo(width, height);
    pen.fill();
  }
  const bytes = atob(canvas.toDataURL('image/jpeg', 0.86).split(',')[1]);
  return new Blob([Uint8Array.from(bytes, (byte) => byte.charCodeAt(0))], { type: 'image/jpeg' });
}

function pdf(title: string): string {
  const stream = `BT /F1 28 Tf 72 760 Td (${title}) Tj ET`;
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>',
    `<< /Length ${stream.length} >>\nstream\n${stream}\nendstream`,
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
  ];
  let body = '%PDF-1.4\n';
  const offsets: number[] = [];
  objects.forEach((object, index) => {
    offsets.push(body.length);
    body += `${index + 1} 0 obj\n${object}\nendobj\n`;
  });
  const table = body.length;
  body += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  body += offsets.map((offset) => `${String(offset).padStart(10, '0')} 00000 n \n`).join('');
  body += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${table}\n%%EOF\n`;
  return URL.createObjectURL(new Blob([body], { type: 'application/pdf' }));
}

function entry(
  fields: Omit<Partial<Entry>, 'transferred'> & Pick<Entry, 'from' | 'kind'>,
  progress = fields.status && fields.status !== 'done' ? 0 : 1
): Entry {
  const size = fields.size ?? new TextEncoder().encode(fields.text ?? '').length;
  return {
    id: `mock-${++serial}`,
    name: '',
    mime: 'text/plain',
    size,
    status: 'done',
    at: Date.now(),
    ...fields,
    transferred: Math.round(size * progress),
  };
}

type Extra = Omit<Partial<Entry>, 'transferred'>;

function text(from: Entry['from'], value: string, extra: Extra = {}): Entry {
  return entry({ from, kind: 'text', text: value, ...extra });
}

function image(
  from: Entry['from'],
  name: string,
  hue: number,
  extra: Extra = {},
  progress?: number,
  [width, height] = [960, 720]
) {
  const blob = name.endsWith('.HEIF')
    ? new Blob([name], { type: 'image/heif' })
    : photo(width, height, hue);
  const url = URL.createObjectURL(blob);
  const { size, type: mime } = blob;
  return entry({ from, kind: 'image', name, mime, size, url, blob, ...extra }, progress);
}

function attachment(
  from: Entry['from'],
  name: string,
  mime: string,
  size: number,
  extra: Extra = {},
  progress?: number
) {
  return entry({ from, kind: 'file', name, mime, size, ...extra }, progress);
}

function connectedEntries(): Entry[] {
  const start = Date.now() - 20 * minute;
  return [
    text('computer', copy.meeting, { at: start }),
    text('phone', copy.reply, { at: start + minute }),
    attachment('computer', copy.form, 'application/pdf', 1_887_437, {
      url: pdf('ClipLeaf sample'),
      at: start + 2 * minute,
    }),
    attachment('phone', copy.signed, 'application/pdf', 1_942_118, { at: start + 6 * minute }),
    image('computer', 'IMG_2048.jpg', 205, { at: start + 8 * minute }),
    image('phone', 'IMG_0193.HEIC', 20, { status: 'transferring', at: start + 9 * minute }, 0.46),
    attachment(
      'phone',
      copy.archive,
      'application/zip',
      12_400_000,
      { status: 'paused', at: start + 10 * minute },
      0.63
    ),
    attachment('phone', copy.sheet, 'application/vnd.ms-excel', 86_016, {
      status: 'failed',
      at: start + 11 * minute,
    }),
    attachment(
      'computer',
      copy.video,
      'video/mp4',
      48_600_000,
      { status: 'transferring', at: start + 12 * minute },
      0.32
    ),
  ];
}

function reconnectingEntries(): Entry[] {
  const start = Date.now() - 8 * minute;
  return [
    text('computer', copy.address, { at: start }),
    image('phone', 'IMG_0201.HEIC', 150, { at: start + minute }),
    attachment(
      'phone',
      copy.archive,
      'application/zip',
      12_400_000,
      { status: 'paused', at: start + 2 * minute },
      0.4
    ),
    text('phone', copy.wifi, { status: 'pending', at: start + 3 * minute }),
  ];
}

function longEntries(): Entry[] {
  const start = Date.now() - 50 * minute;
  const items = [text('computer', Array(6).fill(copy.paragraph).join('\n\n'), { at: start })];
  for (let index = 1; index < 40; index++) {
    const at = start + index * minute;
    const from = index % 3 === 0 ? 'phone' : 'computer';
    if (index % 7 === 0) {
      items.push(
        attachment(from, copy.form, 'application/pdf', 1_887_437, { url: pdf('ClipLeaf'), at })
      );
    } else if (index % 11 === 0) {
      items.push(image(from, `IMG_${2000 + index}.jpg`, index * 23, { at }));
    } else {
      items.push(text(from, `${index}. ${index % 2 ? copy.meeting : copy.wifi}`, { at }));
    }
  }
  items.push(text('phone', Array(3).fill(copy.paragraph).join('\n'), { at: start + 41 * minute }));
  return items;
}

function photoEntries(): Entry[] {
  const portrait: [number, number] = [900, 1200];
  const landscape: [number, number] = [1200, 900];
  return [
    text('computer', copy.meeting),
    ...[205, 150, 20, 280, 330].map((hue, index) =>
      image('computer', `IMG_${4001 + index}.jpg`, hue, {}, 1, index % 2 ? portrait : landscape)
    ),
    image('phone', 'IMG_5001.jpg', 100, {}, 1, portrait),
    image('phone', 'IMG_5002.jpg', 60, {}, 1, landscape),
    text('phone', copy.reply),
    image('computer', 'Screenshot.png', 230, {}, 1, [720, 5200]),
    text('phone', copy.wifi),
    image('phone', 'IMG_5003.jpg', 180, {}, 1, portrait),
    image('phone', 'IMG_5004.jpg', 250, { status: 'transferring' }, 0.46, portrait),
    image('phone', 'IMG_5005.jpg', 310, { status: 'failed' }, 0.2, landscape),
    image('computer', 'IMG_4010.HEIF', 0),
  ];
}

function initial(scenario: string): { state: LinkState; entries: Entry[] } {
  if (scenario.startsWith('closed-')) {
    const reason = scenario.slice('closed-'.length) as ClosedReason;
    return { state: { kind: 'closed', reason, computer }, entries: [] };
  }
  switch (scenario) {
    case 'connected':
      return { state: { kind: 'connected', computer }, entries: connectedEntries() };
    case 'empty':
      return { state: { kind: 'connected', computer }, entries: [] };
    case 'connecting':
      return { state: { kind: 'connecting' }, entries: [] };
    case 'reconnecting':
      return { state: { kind: 'reconnecting', computer }, entries: reconnectingEntries() };
    case 'long':
      return { state: { kind: 'connected', computer }, entries: longEntries() };
    case 'photos':
      return { state: { kind: 'connected', computer }, entries: photoEntries() };
    case 'long-text': {
      const paragraphs = Array.from(
        { length: 400 },
        (_, index) => `${index + 1}. ${copy.paragraph}`
      );
      const entries = [text('computer', paragraphs.join('\n')), text('phone', copy.reply)];
      return { state: { kind: 'connected', computer }, entries };
    }
    default:
      throw new Error(`Unknown mock scenario: ${scenario}`);
  }
}

export function open(hash: string): Session {
  const scenario = new URLSearchParams(hash).get('mock') ?? 'connected';
  let { state, entries } = initial(scenario);
  const listeners = new Set<(snapshot: Snapshot) => void>();
  const moving = new Set(
    state.kind === 'reconnecting'
      ? entries.filter((item) => item.status !== 'done').map((item) => item.id)
      : []
  );
  const arriving = new Map<string, Pick<Entry, 'url' | 'blob'>>();
  let timer = 0;

  const publish = () => {
    for (const listener of listeners) listener({ state, entries });
  };

  const patch = (id: string, change: Partial<Entry>) => {
    entries = entries.map((item) => (item.id === id ? { ...item, ...change } : item));
  };

  const stop = () => {
    clearInterval(timer);
    timer = 0;
  };

  const tick = () => {
    for (const id of moving) {
      const item = entries.find((candidate) => candidate.id === id)!;
      const transferred = Math.min(item.size, item.transferred + Math.max(item.size / 12, 1));
      if (transferred >= item.size) {
        patch(id, { status: 'done', transferred: item.size, ...arriving.get(id) });
        moving.delete(id);
      } else {
        patch(id, { status: 'transferring', transferred });
      }
    }
    if (moving.size === 0) stop();
    publish();
  };

  const run = () => {
    if (!timer && state.kind === 'connected' && moving.size > 0)
      timer = window.setInterval(tick, 120);
  };

  const add = (item: Entry) => {
    if (item.from === 'computer' && item.status !== 'done') {
      const { url, blob } = item;
      arriving.set(item.id, { url, blob });
      item = { ...item, url: undefined, blob: undefined };
    }
    entries = [...entries, item];
    if (item.status !== 'done') moving.add(item.id);
    run();
    publish();
  };

  window.addEventListener('mock:link', (event) => {
    const kind = (event as CustomEvent<string>).detail;
    state =
      kind === 'connected' || kind === 'reconnecting'
        ? { kind, computer }
        : { kind: 'closed', reason: kind as ClosedReason, computer };
    if (state.kind === 'connected') {
      run();
    } else if (state.kind === 'closed') {
      stop();
      entries = entries.map((item) =>
        item.status === 'done' ? item : { ...item, status: 'failed' as const }
      );
    } else {
      stop();
      for (const id of moving) {
        if (entries.find((item) => item.id === id)!.status === 'transferring') {
          patch(id, { status: 'paused' });
        }
      }
    }
    publish();
  });

  window.addEventListener('mock:receive', (event) => {
    const kind = (event as CustomEvent<string>).detail;
    if (kind === 'text') {
      add(text('computer', copy.meeting));
    } else if (kind === 'image') {
      add(image('computer', `IMG_${3000 + serial}.jpg`, 280, { status: 'pending' }));
    } else {
      add(
        attachment('computer', copy.form, 'application/pdf', 1_887_437, {
          url: pdf('ClipLeaf'),
          status: 'pending',
        })
      );
    }
  });

  return {
    subscribe(listener) {
      listeners.add(listener);
      listener({ state, entries });
      return () => listeners.delete(listener);
    },
    sendText(value) {
      add(text('phone', value, { status: 'pending' }));
    },
    sendFiles(files) {
      for (const item of files) {
        const kind = item.type.startsWith('image/') ? 'image' : 'file';
        add(
          entry({
            from: 'phone',
            kind,
            name: item.name,
            mime: item.type,
            size: item.size,
            status: 'pending',
            url: kind === 'image' ? URL.createObjectURL(item) : undefined,
            blob: kind === 'image' ? item : undefined,
          })
        );
      }
    },
    retry(id) {
      patch(id, { status: 'pending', transferred: 0 });
      moving.add(id);
      run();
      publish();
    },
    disconnect() {
      stop();
      moving.clear();
      state = { kind: 'closed', reason: 'ended', computer };
      publish();
    },
  };
}
