import { quickbarShortcuts } from '$lib/utils/quickbar-shortcuts';
import { favoriteTemplate, MAX_TEXT_DETAIL_BYTES } from '$lib/utils/template';
import { invoke } from '@tauri-apps/api/core';
import { removeAnnotation } from '$lib/annotation/canvas';
import { i18n } from '$lib/i18n';
import { quickbarLabels } from '$lib/i18n/quickbar';
import { selectionKind, selectionOutput } from '$lib/stores/selection-output.svelte';
import { clipActions } from '$lib/stores/clip-actions.svelte';
import { clipboardStore as store } from '$lib/stores/clipboard.svelte';
import { clipDetails } from '$lib/stores/clip-details.svelte';
import { phoneLink } from '$lib/stores/phone.svelte';
import { phoneText } from '$lib/i18n/phone';
import { toastStore } from '$lib/stores/toast.svelte';
import type { ClipDetail, ClipItem, ImagePreview, PasteMode } from '$lib/types';
import { userError } from '$lib/utils/user-error';
import { isMac, isWindows } from '$lib/utils/platform';
import { finishTip } from '$lib/utils/quickbar-tips.svelte';
import { fileBasename, isSingleUrl, looksLikeCode, parseColorValue } from '$lib/utils/clip-items';
import { imageTextBody } from '$lib/utils/image-text';
import {
  canJoin,
  capitalizeWords,
  fileName,
  outputName,
  formatJson,
  hasLatin,
  hasLines,
  isJsonContainer,
  timestampDate,
  transformLines,
} from './text';

export interface Action {
  id: string;
  label: string;
  pinyin?: string;
  run: (mode: PasteMode, result: string, image?: ImagePreview, option?: number) => unknown;
  tablePreview?: () => Promise<string[]>;
  optionPinyin?: string[];
  outputFile?: string;
  imagePreview?: (option: number, signal: AbortSignal) => Promise<ImagePreview | undefined>;
  preview?: (option?: number) => string | Promise<string>;
  compareOriginal?: boolean;
  options?: string[];
  optionIds?: number[];
  take?: 'paste' | 'copy' | 'default';
  shortcut?: string;
  disabled?: boolean;
}

export interface Submenu {
  id: string;
  label: string;
  children: Action[];
  featured?: Action;
  pinyin?: string;
  disabled?: never;
  shortcut?: never;
}

export type MenuEntry = Action | Submenu;

export interface ActionHost {
  detail: (action: 'edit' | 'split', full?: ClipDetail) => void;
  editLabel: () => void;
  selectMultiple: () => void;
  preview: (action: Action, original: string, query?: string) => void;
  filter: (app: string) => void;
}

function matchesPinyin(pinyin: string | undefined, needle: string) {
  if (!pinyin) return false;
  const syllables = pinyin.split(' ');
  return (
    syllables.join('').includes(needle) ||
    syllables
      .map((word) => word[0])
      .join('')
      .includes(needle)
  );
}

export function matchingOption(action: Action, query: string) {
  const needle = query.trim().toLowerCase();
  if (!needle) return -1;
  return (
    action.options?.findIndex(
      (label, index) =>
        label.toLowerCase().includes(needle) || matchesPinyin(action.optionPinyin?.[index], needle)
    ) ?? -1
  );
}

export function matchesAction(action: MenuEntry, query: string) {
  const needle = query.trim().toLowerCase();
  return (
    action.label.toLowerCase().includes(needle) ||
    matchesPinyin(action.pinyin, needle) ||
    (!('children' in action) && matchingOption(action, query) >= 0)
  );
}

export function takesPaste(action: Action) {
  return action.take === 'paste' || (action.take === 'default' && store.autoPaste);
}

