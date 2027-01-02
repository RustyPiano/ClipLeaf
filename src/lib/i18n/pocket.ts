import type { Locale } from '$lib/i18n';
import type { PocketNotice, PocketSend, PocketState } from '$lib/types';

const plural = (count: number, word: string) => count + ' ' + word + (count === 1 ? '' : 's');

const zh = {
  name: '口袋',
  empty: '拖到这里',
  intro: '先放进来，再一起拖走',
  introTip: '右键可选“不再弹出”',
  disable: '不再弹出',
  disableNote: '可在设置里重新打开',
  cancelSend: '取消发送',
  closesForGood: () => '收起后不再弹出',
  release: '松手放入',
  close: '关闭',
  copy: '复制',
  remove: '移除',
  copied: () => '已复制',
  copyFailed: () => '没能复制',
  receiveFailed: (count: number) => `有 ${count} 项没能接收`,
  missing: (count: number) => `${count} 个文件已不在原处`,
  items: (count: number) => `${count} 项`,
  files: (count: number) => `${count} 个文件`,
  folders: (count: number) => `${count} 个文件夹`,
  photosFrom: (phone: string, count: number) => `${phone}的 ${count} 张照片`,
  itemsFrom: (phone: string, count: number) => `${phone}发来 ${count} 项`,
  send: {
    ready: (phone: string) => (phone === '手机' ? '发到手机' : `发到 ${phone}`),
    sending: () => '正在发送',
    done: () => '已发送',
    failed: () => '没能发出',
    folders: () => '不能发送文件夹',
  },
};

const en: typeof zh = {
  name: 'Pocket',
  empty: 'Drag here',
  intro: 'Collect, then drag out',
  introTip: 'Right-click to turn off',
  disable: 'Don’t show again',
  disableNote: 'Turn it back on in Settings',
  cancelSend: 'Cancel sending',
  closesForGood: () => 'Turns off when closed',
  release: 'Release to add',
  close: 'Close',
  copy: 'Copy',
  remove: 'Remove',
  copied: () => 'Copied',
  copyFailed: () => 'Couldn’t copy',
  receiveFailed: (count) => `Couldn’t receive ${plural(count, 'item')}`,
  missing: (count) => `${plural(count, 'file')} missing`,
  items: (count) => plural(count, 'item'),
  files: (count) => plural(count, 'file'),
  folders: (count) => plural(count, 'folder'),
  photosFrom: (phone, count) => `${plural(count, 'photo')} from ${phone}`,
  itemsFrom: (phone, count) => `${plural(count, 'item')} from ${phone}`,
  send: {
    ready: (phone) => `Send to ${phone}`,
    sending: () => 'Sending',
    done: () => 'Sent',
    failed: () => 'Couldn’t send',
    folders: () => 'No folders allowed',
  },
};

export const pocket: Record<Locale, typeof zh> = { 'zh-CN': zh, en };

function phoneName(name: string, locale: Locale) {
  if (name === '手机' || name === 'Phone') return locale === 'zh-CN' ? '手机' : 'Phone';
  return name;
}

export function pocketTitle(state: PocketState, locale: Locale) {
  const labels = pocket[locale];
  if (state.notice) {
    const [notice, count]: [PocketNotice, number] = state.notice;
    return labels[notice](count);
  }
  const { entries } = state;
  if (state.source !== null) {
    const name = phoneName(state.source, locale);
    const phone = locale === 'zh-CN' && name !== '手机' ? name + ' ' : name;
    return entries.every((entry) => entry.photo)
      ? labels.photosFrom(phone, entries.length)
      : labels.itemsFrom(phone, entries.length);
  }
  if (entries.length < 2) return entries[0]?.name ?? '';
  if (entries.every((entry) => entry.kind === 'folder')) return labels.folders(entries.length);
  if (entries.every((entry) => entry.kind === 'file')) return labels.files(entries.length);
  return labels.items(entries.length);
}

export function pocketSendLabel(phase: PocketSend, phone: string | null, locale: Locale) {
  return pocket[locale].send[phase](phoneName(phone ?? 'Phone', locale));
}
