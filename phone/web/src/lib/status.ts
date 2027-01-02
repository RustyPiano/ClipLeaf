import type { Entry } from './types';
import { t } from './i18n';

export function progress({ size, transferred }: Entry) {
  return size > 0 ? transferred / size : 0;
}

export function inProgress({ status }: Entry) {
  return status === 'pending' || status === 'transferring' || status === 'paused';
}

export function statusText(entry: Entry, linked: boolean) {
  const ours = entry.from === 'phone';
  switch (entry.status) {
    case 'done':
      return '';
    case 'pending':
      if (!ours) return t.receiving;
      return linked ? t.sending : t.waiting;
    case 'transferring': {
      const label = ours ? t.sending : t.receiving;
      return entry.kind === 'text' ? label : `${label} ${Math.floor(progress(entry) * 100)}%`;
    }
    case 'paused':
      return t.paused;
    case 'failed':
      return ours ? t.sendFailed : t.receiveFailed;
    case 'unavailable':
      return ours ? t.sendFailed : t.resendFromComputer;
  }
}