function standardActions(item: ClipItem, full?: ClipDetail | null) {
  const t = i18n.t;
  const template = favoriteTemplate(item, full ?? clipDetails.getCachedFullClip(item.id) ?? null);
  const disabled = clipDetails.fileMissing(item.id);
  const pasteMode = store.autoPaste ? 'default' : 'opposite';
  const copyMode = store.autoPaste ? 'opposite' : 'default';
  const options: Action[] = [
    {
      id: 'paste',
      take: 'paste',
      label: t.paste,
      pinyin: 'zhan tie',
      disabled,
      run: (mode) => clipActions.useClip(item, mode === 'default' ? pasteMode : copyMode),
    },
    {
      id: 'copy',
      take: 'copy',
      label: t.copy,
      pinyin: 'fu zhi',
      disabled,
      run: (mode) => clipActions.useClip(item, mode === 'default' ? copyMode : pasteMode),
    },
  ];
  if (!store.autoPaste) options.reverse();
  if (template && full) {
    options.push({
      id: 'literal',
      label: store.autoPaste ? t.pasteLiteral : t.copyLiteral,
      pinyin: store.autoPaste ? 'yuan yang zhan tie' : 'yuan yang fu zhi',
      shortcut: quickbarShortcuts.pasteFormat[0],
      take: 'default',
      run: (mode) => clipActions.useClip(item, mode, { literal: true }),
    });
  }
  if (item.hasHtml) {
    const plain = !clipActions.takesPlainText;
    const format = plain ? 'chun wen ben' : 'fu wen ben';
    options.push({
      id: 'format',
      label: clipActions.alternateFormatLabel,
      pinyin: store.autoPaste ? format + ' zhan tie' : 'fu zhi wei ' + format,
      shortcut: template ? undefined : quickbarShortcuts.pasteFormat[0],
      take: 'default',
      run: (mode) => clipActions.useClip(item, mode, { plain }),
    });
  }
  return options;
}

export function editAction(item: ClipItem, detail: ActionHost['detail']): Action {
  const image = item.contentType === 'image';
  return {
    id: image ? 'annotate' : 'edit',
    label: image ? i18n.t.annotate : i18n.t.editContent,
    pinyin: image ? 'biao zhu' : 'bian ji nei rong',
    shortcut: quickbarShortcuts.editContent[0],
    run: () => detail('edit'),
  };
}

function itemActions(item: ClipItem, host: ActionHost) {
  const t = i18n.t;
  const options: Action[] = [
    {
      id: 'pin',
      label: item.isPinned ? t.unpin : t.pin,
      pinyin: item.isPinned ? 'qu xiao shou cang' : 'shou cang',
      shortcut: quickbarShortcuts.pin[0],
      run: () => store.togglePin(item.id),
    },
  ];
  if (
    item.contentType === 'image' ||
    (item.contentType === 'text' && item.contentBytes <= MAX_TEXT_DETAIL_BYTES)
  )
    options.push(editAction(item, host.detail));
  options.push({
    id: 'label',
    label: t.editLabel,
    pinyin: 'bian ji biao qian',
    run: host.editLabel,
  });
  return options;
}

function deleteAction(item: ClipItem): Action {
  return {
    id: 'delete',
    label: i18n.t.delete,
    pinyin: 'shan chu',
    shortcut: quickbarShortcuts.delete[0],
    run: () => store.deleteItem(item.id),
  };
}

function name(zh: string, en: string) {
  return i18n.locale === 'zh-CN' ? zh : en;
}

function textResult(
  id: string,
  label: string,
  pinyin: string,
  preview: NonNullable<Action['preview']>
): Action {
  return {
    id,
    label,
    pinyin,
    preview,
    take: 'default',
    run: async (mode, result) => {
      if (await clipActions.useDraft(result, mode)) {
        if (id === 'joinLines') finishTip('join');
        if (id === 'cleanLinks') finishTip('clean');
      }
    },
  };
}

function transform<T extends NonNullable<Action['preview']>>(
  id: string,
  label: string,
  pinyin: string,
  preview: T
) {
  return { ...textResult(id, label, pinyin, preview), preview, compareOriginal: true };
}

function splitAction(full: ClipDetail, detail: ActionHost['detail']): Action {
  return {
    id: 'split',
    label: i18n.t.splitPaste,
    pinyin: 'chai fen zhan tie',
    run: () => detail('split', full),
  };
}

