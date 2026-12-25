import type { Settings } from './bindings/Settings';

export type { AccessLevel } from './bindings/AccessLevel';
export type { AccessibilityInfo } from './bindings/AccessibilityInfo';
export type { PermissionPane } from './bindings/PermissionPane';
export type { AnnotationSource } from './bindings/AnnotationSource';
export type { AnnotationUpdate } from './bindings/AnnotationUpdate';
export type { BackupFile } from './bindings/BackupFile';
export type { ClipDetail } from './bindings/ClipDetail';
export type { ClipItem } from './bindings/ClipItem';
export type { CleanupSelection } from './bindings/CleanupSelection';
export type { ImageCleanup } from './bindings/ImageCleanup';
export type { ImagePreview } from './bindings/ImagePreview';
export type { ImageQrState } from './bindings/ImageQrState';
export type { ImageTextLine } from './bindings/ImageTextLine';
export type { ImageTextSegment } from './bindings/ImageTextSegment';
export type { RecentClipsPage } from './bindings/RecentClipsPage';
export type { CopyHistoryCursor } from './bindings/CopyHistoryCursor';
export type { CopyHistoryPage } from './bindings/CopyHistoryPage';
export type { SearchHighlights } from './bindings/SearchHighlights';
export type { PreviewHighlights } from './bindings/PreviewHighlights';
export type { ExportResult } from './bindings/ExportResult';
export type { ImportResult } from './bindings/ImportResult';
export type { EcoPasteSource } from './bindings/EcoPasteSource';
export type { EcoPasteProgress } from './bindings/EcoPasteProgress';
export type { EcoPasteResult } from './bindings/EcoPasteResult';
export type { PasteMode } from './bindings/PasteMode';
export type { PasteProgress } from './bindings/PasteProgress';
export type { PocketAction } from './bindings/PocketAction';
export type { PocketEntry } from './bindings/PocketEntry';
export type { PocketNotice } from './bindings/PocketNotice';
export type { PocketPicture } from './bindings/PocketPicture';
export type { PocketRect } from './bindings/PocketRect';
export type { PocketSend } from './bindings/PocketSend';
export type { PocketState } from './bindings/PocketState';
export type { PocketTarget } from './bindings/PocketTarget';
export type { FileInfo } from './bindings/FileInfo';
export type { RemoteFileInfo } from './bindings/RemoteFileInfo';
export type { RemoteFileStatus } from './bindings/RemoteFileStatus';
export type RemoteFilesProgress = { id: string; received: number; total: number };
export type { Settings } from './bindings/Settings';
export type { PhoneState } from './bindings/PhoneState';
export type { PhoneStatus } from './bindings/PhoneStatus';
export type { PairingCode } from './bindings/PairingCode';
export type { SyncDevice } from './bindings/SyncDevice';
export type { SyncStatus } from './bindings/SyncStatus';
export type { SettingsUpdateResult } from './bindings/SettingsUpdateResult';
export type { StorageUsage } from './bindings/StorageUsage';
export type { UpdateInfo } from './bindings/UpdateInfo';
export type { UpdateProgress } from './bindings/UpdateProgress';
export type { TableLayout } from './bindings/TableLayout';
export type { UseOutcome } from './bindings/UseOutcome';

export type PasteFormat = Settings['pasteFormat'];

export type CopyAction = 'copy' | 'joinLines' | 'cleanLinks';

export type ReorderDirection = 'up' | 'down';

export type ClipFilter = 'all' | 'text' | 'image' | 'files' | 'link';

export type Theme = 'light' | 'dark' | 'light-pink' | 'system';

export type ToastType = 'success' | 'error' | 'info' | 'pin';

export interface Toast {
  dismiss: () => void;
  hold: (paused: boolean) => void;
  id: number;
  message: string;
  type: ToastType;
  undo?: () => void;
  action?: { label: string; run: () => void };
}

export type HighlightSetting = (...labels: string[]) => ((node: HTMLElement) => void) | undefined;

export type SettingsControls = {
  highlight: HighlightSetting;
  settings: Settings;
  save: (
    changes: Partial<Omit<Settings, 'customDataPath' | 'capturePaused' | 'onboardingCompleted'>>
  ) => Promise<void>;
};

export type SettingsTab =
  'general' | 'clipboard' | 'devices' | 'storage' | 'about' | 'shortcuts' | 'phone';
