import { error as logError } from '@tauri-apps/plugin-log';
import { i18n } from '$lib/i18n';

export function userError(error: unknown, fallback = i18n.t.operationFailed): string {
  const message = error instanceof Error ? error.message : String(error);
  void logError(message).catch((loggingError) => console.error(message, loggingError));
  const t = i18n.t;
  if (message === 'Merge paste had no text or file clips to merge') return t.mergeUnavailable;
  if (message.includes('Merge exceeds the 50 MB content limit')) return t.mergeTooLarge;
  if (message.startsWith('Failed to register shortcut')) return t.shortcutUnavailable;
  if (message.startsWith('Pinned shortcut cannot match')) return t.shortcutConflict;
  if (message.startsWith('Failed to create clipboard')) return t.clipboardUnavailable;
  if (message.startsWith('Destination already contains ClipLeaf data'))
    return t.migrationFolderInUse;
  if (message === 'Source and destination are the same') return t.migrationSameFolder;
  if (message.startsWith('Destination directory is not writable')) return t.migrationFolderReadOnly;
  if (message.startsWith('trackingExcludedDomains contains an invalid domain'))
    return t.invalidDomain;
  if (message === 'File or folder no longer exists') return t.fileMissing;
  if (message.startsWith('Found a QR code but could not read its content')) return t.qrUnreadable;
  if (message.startsWith('Content exceeds max text limit')) return t.contentTooLarge;
  return fallback;
}