function canShowQr(text: string) {
  return isSingleUrl(text) && new TextEncoder().encode(text.trim()).length <= 2000;
}

function reportCleaningIssue(cleaned: ClipDetail) {
  const t = i18n.t;
  const host = cleaned.reportSites.join(', ');
  const body = [
    t.reportCleaningHint,
    '',
    `**${t.reportSite}**: ${host || '-'}`,
    `**${t.reportRemoved}**: ${cleaned.reportParams.join(', ') || '-'}`,
  ].join('\n');
  const title = host ? i18n.format(t.reportCleaningTitle, { host }) : t.reportCleaningIssue;
  return clipActions.openUrl(
    `https://github.com/RustyPiano/ClipLeaf/issues/new?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`
  );
}

export function trackingActions(full: ClipDetail): Action[] {
  const original = full.originalText;
  if (original) {
    const link = isSingleUrl(original);
    const label = store.autoPaste
      ? link
        ? name('粘贴原链接', 'Paste original link')
        : name('粘贴原文', 'Paste original text')
      : link
        ? name('复制原链接', 'Copy original link')
        : name('复制原文', 'Copy original text');
    const pinyin =
      (store.autoPaste ? 'zhan tie' : 'fu zhi') + (link ? ' yuan lian jie' : ' yuan wen');
    return [
      textResult('original', label, pinyin, () => original),
      {
        id: 'report',
        label: i18n.t.reportCleaningIssue,
        pinyin: 'fan kui lian jie qing li wen ti',
        run: () => reportCleaningIssue(full),
      },
    ];
  }
  const cleaned = full.cleanedText;
  if (!cleaned) return [];
  return [
    transform(
      'cleanLinks',
      name('清理跟踪参数', 'Remove tracking parameters'),
      'qing li gen zong can shu',
      () => cleaned
    ),
  ];
}

function pathsAction(item: ClipItem, paths?: string[]): Action {
  return {
    id: 'paths',
    label: store.autoPaste
      ? name('粘贴文件路径', 'Paste file paths')
      : name('复制文件路径', 'Copy file paths'),
    pinyin: store.autoPaste ? 'zhan tie wen jian lu jing' : 'fu zhi wen jian lu jing',
    run: (mode) =>
      paths ? clipActions.useDraft(paths.join('\n'), mode) : clipActions.useFile(item.id, mode),
  };
}

function linkActions(item: ClipItem, text: string) {
  const t = i18n.t;
  const actions: Action[] = [
    {
      id: 'open',
      label: t.openLink,
      pinyin: 'da kai lian jie',
      run: () => clipActions.openClipUrl(item.id),
    },
  ];
  if (canShowQr(text))
    actions.push({
      id: 'qr',
      label: t.showQrCode,
      pinyin: 'xian shi er wei ma',
      preview: () => text,
      run: () => undefined,
    });
  return actions;
}

type TextTransform = Omit<Action, 'preview'> & { preview: (option?: number) => string };

function distinctTransforms(
  text: string,
  actions: TextTransform[],
  earlier: string[] = []
): Action[] {
  if (text.length > 4096) return actions;
  const seen = new Set([text, ...earlier]);
  return actions.flatMap((action) => {
    const ids = (action.options ?? [action.label]).flatMap((_, index) => {
      const result = action.preview(index);
      if (seen.has(result)) return [];
      seen.add(result);
      return [index];
    });
    if (!ids.length) return [];
    const { options, optionPinyin } = action;
    if (!options || ids.length === options.length) return [action];
    return [
      {
        ...action,
        label: action.id === 'sort' ? options[ids[0]] : action.label,
        pinyin: action.id === 'sort' ? optionPinyin?.[ids[0]] : action.pinyin,
        optionIds: ids,
        options: ids.map((id) => options[id]),
        optionPinyin: optionPinyin && ids.map((id) => optionPinyin[id]),
      },
    ];
  });
}

