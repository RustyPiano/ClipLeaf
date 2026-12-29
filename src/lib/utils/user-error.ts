import { error as logError } from '@tauri-apps/plugin-log';
import { i18n } from '$lib/i18n';

export const MERGE_LIMIT_ERROR = 'Merge exceeds the 50 MB content limit';

type MessageKey = keyof typeof i18n.t;

function errorKey(message: string, fallback: MessageKey): MessageKey {
  if (message.startsWith('Failed to download the update:')) return 'downloadUpdateFailed';
  if (message.startsWith('Failed to verify the update:')) return 'verifyUpdateFailed';
  if (message === 'Failed to remove photo location') return 'photoCopyFailed';
  if (message === 'Image exceeds pixel limit') return 'imageTooLarge';
  if (message === 'Merge paste had no text or file clips to merge') return 'mergeUnavailable';
  if (message.includes(MERGE_LIMIT_ERROR)) return 'mergeTooLarge';
  if (message === 'Shortcut requires a modifier or function key') return 'shortcutModifierRequired';
  if (message.startsWith('Invalid shortcut:') || message.startsWith('Failed to register shortcut'))
    return 'shortcutUnavailable';
  if (message === 'Shortcut cannot match another shortcut') return 'shortcutConflict';
  if (message.startsWith('Failed to create clipboard')) return 'clipboardUnavailable';
  if (message.startsWith('Destination already contains ClipLeaf data'))
    return 'migrationFolderInUse';
  if (message === 'Source and destination are the same') return 'migrationSameFolder';
  if (message.startsWith('Destination directory is not writable')) return 'migrationFolderReadOnly';
  if (message.startsWith('trackingExcludedDomains contains an invalid domain'))
    return 'invalidDomain';
  if (message.includes('remote_files_not_ready')) return 'filesNotReady';
  if (message === 'File or folder no longer exists') return 'fileMissing';
  if (message.startsWith('Found a QR code but could not read its content')) return 'qrUnreadable';
  if (message === 'Paste sequence shortcut unavailable') return 'sequenceUnavailable';
  if (message === 'Paste simulation unavailable') return 'simulationUnavailable';
  if (message.includes('Undo exceeds history limit')) return 'undoFull';
  if (message.includes('Unpin exceeds history limit')) return 'unpinLimit';
  if (message.includes('1 MiB safe editing limit')) return 'cannotEditTruncated';
  if (message.startsWith('Content exceeds max text limit')) return 'contentTooLarge';
  if (message === 'Phone disconnected') return 'phoneDisconnected';
  if (message === 'Too large') return 'phoneTooLarge';
  if (message === 'No files' || message === 'Unsupported file') return 'phoneUnsupported';
  return fallback;
}

export function userError(error: unknown, fallback: MessageKey = 'operationFailed'): string {
  const key = errorKey(error instanceof Error ? error.message : String(error), fallback);
  void logError(key).catch(() => console.error(key));
  return i18n.t[key];
}
