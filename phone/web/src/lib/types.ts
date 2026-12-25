export type ClosedReason =
  'invalid' | 'used' | 'expired' | 'ended' | 'unreachable' | 'update-computer' | 'reload';

export type LinkState =
  | { kind: 'connecting' }
  | { kind: 'connected'; computer: string }
  | { kind: 'reconnecting'; computer: string }
  | { kind: 'closed'; reason: ClosedReason; computer?: string };

export type EntryKind = 'text' | 'image' | 'file';

export type EntryStatus = 'pending' | 'transferring' | 'paused' | 'done' | 'failed' | 'unavailable';

export interface Entry {
  id: string;
  from: 'computer' | 'phone';
  kind: EntryKind;
  name: string;
  mime: string;
  size: number;
  text?: string;
  transferred: number;
  status: EntryStatus;
  url?: string;
  blob?: Blob;
  at: number;
}

export interface Snapshot {
  state: LinkState;
  entries: Entry[];
}

export interface Session {
  subscribe(run: (snapshot: Snapshot) => void): () => void;
  sendText(text: string): void;
  sendFiles(files: File[]): void;
  retry(id: string): void;
  disconnect(): void;
}