function formatJsonAction(text: string) {
  return {
    ...transform('formatJson', name('整理 JSON', 'Format JSON'), 'json ge shi hua', (option = 0) =>
      formatJson(text, option === 0)
    ),
    options: [name('展开', 'Expand'), name('压缩', 'Minify')],
    optionPinyin: ['zhan kai', 'ya suo'],
  };
}

function lineAction(text: string) {
  return {
    ...transform(
      'sort',
      name('排序或去重', 'Sort or remove duplicates'),
      'pai xu huo qu chong',
      (option = 0) => transformLines(text, option === 0)
    ),
    options: [name('排序', 'Sort lines'), name('去掉重复', 'Remove duplicate lines')],
    optionPinyin: ['an hang pai xu', 'an hang qu chong'],
  };
}

function imageActions(item: ClipItem, imageText: ClipDetail['imageText'] | undefined) {
  const recognized = imageText?.some((line) => line.text.trim())
    ? textResult(
        'imageText',
        store.autoPaste
          ? name('粘贴图中文字', 'Paste text in image')
          : name('复制图中文字', 'Copy text in image'),
        store.autoPaste ? 'zhan tie tu zhong wen zi' : 'fu zhi tu zhong wen zi',
        () => imageTextBody(imageText)
      )
    : undefined;
  const scan = textResult('scan', name('识别二维码', 'Read QR code'), 'shi bie er wei ma', () =>
    invoke<string | null>('decode_qr_code', { id: item.id }).then((text) => text ?? '')
  );
  return { recognized, scan };
}

type Detail = ClipDetail & { previewTruncated?: boolean };

export type ActionDetail =
  | Detail
  | {
      id: string;
      contentType: 'image';
      imageText: ClipDetail['imageText'];
    };

