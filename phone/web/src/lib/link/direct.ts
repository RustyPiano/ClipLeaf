import type { Pipe } from './transfer';

class DirectPipe implements Pipe {
  private queue: Uint8Array[] = [];
  private wake?: () => void;
  private drain?: () => void;
  private stopped = false;

  private channel: RTCDataChannel;

  constructor(channel: RTCDataChannel) {
    this.channel = channel;
    channel.binaryType = 'arraybuffer';
    channel.bufferedAmountLowThreshold = 256 * 1024;
    channel.onbufferedamountlow = () => this.drain?.();
    channel.onmessage = (event) => {
      this.queue.push(new Uint8Array(event.data));
      this.wake?.();
    };
  }

  interrupt() {
    this.stopped = true;
    this.wake?.();
    this.drain?.();
  }

  private async wait(key: 'wake' | 'drain') {
    if (this.stopped) throw new Error('Closed');
    const timer = setTimeout(() => this.interrupt(), 30000);
    await new Promise<void>((resolve) => {
      this[key] = resolve;
    });
    clearTimeout(timer);
    this[key] = undefined;
    if (this.stopped) throw new Error('Closed');
  }

  async read(length: number) {
    if (!this.queue.length) await this.wait('wake');
    const data = this.queue.shift();
    if (data?.length !== length) throw new Error('Invalid chunk');
    return data;
  }

  async write(data: Uint8Array) {
    if (this.channel.bufferedAmount > 512 * 1024) await this.wait('drain');
    if (this.stopped || this.channel.readyState !== 'open') throw new Error('Closed');
    this.channel.send(data as Uint8Array<ArrayBuffer>);
  }
}

type Signal = { id: number } & (
  | { type: 'answer'; description: Parameters<RTCPeerConnection['setRemoteDescription']>[0] }
  | { type: 'candidate'; candidate: ReturnType<RTCIceCandidate['toJSON']> }
  | { type: 'failed' }
);

export class Direct {
  pipe?: DirectPipe;
  private pc?: RTCPeerConnection;
  private id = 0;
  private pending: ReturnType<RTCIceCandidate['toJSON']>[] = [];
  private failures = 0;
  private timer?: ReturnType<typeof setTimeout>;
  private stun?: string[];

  private send: (signal: unknown) => void;

  constructor(send: (signal: unknown) => void) {
    this.send = send;
  }

  start(stun: string[]) {
    this.stun = stun;
    if (!this.pc && this.failures < 3) void this.attempt();
  }

  resume() {
    this.failures = 0;
    if (this.stun) this.start(this.stun);
  }

  private async attempt() {
    if (!this.stun || typeof RTCPeerConnection !== 'function') return;
    clearTimeout(this.timer);
    const id = ++this.id;
    const fail = () => this.fail(id);
    this.timer = setTimeout(fail, 15000);
    try {
      const pc = new RTCPeerConnection({ iceServers: [{ urls: this.stun }] });
      this.pc = pc;
      const channel = pc.createDataChannel('clipleaf', { ordered: true });
      const candidates: unknown[] = [];
      let offered = false;
      pc.onicecandidate = ({ candidate }) => {
        if (id !== this.id || !candidate?.candidate) return;
        const signal = { type: 'candidate', id, candidate: candidate.toJSON() };
        if (offered) this.send(signal);
        else candidates.push(signal);
      };
      pc.oniceconnectionstatechange = () => {
        if (['failed', 'disconnected', 'closed'].includes(pc.iceConnectionState)) fail();
      };
      channel.onclose = channel.onerror = fail;
      channel.onopen = () => {
        if (id !== this.id) return;
        if (pc.sctp?.maxMessageSize && pc.sctp.maxMessageSize < 16384) {
          fail();
          return;
        }
        clearTimeout(this.timer);
        this.failures = 0;
        this.pipe = new DirectPipe(channel);
      };
      const offer = await pc.createOffer();
      await pc.setLocalDescription(offer);
      if (id !== this.id) return;
      this.send({ type: 'offer', id, description: offer });
      offered = true;
      candidates.forEach(this.send);
    } catch {
      fail();
    }
  }

  async signal(data: Signal) {
    if (data.id !== this.id || !this.pc) return;
    const pc = this.pc;
    try {
      if (data.type === 'failed') this.fail(data.id);
      else if (data.type === 'answer') {
        await pc.setRemoteDescription(data.description);
        if (pc !== this.pc) return;
        const candidates = this.pending;
        this.pending = [];
        for (const candidate of candidates) await pc.addIceCandidate(candidate);
      } else if (data.type === 'candidate') {
        if (pc.remoteDescription) await pc.addIceCandidate(data.candidate);
        else this.pending.push(data.candidate);
      }
    } catch {
      this.fail(data.id);
    }
  }

  fail(id = this.id) {
    if (id !== this.id) return;
    this.close();
    this.send({ type: 'stop', id });
    if (++this.failures < 3 && this.stun) {
      this.timer = setTimeout(() => void this.attempt(), 1000 * this.failures);
    }
  }

  offline() {
    this.stun = undefined;
    if (!this.pipe) this.close();
  }

  close() {
    ++this.id;
    clearTimeout(this.timer);
    this.pipe?.interrupt();
    this.pipe = undefined;
    this.pc?.close();
    this.pc = undefined;
    this.pending = [];
  }
}
