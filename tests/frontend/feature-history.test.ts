import { expect, test } from 'bun:test';
import { recordLaunch } from '../../src/lib/utils/feature-history';

test('QuickBar shows new features on beta upgrades and graduation to stable', () => {
  const original = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  const values = new Map<string, string>();
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => values.set(key, value),
    },
  });
  try {
    expect(recordLaunch(true, '3.0.0-beta.1')).toBe(false);
    expect(recordLaunch(false, '3.0.0-beta.2')).toBe(true);
    expect(recordLaunch(false, '3.0.0-beta.10')).toBe(true);
    expect(recordLaunch(false, '3.0.0')).toBe(true);
    expect(recordLaunch(false, '3.0.0-beta.11')).toBe(false);
  } finally {
    if (original) Object.defineProperty(globalThis, 'localStorage', original);
    else Reflect.deleteProperty(globalThis, 'localStorage');
  }
});