export function contentActions(
  item: ClipItem,
  full: ActionDetail | null,
  host: ActionHost,
  {
    table = false,
    imageText = full?.imageText,
  }: { table?: boolean; imageText?: ClipDetail['imageText'] } = {}
) {
  const t = i18n.t;
  const actions: MenuEntry[] = [];
  if (clipDetails.needsDownload(item)) return actions;
  if (full?.contentType === 'text' && !full.truncated) {
    const text = full.text;
    const link = item.isLink || isSingleUrl(text);
    const color = parseColorValue(text);
    const date = timestampDate(text);
    const json = isJsonContainer(text);
    const ordinary = table || (!link && !json && !color && !date);
    if (ordinary) {
      if (!full.previewTruncated) actions.push(splitAction(full, host.detail));
      if (!table && (full.joinedText || (item.contentBytes > 8192 && canJoin(text))))
        actions.push(
          transform(
            'joinLines',
            name('合并段内换行', 'Join wrapped lines'),
            'he bing duan nei huan hang',
            () => full.joinedText ?? invoke<string>('preview_clip_text', { id: item.id })
          )
        );
    } else if (link) {
      actions.push(...linkActions(item, text));
    } else if (json) {
      actions.push(...distinctTransforms(text, [formatJsonAction(text)]));
    } else if (color) {
      for (const key of ['hex', 'rgb', 'hsl'] as const)
        if (color[key] !== text)
          actions.push(transform(key, key.toUpperCase(), key, () => color[key]));
    } else if (date) {
      actions.push(
        transform(
          'date',
          name('时间戳转日期', 'Timestamp to date'),
          'shi jian chuo zhuan ri qi',
          () => date
        )
      );
    }
    if (!ordinary && !link) return actions;
    actions.push(...trackingActions(full));
    const url = item.sourceUrl;
    if (url)
      actions.push(
        transform(
          'sourceUrl',
          name('附上来源网页', 'Append source URL'),
          'fu shang lai yuan wang ye',
          () => text + '\n' + url
        )
      );
    if (ordinary) {
      const conversions: TextTransform[] = [];
      if (hasLines(text)) conversions.push(lineAction(text));
      if (hasLatin(text))
        conversions.push({
          ...transform(
            'upper',
            name('改大小写', 'Change case'),
            'gai da xiao xie',
            (option = 0) => {
              if (option === 1) return text.toLowerCase();
              if (option === 2) return capitalizeWords(text);
              return text.toUpperCase();
            }
          ),
          options: [
            name('大写', 'Uppercase'),
            name('小写', 'Lowercase'),
            name('单词首字母大写', 'Capitalize words'),
          ],
          optionPinyin: ['zhuan da xie', 'zhuan xiao xie', 'dan ci shou zi mu da xie'],
        });
      const filename = fileName(text);
      if (filename)
        conversions.push(
          transform(
            'filename',
            name('转成文件名', 'Convert to filename'),
            'zhuan cheng wen jian ming',
            () => filename
          )
        );
      const earlier = [!table && full.joinedText, full.cleanedText, full.originalText].filter(
        (value): value is string => !!value
      );
      const children = distinctTransforms(text, conversions, earlier);
      if (children.length)
        actions.push({
          id: 'transform',
          label: name('文本转换', 'Transform text'),
          pinyin: 'wen ben zhuan huan',
          children,
        });
    }
  }
  if (item.contentType === 'image') {
    const { recognized, scan } = imageActions(item, imageText);
    if (recognized) actions.push(recognized);
    actions.push(scan);
    if (item.contentBytes >= 200 * 1024)
      actions.push({
        id: 'compress',
        label: name('压缩图片', 'Compress image'),
        pinyin: 'ya suo tu pian',
        take: 'default',
        options: [name('清晰', 'Clear'), name('较小', 'Smaller'), name('最小', 'Smallest')],
        imagePreview: (_, signal) => clipActions.prepareImage(signal, [item.id], false),
        run: (mode, _, image) =>
          clipActions.useImage(image!, mode, outputName(item, i18n.locale === 'zh-CN', true)),
      });
    if (item.hasAnnotation)
      actions.push({
        id: 'restoreImage',
        label: t.restoreImage,
        pinyin: 'hui fu yuan tu',
        run: async () => {
          store.annotationChanged(item.id, await removeAnnotation(item.id));
        },
      });
  }
  if (full?.contentType === 'files' && !full.truncated) {
    const files = clipDetails.fileInfo(item.id);
    const paths = full.filePaths.filter((_, index) => !files?.[index]?.missing);
    if (paths.length) {
      const reveal: Action = {
        id: 'reveal',
        label: isMac ? t.revealInFinder : t.revealInFolder,
        pinyin: isMac ? 'zai fang da zhong xian shi' : 'zai wen jian jia zhong xian shi',
        run: () => clipActions.revealInFolder(paths),
      };
      if (paths.length === 1) actions.push(reveal);
      else
        actions.push({
          id: reveal.id,
          label: reveal.label,
          pinyin: reveal.pinyin,
          featured: reveal,
          children: full.filePaths.flatMap((path, index) =>
            files?.[index]?.missing
              ? []
              : [
                  {
                    id: 'file-' + index,
                    label: fileBasename(path) || path,
                    run: () => clipActions.revealInFolder([path]),
                  },
                ]
          ),
        });
    }
    if (full.hasPhotos && !clipDetails.fileMissing(item.id))
      actions.push({
        id: 'withoutLocation',
        label: clipDetails.withoutLocation.has(item.id)
          ? name('保留位置', 'Keep location')
          : name('去掉位置信息', 'Remove location data'),
        pinyin: 'qu diao wei zhi xin xi',
        run: () => clipDetails.toggleLocation(item.id),
      });
  }
  return actions;
}

export function featuredLabel(action: Pick<Action, 'id' | 'label'>) {
  switch (action.id) {
    case 'qr':
      return name('二维码', 'QR code');
    case 'imageText':
      return name('提取文字', 'Extract text');
    case 'compress':
      return name('压缩', 'Compress');
    case 'format':
      return clipActions.takesPlainText ? i18n.t.richTextFormat : i18n.t.plainTextFormat;
    case 'joinLines':
      return name('合并换行', 'Join lines');
    case 'cleanLinks':
      return name('清理链接', 'Clean link');
    case 'reveal':
      return name('显示位置', 'Reveal');
    case 'withoutLocation':
      return name('移除位置', 'Remove location');
    default:
      return action.label;
  }
}

