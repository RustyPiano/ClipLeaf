import { i18n } from '$lib/i18n';
import type { RemoteNotice } from '$lib/stores/clip-details.svelte';
import { userError } from '$lib/utils/user-error';

export function remoteMessage(notice: RemoteNotice, device: string) {
  if (notice.kind === 'error') return userError(notice.error);
  const labels = previewLabels[i18n.locale];
  return notice.kind === 'offline'
    ? i18n.format(labels.offline, { name: device })
    : labels[notice.kind];
}

export const previewLabels = {
  'zh-CN': {
    back: '返回列表',
    pasteSelection: '粘贴已选项',
    copySelection: '复制已选项',
    merge: '{action} {n} 项',
    missing: '文件不可用',
    offline: '「{name}」不在线，联网后可取用',
    deleted: '原电脑上的文件已删除',
    paused: '已暂停，可继续接收',
    interrupted: '传输中断，可继续接收',
    noSpace: '这台电脑空间不足，清理后可重试',
    changed: '复制后有改动',
    resume: '继续',
    transfer: '正在接收',
    file: '文件',
    link: '链接',
    folder: '文件夹',
  },
  en: {
    back: 'Back to list',
    pasteSelection: 'Paste selected item',
    copySelection: 'Copy selected item',
    merge: '{action} · {n}',
    missing: 'File unavailable',
    offline: '{name} is offline. Bring it online to use.',
    deleted: 'Original file was deleted',
    paused: 'Paused. Resume to finish.',
    interrupted: 'Transfer interrupted. Resume to finish.',
    noSpace: 'Not enough space on this computer. Free up space to retry.',
    changed: 'Changed since copying',
    resume: 'Resume',
    transfer: 'Receiving',
    file: 'File',
    link: 'Link',
    folder: 'Folder',
  },
};
