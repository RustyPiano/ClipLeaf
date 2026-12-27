import { invoke } from '@tauri-apps/api/core';

type UsageEvent =
  | 'search'
  | 'emptySearch'
  | 'imagePreview'
  | 'noticeShown'
  | 'noticeClicked'
  | 'noticeDismissed';

export function recordUsage(event: UsageEvent, id?: string) {
  void invoke('record_usage', { event, id }).catch((error) =>
    console.warn('Could not record usage', error)
  );
}