function hasSendableFiles(item: ClipItem, full: ActionDetail | null) {
  const detail = full?.contentType === 'files' && full.id === item.id ? full : null;
  const files = detail?.remoteFiles ?? clipDetails.fileInfo(item.id);
  return files ? files.some((file) => !file.directory) : clipDetails.needsDownload(item);
}

function phoneAction(item: ClipItem, full: ActionDetail | null): Action | undefined {
  if (phoneLink.progress.has(item.id))
    return {
      id: 'sendToPhone',
      label: phoneText[i18n.locale].stop,
      pinyin: 'ting zhi fa song',
      run: () => phoneLink.stop(item.id),
    };
  if (item.contentType === 'files' && !hasSendableFiles(item, full)) return;
  return {
    id: 'sendToPhone',
    label: phoneText[i18n.locale].send,
    pinyin: 'fa dao shou ji',
    disabled: clipDetails.fileMissing(item.id),
    run: () => phoneLink.send(item),
  };
}

export function featuredActions(
  item: ClipItem,
  full: ActionDetail | null,
  host: ActionHost,
  content: MenuEntry[],
  table: boolean
): Action[] {
  if (!full || full.id !== item.id || !content.length) return [];
  const featured = contentFeatured(item, full, host, content, table);
  const phone = phoneLink.connected ? phoneAction(item, full) : undefined;
  return phone && !phone.disabled ? [...featured.slice(0, 1), phone] : featured;
}

function contentFeatured(
  item: ClipItem,
  full: ActionDetail,
  host: ActionHost,
  content: MenuEntry[],
  table: boolean
): Action[] {
  const pick = (...ids: string[]) =>
    ids.flatMap((id) => {
      const entry = content.find((action) => action.id === id);
      if (!entry) return [];
      return 'children' in entry ? (entry.featured ?? []) : entry;
    });
  if (full.contentType === 'image')
    return [
      editAction(item, host.detail),
      ...pick(item.contentBytes > 1024 * 1024 ? 'compress' : 'imageText'),
    ];
  if (item.contentType === 'files') return pick('reveal', 'withoutLocation');
  const clean = pick('cleanLinks');
  const link = pick('open', 'qr');
  if (link.length) return [...clean, ...link].slice(0, 2);
  const json = pick('formatJson');
  if (json.length) return json;
  const featured = [...clean];
  if (table || (hasLines(full.text) && !looksLikeCode(full.text)))
    featured.push(
      ...pick(content.some((entry) => entry.id === 'joinLines') ? 'joinLines' : 'split')
    );
  if (item.hasHtml)
    featured.push(...standardActions(item, full).filter((action) => action.id === 'format'));
  return featured.slice(0, 2);
}

export async function runQuickAction(
  action: Action,
  host: ActionHost,
  original = '',
  mode: PasteMode = 'default',
  query?: string
) {
  if (store.interactionPending || clipActions.isUsing || action.disabled) return;
  if (action.preview || action.imagePreview || action.tablePreview)
    return host.preview(action, original, query);
  try {
    await action.run(mode, '');
  } catch (error) {
    toastStore.add(userError(error), 'error');
  }
}

function saveActions(item: ClipItem, full: Detail | null) {
  const actions: Action[] = [];
  if (item.contentType === 'image' || item.contentType === 'text') {
    const filename = () => outputName(item, i18n.locale === 'zh-CN');
    actions.push(
      {
        id: 'copyFile',
        label: name('复制为文件', 'Copy as file'),
        pinyin: 'fu zhi wei wen jian',
        take: 'copy',
        run: (mode) =>
          clipActions.useFile(
            item.id,
            (mode === 'default') === store.autoPaste ? 'opposite' : 'default',
            filename()
          ),
      },
      {
        id: 'saveFile',
        label: name('存储为文件', 'Save as file'),
        pinyin: 'cun chu wei wen jian',
        run: () => clipActions.saveFile(item.id, filename()),
      }
    );
  }
  if (
    full?.contentType === 'files' &&
    !clipDetails.needsDownload(item) &&
    !full.truncated &&
    full.filePaths.length
  ) {
    actions.push(pathsAction(item, full.filePaths));
  }
  if (item.contentType === 'image') actions.push(pathsAction(item));
  const phone = phoneAction(item, full);
  if (phone) actions.push(phone);
  return actions;
}

