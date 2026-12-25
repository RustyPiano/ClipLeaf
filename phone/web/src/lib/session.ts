import type { ClosedReason, Entry, LinkState, Session, Snapshot } from './types';
import { loadRelay, type Connection, type Link } from './link/relay';
import { Direct } from './link/direct';
import {
  type Job,
  maxFile,
  maxText,
  readJSON,
  Rejected,
  transfer,
  writeJSON,
} from './link/transfer';

const idle = 3600000;
const reasons: ClosedReason[] = [
  'invalid',
  'used',
  'expired',
  'ended',
  'update-computer',
  'reload',
  'unreachable',
];

function phoneName() {
  const ua = navigator.userAgent;
  if (/iPad/i.test(ua) || (/Macintosh/i.test(ua) && navigator.maxTouchPoints > 1)) return 'iPad';
  if (/iPhone/i.test(ua)) return 'iPhone';
  if (/Android/i.test(ua)) return 'Android';
  return (document.documentElement.lang || navigator.language).startsWith('zh') ? '手机' : 'Phone';
}

type Header = Pick<Entry, 'id' | 'kind' | 'mime' | 'size' | 'name'>;

type Dial = Awaited<ReturnType<typeof loadRelay>>;

async function notifyEnd(dial: Dial, hash: string, credential: string) {
  for (let attempt = 0; attempt < 3; attempt++) {
    if (attempt) await new Promise((resolve) => setTimeout(resolve, 500 * attempt));
    let timer: ReturnType<typeof setTimeout> | undefined;
    const cancelled = new Promise<void>((resolve) => {
      timer = setTimeout(resolve, 3000);
    });
    try {
      const current = await dial(hash, phoneName(), credential, cancelled);
      current.close(true);
      void current.closed();
      return;
    } catch (error) {
      if (reasons.includes(String(error) as ClosedReason)) return;
    } finally {
      clearTimeout(timer);
    }
  }
}

