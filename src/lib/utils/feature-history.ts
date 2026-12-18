import { version } from '../../../package.json';

const compare = new Intl.Collator('en', { numeric: true }).compare;

export function recordLaunch(firstLaunch: boolean, current = version) {
  const seen = localStorage.getItem('seen-features');
  const last = localStorage.getItem('last-run-version');
  if (firstLaunch || last !== current) {
    const previous = last ?? (seen === 'quickbar-polish' ? '2.10.0' : '');
    localStorage.setItem('upgrade-from', firstLaunch ? current : previous);
    localStorage.setItem('last-run-version', current);
  }
  const previous = localStorage.getItem('upgrade-from');
  return !firstLaunch && seen !== current && (!previous || compare(previous, current) < 0);
}

export function acknowledgeFeatures() {
  localStorage.setItem('seen-features', version);
}