export function actionGroups(
  item: ClipItem,
  full: Detail | null,
  host: ActionHost,
  options?: { table?: boolean; imageText?: ClipDetail['imageText'] }
) {
  const t = i18n.t;
  const labels = quickbarLabels[i18n.locale];
  const actions: MenuEntry[] = itemActions(item, host);
  if (!store.copyHistory)
    actions.push({
      id: 'selectMultiple',
      label: name('多选', 'Select multiple'),
      pinyin: 'duo xuan',
      run: host.selectMultiple,
    });
  if (store.canShowInHistory)
    actions.push({
      id: 'history',
      label: name('在历史中查看', 'Show in history'),
      pinyin: 'zai li shi zhong cha kan',
      run: () => store.showInHistory(item),
    });
  const app = item.sourceApp;
  if (app) {
    const children: Action[] = [
      {
        id: 'filter',
        label: i18n.format(t.filterSource, { app }),
        pinyin: 'zhi kan lai zi ' + app.toLowerCase() + ' de ji lu',
        run: () => host.filter(app),
      },
    ];
    if (
      (isMac || isWindows) &&
      !store.ignoredApps.some((x) => x.toLowerCase() === app.toLowerCase())
    )
      children.push({
        id: 'exclude',
        label: i18n.format(labels.exclude, { app }),
        pinyin: 'bu zai ji lu lai zi ' + app.toLowerCase() + ' de nei rong',
        run: async () => {
          await invoke('exclude_source', { sourceApp: app });
          toastStore.add(labels.excluded, 'success', () => {
            void invoke('exclude_source', { sourceApp: app, undo: true }).catch((error) =>
              toastStore.add(userError(error), 'error')
            );
          });
        },
      });
    actions.push({ id: 'source', label: i18n.format(labels.from, { app }), children });
  }
  return [
    standardActions(item, full),
    contentActions(item, full, host, options),
    saveActions(item, full),
    actions,
    [deleteAction(item)],
  ].filter((group) => group.length);
}

export function sequenceAction() {
  return {
    id: 'sequence',
    label: i18n.t.sequence,
    pinyin: 'lian xu zhan tie',
    run: () => clipActions.startSequence(),
  } satisfies Action;
}

export function primarySelectionAction(items: ClipItem[]): Action {
  const t = i18n.t;
  const kind = selectionKind(items);
  if (kind === 'stitch') {
    const ids = items.map((item) => item.id);
    return {
      id: 'stitch',
      label: store.autoPaste
        ? name('拼接粘贴', 'Stitch and paste')
        : name('拼接复制', 'Stitch and copy'),
      pinyin: 'pin jie tu pian',
      take: 'default',
      options: [name('竖排', 'Vertical'), name('横排', 'Horizontal')],
      imagePreview: (option, signal) => clipActions.prepareImage(signal, ids, option === 1),
      run: (mode, _, image) => clipActions.useImage(image!, mode),
    };
  }
  if (kind === 'bundle' || kind === 'merge') {
    const files = items.reduce((n, item) => n + item.fileCount, 0);
    return {
      id: 'merge',
      label:
        kind === 'bundle'
          ? (store.autoPaste ? t.paste : t.copy) + ' ' + i18n.format(t.fileCount, { n: files })
          : store.autoPaste
            ? t.mergePaste
            : t.mergeCopy,
      pinyin: store.autoPaste ? 'he bing zhan tie' : 'he bing fu zhi',
      take: 'default',
      preview: kind === 'bundle' ? undefined : selectionOutput.preview,
      run: (mode) => clipActions.useSelectedClips(mode),
    };
  }
  return sequenceAction();
}

