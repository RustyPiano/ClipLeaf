import { expect, test } from 'bun:test';
import { quickbarAction, quickbarLabel, quickbarShortcuts } from '$lib/utils/quickbar-shortcuts';
import { shortcutLabel } from '$lib/utils/shortcut';

test('QuickBar dispatch and shortcut recording recognize every binding and alias', () => {
  for (const [action, shortcuts] of Object.entries(quickbarShortcuts)) {
    for (const shortcut of shortcuts) {
      const parts = shortcut.split('+');
      const key = parts.pop()!;
      for (const mac of [true, false]) {
        const primary = parts.includes('CommandOrControl');
        expect(
          quickbarAction({
            key: key.length === 1 ? key.toLowerCase() : key,
            metaKey: primary && mac,
            ctrlKey: (primary && !mac) || parts.includes('Control'),
            altKey: parts.includes('Alt'),
            shiftKey: parts.includes('Shift'),
          })
        ).toBe(action);
      }
    }
  }
});

test('the entire modifier combination distinguishes favorites, recording and free bindings', () => {
  const event = { key: 'p', metaKey: true, ctrlKey: false, shiftKey: false, altKey: false };
  expect(quickbarAction(event)).toBe('pin');
  expect(quickbarAction({ ...event, key: 'P', shiftKey: true })).toBe('pause');
  expect(quickbarAction({ ...event, key: ',' })).toBe('settings');
  expect(quickbarAction({ ...event, altKey: true })).toBeUndefined();
  expect(quickbarAction({ ...event, key: 'K', shiftKey: true })).toBeUndefined();
  expect(quickbarAction({ ...event, key: 'V', shiftKey: true })).toBeUndefined();
  expect(quickbarAction({ ...event, key: 'Tab' })).toBeUndefined();
  expect(quickbarAction({ ...event, key: 'Tab', metaKey: false, ctrlKey: true })).toBe(
    'switchPanel'
  );
  for (let i = 1; i <= 9; i++) expect(quickbarAction({ ...event, key: String(i) })).toBe('slot');
  expect(quickbarLabel('slot')).toBe(shortcutLabel('CommandOrControl+1–9'));
  expect(quickbarLabel('switchPanel')).toBe(shortcutLabel('CommandOrControl+[ / ]'));
  expect(quickbarLabel('reorder')).toBe(shortcutLabel('CommandOrControl+Shift+↑↓'));
});
