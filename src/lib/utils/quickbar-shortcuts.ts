import { formatShortcut, shortcutLabel } from './shortcut';

export const quickbarShortcuts = {
  settings: ['CommandOrControl+,'],
  pause: ['CommandOrControl+Shift+P'],
  previewShortcut: ['CommandOrControl+Shift+I'],
  moreActions: ['CommandOrControl+K'],
  editContent: ['CommandOrControl+E'],
  actions: ['Shift+F10'],
  copy: ['CommandOrControl+C'],
  switchPanel: [
    'CommandOrControl+[',
    'CommandOrControl+]',
    'Control+Tab',
    'Control+Shift+Tab',
    'Alt+ArrowLeft',
    'Alt+ArrowRight',
  ],
  multiSelectHint: ['Shift+ArrowUp', 'Shift+ArrowDown'],
  reorder: ['CommandOrControl+Shift+ArrowUp', 'CommandOrControl+Shift+ArrowDown'],
  oppositeAction: [
    'CommandOrControl+Enter',
    'CommandOrControl+Alt+Enter',
    'CommandOrControl+Shift+Enter',
    'CommandOrControl+Shift+Alt+Enter',
  ],
  pasteFormat: ['Alt+Enter', 'Shift+Alt+Enter'],
  slot: Array.from({ length: 9 }, (_, index) => `CommandOrControl+${index + 1}`),
  pin: ['CommandOrControl+P'],
  delete: ['CommandOrControl+Backspace', 'CommandOrControl+Delete'],
  save: ['CommandOrControl+S'],
  undo: ['CommandOrControl+Z'],
  redo: ['CommandOrControl+Shift+Z', 'Control+Y'],
  resetZoom: ['CommandOrControl+0'],
};

type Action = keyof typeof quickbarShortcuts;
const bindings = new Map<string, Action>();
for (const action of Object.keys(quickbarShortcuts) as Action[]) {
  for (const shortcut of quickbarShortcuts[action]) bindings.set(shortcut, action);
}

export function quickbarLabel(action: Action) {
  const keys = quickbarShortcuts[action];
  const first = shortcutLabel(keys[0]);
  if (action === 'slot') return first + '–' + formatShortcut(keys[keys.length - 1]).pop();
  if (action === 'switchPanel') return first + ' / ' + formatShortcut(keys[1]).pop();
  if (action === 'reorder' || action === 'multiSelectHint')
    return first + formatShortcut(keys[1]).pop();
  return first;
}

export function quickbarAction(
  event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>
) {
  if (event.metaKey && event.ctrlKey) return;
  const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
  const suffix = (event.shiftKey ? 'Shift+' : '') + (event.altKey ? 'Alt+' : '') + key;
  if (!event.metaKey && !event.ctrlKey) return bindings.get(suffix);
  if (event.ctrlKey) {
    const control = bindings.get('Control+' + suffix);
    if (control) return control;
  }
  return bindings.get('CommandOrControl+' + suffix);
}