export function selectionActions(items: ClipItem[], full?: ClipDetail | null) {
  const actions: Action[] = [];
  const t = i18n.t;
  const ids = items.map((item) => item.id);
  if (items.length === 1)
    actions.push(...standardActions(items[0], full).filter((action) => !action.disabled));
  if (items.length > 1) {
    const primary = primarySelectionAction(items);
    actions.push(primary);
    if (primary.id !== 'sequence') actions.push(sequenceAction());
    const words = items.filter((item) => item.contentType === 'text');
    const withFiles = items.filter((item) => item.contentType !== 'image');
    const includePaths = withFiles.some((item) => item.contentType === 'files');
    const cells = async () => {
      await selectionOutput.preview();
      if (!includePaths) return selectionOutput.lines;
      const values = await invoke<string[]>('preview_table_cells', {
        ids: withFiles.map((item) => item.id),
      });
      const templates = selectionOutput.replacements;
      return values.map((value, index) => templates?.[withFiles[index].id] ?? value);
    };
    if (includePaths)
      actions.push({
        id: 'paths',
        label: words.length
          ? name('合并文字和文件路径', 'Merge text and file paths')
          : name('合并文件路径', 'Merge file paths'),
        pinyin: 'he bing wen jian lu jing',
        take: 'default',
        preview: async () => (await cells()).join(selectionOutput.separator),
        run: (mode) => clipActions.useSelectedClips(mode, { includePaths: true }),
      });
    if (words.length && hasLines(selectionOutput.text)) {
      const text = selectionOutput.text;
      const [sort] = distinctTransforms(text, [lineAction(text)]);
      if (sort)
        actions.push({
          ...sort,
          compareOriginal: false,
          run: (mode, _text, _image, option) =>
            clipActions.useSelectedClips(mode, { sort: option === 0 }),
        });
    }
    if (withFiles.length > 1) {
      actions.push({
        id: 'column',
        label: includePaths
          ? name('合并为表格（含文件路径）', 'Table with file paths')
          : name('合并成表格', 'Merge as table'),
        pinyin: 'he bing cheng biao ge',
        take: 'default',
        options: store.autoPaste
          ? [name('粘贴为一列', 'Paste as a column'), name('粘贴为一行', 'Paste as a row')]
          : [name('复制为一列', 'Copy as a column'), name('复制为一行', 'Copy as a row')],
        optionPinyin: store.autoPaste
          ? ['zhan tie wei yi lie', 'zhan tie wei yi hang']
          : ['fu zhi wei yi lie', 'fu zhi wei yi hang'],
        tablePreview: cells,
        run: (mode, _text, _image, option) =>
          clipActions.useSelectedClips(mode, {
            layout: option === 1 ? 'row' : 'column',
            includePaths,
          }),
      });
    }
    if (words.length) {
      const outputFile = name('合并内容.txt', 'Merged text.txt');
      actions.push({
        id: 'copyFile',
        outputFile,
        label: name('转为文件', 'Convert to file'),
        pinyin: 'zhuan wei wen jian',
        take: 'default',
        preview: selectionOutput.preview,
        run: (mode) => clipActions.useSelectedClips(mode, { fileName: outputFile }),
      });
    }
  }
  const pinned = items.every((item) => item.isPinned);
  const manage: Action = {
    id: 'pin',
    label: pinned ? t.batchUnpin : t.batchPin,
    shortcut: quickbarShortcuts.pin[0],
    pinyin: pinned ? 'qu xiao shou cang' : 'shou cang xuan zhong',
    run: () => store.batchTogglePin(ids),
  };
  const remove: Action = {
    id: 'delete',
    label: t.deleteSelected,
    shortcut: quickbarShortcuts.delete[0],
    pinyin: 'shan chu xuan zhong',
    run: () => store.batchDeleteItems(ids),
  };
  return [actions, [manage], [remove]].filter((group) => group.length);
}