export function open(hash: string): Session {
  const key = 'clipleaf.phone.' + hash;
  const subscribers = new Set<(value: Snapshot) => void>();
  const jobs = new Map<string, Job>();
  let state: LinkState = { kind: 'connecting' };
  let connection: Connection | undefined;
  let dial: Dial | undefined;
  let signal: Link | undefined;
  let offered = new Set<string>();
  let sending = Promise.resolve();
  let computer: string | undefined;
  let credential: string | undefined;
  let activity = Date.now();
  let cancel: (() => void) | undefined;
  let stopped = false;
  let retry = 0;
  let heartbeat: ReturnType<typeof setInterval> | undefined;
  let pong = 0;
  let binaryBusy = false;
  let textBusy = false;
  const direct = new Direct(sendSignal);
  const activeDirect = new Set<Job>();

  function snapshot(): Snapshot {
    return { state, entries: Array.from(jobs.values(), (job) => ({ ...job.entry })) };
  }

  function publish() {
    const current = snapshot();
    subscribers.forEach((run) => run(current));
  }

  function touch() {
    activity = Date.now();
    if (credential) sessionStorage.setItem(key, JSON.stringify({ credential, activity, computer }));
  }

  function close(reason: ClosedReason, notify = false) {
    if (stopped) return;
    stopped = true;
    clearInterval(heartbeat);
    cancel?.();
    direct.close();
    if (notify && !connection && credential && dial) void notifyEnd(dial, hash, credential);
    connection?.close(notify);
    connection = undefined;
    signal = undefined;
    document.removeEventListener('visibilitychange', resume);
    window.removeEventListener('online', resume);
    window.removeEventListener('pageshow', show);
    network?.removeEventListener('change', resume);
    if (credential && reason !== 'unreachable') sessionStorage.removeItem(key);
    for (const { entry } of jobs.values()) {
      if (entry.status !== 'done') entry.status = 'failed';
    }
    state = { kind: 'closed', reason, computer };
    publish();
  }

  function sendSignal(value: unknown) {
    const link = signal;
    if (!link) return;
    sending = sending
      .then(async () => {
        if (signal === link) await writeJSON(link, value);
      })
      .catch(() => {
        if (signal === link) connection?.close(false);
      });
  }

  function show(event: PageTransitionEvent) {
    if (event.persisted) resume();
  }

  function resume() {
    if (stopped || document.hidden) return;
    if (credential && Date.now() - activity >= idle) {
      close('expired', true);
      return;
    }
    direct.resume();
    retry = 0;
    if (connection) connection.close(false);
    else cancel?.();
  }

  async function listen(link: Link) {
    while (signal === link) {
      const data = await readJSON(link);
      if (signal !== link) return;
      if (data.type === 'hello') direct.start(data.stun);
      else if (data.type === 'offers') {
        offered = new Set((data.items as Header[]).map((header) => header.id));
        for (const [id, job] of jobs) {
          const { entry } = job;
          if (
            entry.from === 'computer' &&
            entry.status !== 'done' &&
            entry.status !== 'unavailable' &&
            !offered.has(id)
          ) {
            jobs.delete(id);
            job.parts.length = 0;
          }
        }
        publish();
        for (const header of data.items as Header[]) {
          const job = jobs.get(header.id);
          if (!job) add(header);
          else if (job.entry.status === 'done' || job.entry.status === 'unavailable') {
            sendSignal({ type: 'receipt', id: header.id, ok: job.entry.status === 'done' });
          }
        }
        pump();
      } else if (data.type === 'pong') pong = Date.now();
      else await direct.signal(data);
    }
  }

  async function online(current: Connection) {
    connection = current;
    computer = current.computer;
    const first = !credential;
    credential = current.credential;
    if (first) touch();
    const closed = current.closed();
    try {
      const link = await current.open(true);
      if (stopped) return;
      signal = link;
      sending = Promise.resolve();
      state = { kind: 'connected', computer };
      publish();
      pump();
      pong = Date.now();
      heartbeat = setInterval(() => {
        if (document.hidden) return;
        if (Date.now() - activity >= idle) close('expired', true);
        else if (Date.now() - pong > 30000) current.close(false);
        else sendSignal({ type: 'ping' });
      }, 10000);
      void listen(link).catch(() => {
        if (signal === link) current.close(false);
      });
      const reason = await closed;
      if (reason === 'ended' || reason === 'expired') close(reason);
    } finally {
      clearInterval(heartbeat);
      signal = undefined;
      offered.clear();
      connection = undefined;
      direct.offline();
      current.close(false);
    }
  }

  async function connect() {
    if (!hash) {
      close('invalid');
      return;
    }
    const stored = sessionStorage.getItem(key);
    if (stored) {
      ({ credential, activity, computer } = JSON.parse(stored));
      if (Date.now() - activity >= idle) {
        close('expired');
        return;
      }
    }
    dial = await loadRelay();
    while (!stopped) {
      if (credential && Date.now() - activity >= idle) {
        close('expired');
        return;
      }
      if (!computer && retry >= 5) {
        close('unreachable');
        return;
      }
      if (document.hidden) {
        await new Promise<void>((resolve) => {
          cancel = resolve;
        });
        continue;
      }
      const cancelled = new Promise<void>((resolve) => {
        cancel = resolve;
      });
      try {
        const current = await dial(hash, phoneName(), credential, cancelled);
        if (stopped) {
          current.close(true);
          return;
        }
        cancel = undefined;
        const started = Date.now();
        await online(current);
        if (Date.now() - started >= 10000) retry = 0;
      } catch (error) {
        if (String(error) === 'cancelled') continue;
        const reason = String(error) as ClosedReason;
        if (reasons.includes(reason)) {
          close(reason);
          return;
        }
      }
      if (stopped) return;
      if (computer) {
        state = { kind: 'reconnecting', computer };
        for (const job of jobs.values()) {
          if (job.entry.status === 'transferring' && !activeDirect.has(job))
            job.entry.status = 'paused';
        }
        publish();
      }
      if (!document.hidden) {
        await new Promise<void>((resolve) => {
          const timer = setTimeout(resolve, Math.min(5000, 400 * 2 ** retry++));
          cancel = () => {
            clearTimeout(timer);
            resolve();
          };
        });
      }
    }
  }

  async function run(job: Job, current: Connection) {
    const { entry } = job;
    const pipe = entry.kind === 'text' ? undefined : direct.pipe;
    if (pipe) activeDirect.add(job);
    entry.status = 'transferring';
    publish();
    let link: Link | undefined;
    try {
      const route = pipe ?? (link = await current.open(false));
      if (stopped || location.hash.slice(1) !== hash) return;
      await transfer(route, job, () => {
        if (!stopped) {
          touch();
          publish();
        }
      });
      if (!jobs.has(entry.id)) {
        if (entry.from === 'computer' && entry.url) URL.revokeObjectURL(entry.url);
        return;
      }
      if (stopped) return;
      entry.status = 'done';
      if (pipe && entry.from === 'computer')
        sendSignal({ type: 'receipt', id: entry.id, ok: true });
      touch();
    } catch (error) {
      if (stopped) return;
      if (pipe && direct.pipe === pipe) direct.fail();
      if (!jobs.has(entry.id)) return;
      if (job.entry.status === 'done') {
        sendSignal({ type: 'receipt', id: entry.id, ok: true });
      } else if (error instanceof Rejected || error instanceof RangeError) {
        entry.status =
          entry.from === 'computer' || error instanceof RangeError ? 'unavailable' : 'failed';
        if (entry.from === 'computer') sendSignal({ type: 'receipt', id: entry.id, ok: false });
      } else if (++job.attempts >= 5) {
        entry.status = 'failed';
      } else {
        entry.status = 'paused';
        if (!pipe && connection === current) current.close(false);
      }
    } finally {
      link?.free();
      activeDirect.delete(job);
      if (entry.kind === 'text') textBusy = false;
      else binaryBusy = false;
      publish();
      if (pipe || entry.status !== 'paused' || connection !== current) pump();
    }
  }

  function pump() {
    if (!connection || !signal || stopped || location.hash.slice(1) !== hash) return;
    for (const job of jobs.values()) {
      const entry = job.entry;
      if (entry.status !== 'pending' && entry.status !== 'paused') continue;
      if (entry.from === 'computer' && !offered.has(entry.id)) continue;
      if (entry.kind === 'text') {
        if (textBusy) continue;
        textBusy = true;
      } else {
        if (binaryBusy) continue;
        binaryBusy = true;
      }
      void run(job, connection);
    }
  }

  function add(header: Header, blob?: Blob, text?: string) {
    if (stopped) return;
    const over = header.size > (header.kind === 'text' ? maxText : maxFile);
    const entry: Entry = {
      ...header,
      text,
      at: Date.now(),
      from: blob ? 'phone' : 'computer',
      transferred: 0,
      status: over ? 'unavailable' : 'pending',
    };
    if (blob && !over && header.kind === 'image') {
      entry.url = URL.createObjectURL(blob);
      entry.blob = blob;
    }
    jobs.set(header.id, { entry, blob, parts: [], attempts: 0 });
    if (!over) touch();
    publish();
    pump();
  }

  const network = (navigator as Navigator & { connection?: EventTarget }).connection;
  document.addEventListener('visibilitychange', resume);
  window.addEventListener('online', resume);
  window.addEventListener('pageshow', show);
  network?.addEventListener('change', resume);
  void connect().catch(() => close('unreachable'));

  return {
    subscribe(run) {
      subscribers.add(run);
      run(snapshot());
      return () => {
        subscribers.delete(run);
      };
    },
    sendText(text) {
      const blob = new Blob([text], { type: 'text/plain' });
      add(
        { id: crypto.randomUUID(), kind: 'text', name: '', size: blob.size, mime: blob.type },
        blob,
        text
      );
    },
    sendFiles(files) {
      for (const file of files) {
        add(
          {
            id: crypto.randomUUID(),
            kind: file.type.startsWith('image/') ? 'image' : 'file',
            name: file.name,
            size: file.size,
            mime: file.type,
          },
          file
        );
      }
    },
    retry(id) {
      const job = jobs.get(id);
      if (!job || stopped || job.entry.status !== 'failed') return;
      job.entry.status = 'pending';
      job.attempts = 0;
      publish();
      pump();
    },
    disconnect() {
      close('ended', true);
    },
  };
}
