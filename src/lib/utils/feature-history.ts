import { version } from '../../../package.json';

const editions = [
  { version: '2.10.1', features: ['sequenceKeys', 'tips'] },
  { version: '2.10.0', features: ['menu', 'privacy', 'shortcuts'] },
  { version: '2.9.0', features: ['sequence', 'edit', 'undo', 'retention'] },
  { version: '2.8.0', features: ['links', 'qr', 'photos'] },
  { version: '2.7.0', features: ['join', 'search', 'paths'] },
] as const;

const compare = new Intl.Collator('en', { numeric: true }).compare;

export function featuresSince(previous: string | null, current = version) {
  const available = editions.filter((entry) => compare(entry.version, current) <= 0);
  return previous
    ? available.filter((entry) => compare(entry.version, previous) > 0)
    : available.slice(0, 1);
}

export function recordLaunch(firstLaunch: boolean, current = version) {
  const seen = localStorage.getItem('seen-features');
  const last = localStorage.getItem('last-run-version');
  if (firstLaunch || last !== current) {
    const previous = last ?? (seen === 'quickbar-polish' ? '2.10.0' : '');
    localStorage.setItem('upgrade-from', firstLaunch ? current : previous);
    localStorage.setItem('last-run-version', current);
  }
  return (
    !firstLaunch &&
    seen !== current &&
    featuresSince(localStorage.getItem('upgrade-from'), current).length > 0
  );
}

export function acknowledgeFeatures() {
  localStorage.setItem('seen-features', version);
}
