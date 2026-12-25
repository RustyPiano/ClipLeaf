import type { ClosedReason, EntryKind } from './types';

const zh = {
  lang: 'zh-CN',
  connected: '已连接',
  connecting: '正在连接',
  reconnecting: '正在重新连接',
  disconnect: '断开',
  history: '往来内容',
  empty: '在电脑上选“发到手机”，内容会出现在这里',
  choose: '选择照片或文件',
  copy: '复制',
  copied: '已复制',
  copyFailed: '无法复制',
  showAll: '显示全部',
  close: '关闭',
  save: '存储',
  saveAll: '全部存储',
  download: '下载',
  receiving: '正在接收',
  sending: '正在发送',
  waiting: '等待连接',
  paused: '已暂停',
  stored: '已存到电脑',
  sendFailed: '发送失败',
  textLimit: '文字最多 1 MB，请缩短后再发送。',
  fileLimit: '单个文件最多 1 GB，超出上限的文件未发送。',
  receiveFailed: '接收失败',
  resendFromComputer: '接收失败，请在电脑上重新发送',
  retry: '重试',
  add: '添加照片或文件',
  placeholder: '粘贴或输入文字',
  send: '发送',
  newItems: '查看新内容',
  received: { text: '收到文字', image: '收到照片', file: '收到文件' } satisfies Record<
    EntryKind,
    string
  >,
  closed: {
    invalid: {
      title: '扫描电脑上的二维码',
      detail: '在电脑上的 ClipLeaf 中选择“连接手机”，用手机相机扫码。',
    },
    used: {
      title: '这个二维码已经用过了',
      detail: '每个二维码只能连接一次。请在电脑上重新选择“连接手机”。',
    },
    expired: {
      title: '连接已超时',
      detail: '一小时没有收发内容。请在电脑上重新选择“连接手机”。',
    },
    ended: {
      title: '已断开',
      detail: '要继续互传，请在电脑上重新选择“连接手机”。',
    },
    unreachable: {
      title: '无法连接电脑',
      detail: '请确认电脑已开机并联网，然后重试。',
    },
    'update-computer': {
      title: '请更新电脑上的 ClipLeaf',
      detail: '电脑上的版本无法连接手机，更新后重新扫码。',
    },
    reload: {
      title: '请刷新网页',
      detail: '网页已更新，刷新后继续。',
    },
  } satisfies Record<ClosedReason, { title: string; detail: string }>,
  endedWith: (computer: string) => `已与 ${computer} 断开`,
  tryAgain: '重试',
  refresh: '刷新',
  product: 'ClipLeaf：免费的电脑剪贴板工具',
  website: 'https://clipleaf.app/',
};

const en: typeof zh = {
  lang: 'en',
  connected: 'Connected',
  connecting: 'Connecting',
  reconnecting: 'Reconnecting',
  disconnect: 'Disconnect',
  history: 'Shared items',
  empty: 'Choose Send to phone on your computer, and items will appear here',
  choose: 'Choose photos or files',
  copy: 'Copy',
  copied: 'Copied',
  copyFailed: "Couldn't copy",
  showAll: 'Show all',
  close: 'Close',
  save: 'Save',
  saveAll: 'Save all',
  download: 'Download',
  receiving: 'Receiving',
  sending: 'Sending',
  waiting: 'Waiting to connect',
  paused: 'Paused',
  stored: 'Saved to computer',
  sendFailed: "Couldn't send",
  textLimit: 'Text is limited to 1 MB. Shorten it and try again.',
  fileLimit: 'Files over 1 GB were skipped.',
  receiveFailed: "Couldn't receive",
  resendFromComputer: "Couldn't receive. Send again from your computer.",
  retry: 'Retry',
  add: 'Add photos or files',
  placeholder: 'Paste or type text',
  send: 'Send',
  newItems: 'Show new items',
  received: { text: 'Text received', image: 'Photo received', file: 'File received' },
  closed: {
    invalid: {
      title: 'Scan the code on your computer',
      detail:
        'In ClipLeaf on your computer, choose Connect phone and scan the code with your camera.',
    },
    used: {
      title: 'This code has already been used',
      detail: 'Each code connects once. Choose Connect phone on your computer to get a new one.',
    },
    expired: {
      title: 'Connection timed out',
      detail:
        'Nothing was sent for an hour. Choose Connect phone on your computer to connect again.',
    },
    ended: {
      title: 'Disconnected',
      detail: 'To connect again, choose Connect phone on your computer.',
    },
    unreachable: {
      title: "Can't reach your computer",
      detail: 'Make sure your computer is on and online, then try again.',
    },
    'update-computer': {
      title: 'Update ClipLeaf on your computer',
      detail: "This version can't connect to your phone. Update it, then scan again.",
    },
    reload: {
      title: 'Refresh this page',
      detail: 'This page has been updated.',
    },
  },
  endedWith: (computer) => `Disconnected from ${computer}`,
  tryAgain: 'Try again',
  refresh: 'Refresh',
  product: 'ClipLeaf: a free clipboard manager for your computer',
  website: 'https://clipleaf.app/en/',
};

export const t = navigator.language.toLowerCase().startsWith('zh') ? zh : en;
