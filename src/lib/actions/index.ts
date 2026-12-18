import { favoriteTemplate, MAX_TEXT_DETAIL_BYTES } from '$lib/utils/template';
import { invoke } from '@tauri-apps/api/core';
import { removeAnnotation } from '$lib/annotation/canvas';
import { i18n } from '$lib/i18n';
import { quickbarLabels } from '$lib/i18n/quickbar';
import { clipActions } from '$lib/stores/clip-actions.svelte';
import { clipboardStore as store } from '$lib/stores/clipboard.svelte';
import { clipDetails } from '$lib/stores/clip-details.svelte';
import { toastStore } from '$lib/stores/toast.svelte';
import type {
  ClipDetail,
  ClipItem,
  CopyAction,
  ImagePreview,
  PasteMode,
  TableLayout,
} from '$lib/types';
import { isLinux, isMac } from '$lib/utils/platform';
import { finishTip } from '$lib/utils/quickbar-tips.svelte';
import { isSingleUrl, looksLikeCode, parseColorValue } from '$lib/utils/clip-items';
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
  pinyin: string;
  run: (mode: PasteMode, result: string, image?: ImagePreview) => unknown;
  tablePreview?: () => Promise<string[]>;
  layout?: TableLayout;
  imagePreview?: (option: number) => Promise<ImagePreview>;
  keepOpen?: boolean;
  preview?: () => string | Promise<string | null>;
  compareOriginal?: boolean;
  options?: string[];
  take?: 'paste' | 'copy' | 'default';
  shortcut?: string;
  disabled?: boolean;
  copy?: { label: string; run: () => void };
}

export interface ActionHost {
  detail: (action: 'view' | 'edit' | 'qr' | 'split', full?: ClipDetail) => void;
  editLabel: () => void;
  selectMultiple: () => void;
  more: (id?: string) => void;
  filter: (app: string) => void;
}

export function keepOpenAction() {
  if (isLinux || store.keepOpen) return;
  return {
    id: 'keepOpen',
    label: quickbarLabels[i18n.locale].keepOpen,
    pinyin: 'ding zhu chuang kou',
    run: () => store.setKeepOpen(true),
  } satisfies Action;
}

export function matchesAction(action: Action, query: string) {
  const needle = query.trim().toLowerCase();
  if (action.label.toLowerCase().includes(needle)) return true;
  const syllables = action.pinyin.split(' ');
  return (
    syllables.join('').includes(needle) ||
    syllables
      .map((word) => word[0])
      .join('')
      .includes(needle)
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
      shortcut: store.autoPaste ? 'Enter' : 'CommandOrControl+Enter',
      run: (mode) => clipActions.useClip(item, mode === 'default' ? pasteMode : copyMode),
    },
    {
      id: 'copy',
      take: 'copy',
      label: t.copy,
      pinyin: 'fu zhi',
      disabled,
      shortcut: store.autoPaste ? 'CommandOrControl+Enter' : 'Enter',
      run: (mode) => clipActions.useClip(item, mode === 'default' ? copyMode : pasteMode),
    },
  ];
  if (template && full) {
    options.splice(1, 0, {
      id: 'literal',
      label: store.autoPaste ? t.pasteLiteral : t.copyLiteral,
      pinyin: store.autoPaste ? 'yuan yang zhan tie' : 'yuan yang fu zhi',
      shortcut: 'Alt+Enter',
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
      shortcut: template ? undefined : 'Alt+Enter',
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
    shortcut: 'CommandOrControl+E',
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
      shortcut: 'CommandOrControl+P',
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
    shortcut: 'CommandOrControl+Backspace',
    run: () => store.deleteItem(item.id),
  };
}

export function menuActions(
  item: ClipItem,
  host: ActionHost,
  full: ClipDetail | null = null,
  options?: { table: boolean; imageText: ClipDetail['imageText'] }
) {
  const featured = featuredActions(item, full, host, options);
  const manage = itemActions(item, host);
  if (!store.copyHistory)
    manage.push({
      id: 'selectMultiple',
      label: name('多选', 'Select multiple'),
      pinyin: 'duo xuan',
      run: host.selectMultiple,
    });
  const more: Action = {
    id: 'more',
    label: i18n.t.moreActions + '…',
    pinyin: 'geng duo cao zuo',
    shortcut: 'CommandOrControl+K',
    run: () => host.more(),
  };
  return [standardActions(item, full), featured, manage, [more], [deleteAction(item)]].filter(
    (group) => group.length
  );
}

function name(zh: string, en: string) {
  return i18n.locale === 'zh-CN' ? zh : en;
}

function learnTransformation(id: string, learn: (tip: 'clean' | 'join') => void = finishTip) {
  if (id === 'joinLines') learn('join');
  if (id === 'cleanLinks') learn('clean');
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
      if (await clipActions.useDraft(result, mode)) learnTransformation(id);
    },
  };
}

function transform(
  id: string,
  label: string,
  pinyin: string,
  preview: NonNullable<Action['preview']>
): Action {
  return { ...textResult(id, label, pinyin, preview), compareOriginal: true };
}

function splitAction(full: ClipDetail, detail: ActionHost['detail']): Action {
  return {
    id: 'split',
    label: i18n.t.splitPaste,
    pinyin: 'chai fen zhan tie',
    run: () => detail('split', full),
  };
}

export function contextualActions(
  item: ClipItem,
  full: ClipDetail | null,
  learn: (tip: 'clean' | 'join') => void = finishTip,
  detail?: ActionHost['detail'],
  table = false
) {
  const actions: Action[] = [];
  if (!full || full.truncated) return actions;
  const t = i18n.t;
  function copy(id: CopyAction, label: string) {
    return {
      label,
      run: async () => {
        if (await clipActions.copyToClipboard(item, id)) learnTransformation(id, learn);
      },
    };
  }
  if (full.cleanedText && !full.originalText) {
    const cleaned = full.cleanedText;
    actions.push({
      ...transform(
        'cleanLinks',
        name('清理跟踪参数', 'Remove tracking parameters'),
        'qing li gen zong can shu',
        () => cleaned
      ),
      copy: copy('cleanLinks', item.isLink ? t.copyCleanedLinks : t.copyCleanedText),
    });
  }
  if (full.hasPhotos && !clipDetails.fileMissing(item.id))
    actions.push({
      id: 'withoutLocation',
      label: name('去掉位置信息', 'Remove location data'),
      pinyin: 'qu diao wei zhi xin xi',
      take: 'default',
      preview: () => full.text,
      run: (mode) => clipActions.useClip(item, mode, { action: 'withoutLocation' }),
      copy: copy('withoutLocation', t.copyWithoutLocation),
    });
  const ordinary =
    full.contentType === 'text' &&
    !item.isLink &&
    !isSingleUrl(full.text) &&
    !isJsonContainer(full.text) &&
    !parseColorValue(full.text);
  if (
    detail &&
    (table || (ordinary && hasLines(full.text) && !looksLikeCode(full.text) && !canJoin(full.text)))
  )
    actions.push(splitAction(full, detail));
  if (ordinary && canJoin(full.text))
    actions.push({
      ...transform(
        'joinLines',
        name('合并段内换行', 'Join wrapped lines'),
        'he bing duan nei huan hang',
        () => invoke<string>('preview_clip_text', { ids: [item.id], joinLines: true })
      ),
      copy: copy('joinLines', t.copyJoinedLines),
    });
  return actions;
}

export function canShowQr(text: string) {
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

function pathsAction(preview: NonNullable<Action['preview']>): Action {
  return textResult(
    'paths',
    store.autoPaste
      ? name('粘贴文件路径', 'Paste file paths')
      : name('复制文件路径', 'Copy file paths'),
    store.autoPaste ? 'zhan tie wen jian lu jing' : 'fu zhi wen jian lu jing',
    preview
  );
}

function linkActions(item: ClipItem, text: string, host: ActionHost) {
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
      run: () => host.detail('qr'),
    });
  return actions;
}

function formatJsonAction(text: string) {
  return transform('formatJson', name('JSON 格式化', 'Format JSON'), 'json ge shi hua', () =>
    formatJson(text, true)
  );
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
    clipActions.decodeQrCode(item.id)
  );
  return { recognized, scan };
}

function revealAction(item: ClipItem, full: ClipDetail): Action | undefined {
  const t = i18n.t;
  const missing = clipDetails.missingIndices(item.id);
  const available = full.filePaths.filter((_, index) => !missing.has(index));
  if (available.length)
    return {
      id: 'reveal',
      label: isMac ? t.revealInFinder : t.revealInFolder,
      pinyin: isMac ? 'zai fang da zhong xian shi' : 'zai wen jian jia zhong xian shi',
      options: available,
      run: (_, path) => clipActions.revealInFolder(path),
    };
}

export function featuredActions(
  item: ClipItem,
  full: ClipDetail | null,
  host: ActionHost,
  {
    table = false,
    imageText = full?.imageText,
    learn = finishTip,
  }: {
    table?: boolean;
    imageText?: ClipDetail['imageText'];
    learn?: (tip: 'clean' | 'join') => void;
  } = {}
) {
  if (item.contentType === 'image') {
    const { recognized } = imageActions(item, imageText);
    return recognized ? [recognized] : [];
  }
  if (!full || full.truncated || clipDetails.needsDownload(item)) return [];
  const context = contextualActions(item, full, learn, host.detail, table);
  if (full.contentType === 'files') {
    const reveal = revealAction(item, full);
    if (reveal) context.push(reveal);
  } else if (item.isLink || isSingleUrl(full.text)) {
    const [open, qr] = linkActions(item, full.text, host);
    context.unshift(open);
    if (qr) context.push(qr);
  } else if (isJsonContainer(full.text)) context.push(formatJsonAction(full.text));
  return context.slice(0, 3);
}

export function runQuickAction(action: Action, host: ActionHost) {
  if (action.preview || action.imagePreview || action.tablePreview) return host.more(action.id);
  return action.run('default', action.options?.[0] ?? '');
}

export function listActions(
  item: ClipItem,
  full: (ClipDetail & { previewTruncated?: boolean }) | null,
  host: ActionHost,
  imageText = full?.imageText
) {
  const t = i18n.t;
  const labels = quickbarLabels[i18n.locale];
  const actions: Action[] = [];
  if (full?.contentType === 'text' && !full.truncated) {
    const text = full.text;
    const link = item.isLink || isSingleUrl(text);
    const color = parseColorValue(text);
    const date = timestampDate(text);
    const json = isJsonContainer(text);
    const ordinary = !link && !json && !color && !date;
    const context = contextualActions(item, full);
    if (link) {
      actions.push(...linkActions(item, text, host));
    } else if (json) {
      actions.push(
        formatJsonAction(text),
        transform('compactJson', name('JSON 压缩', 'Minify JSON'), 'json ya suo', () =>
          formatJson(text, false)
        )
      );
    } else if (color) {
      for (const key of ['hex', 'rgb', 'hsl'] as const)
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
    } else {
      actions.push(...context.filter((action) => action.id === 'joinLines'));
      const filename = fileName(text);
      if (filename)
        actions.push(
          transform(
            'filename',
            name('转成文件名', 'Convert to filename'),
            'zhuan cheng wen jian ming',
            () => filename
          )
        );
    }

    const url = item.sourceUrl;
    const source = url
      ? transform(
          'sourceUrl',
          name('附上来源网页', 'Append source URL'),
          'fu shang lai yuan wang ye',
          () => text + '\n' + url
        )
      : null;
    if (source && !link) actions.push(source);
    actions.push(...context.filter((action) => action.id === 'cleanLinks'));
    const original = full.originalText;
    if (original)
      actions.push(
        textResult(
          'original',
          name('取用清理前的原文', 'Use original text'),
          'qu yong qing li qian de yuan wen',
          () => original
        ),
        {
          id: 'report',
          label: t.reportCleaningIssue,
          pinyin: 'fan kui lian jie qing li wen ti',
          run: () => reportCleaningIssue(full),
        }
      );
    if (source && link) actions.push(source);
    if (ordinary) {
      if (hasLines(text))
        actions.push(
          transform('unique', name('按行去重', 'Remove duplicate lines'), 'an hang qu chong', () =>
            transformLines(text, false)
          ),
          transform('sort', name('按行排序', 'Sort lines'), 'an hang pai xu', () =>
            transformLines(text, true)
          )
        );
      if (hasLatin(text))
        actions.push(
          transform('upper', name('转大写', 'Uppercase'), 'zhuan da xie', () => text.toUpperCase()),
          transform('lower', name('转小写', 'Lowercase'), 'zhuan xiao xie', () =>
            text.toLowerCase()
          ),
          transform(
            'capitalize',
            name('单词首字母大写', 'Capitalize words'),
            'dan ci shou zi mu da xie',
            () => capitalizeWords(text)
          )
        );
      if (!full.previewTruncated) actions.push(splitAction(full, host.detail));
    }
  }
  if (item.contentType === 'image') {
    actions.push(editAction(item, host.detail));
    if (item.hasAnnotation)
      actions.push({
        id: 'restoreImage',
        label: t.restoreImage,
        pinyin: 'hui fu yuan tu',
        run: async () => {
          store.annotationChanged(item.id, await removeAnnotation(item.id));
        },
      });
    const { recognized, scan } = imageActions(item, imageText);
    if (recognized) actions.push(recognized);
    actions.push(
      {
        ...pathsAction(() => invoke<string>('image_path', { id: item.id })),
        run: (mode) => clipActions.useFile(item.id, mode),
      },
      {
        id: 'compress',
        label: name('压缩图片', 'Compress image'),
        pinyin: 'ya suo tu pian',
        take: 'default',
        options: ['200 KB', '500 KB', '1 MB'],
        imagePreview: (option) =>
          clipActions.prepareImage([item.id], false, [200, 500, 1024][option]),
        run: (mode, _, image) =>
          clipActions.useImage(
            image!.token,
            mode,
            outputName(item, i18n.locale === 'zh-CN', image!.jpeg)
          ),
      },
      scan
    );
  }
  if (item.contentType === 'image' || item.contentType === 'text') {
    const preview = () => outputName(item, i18n.locale === 'zh-CN');
    actions.push(
      {
        id: 'copyFile',
        label: name('复制为文件', 'Copy as file'),
        pinyin: 'fu zhi wei wen jian',
        take: 'copy',
        preview,
        run: (mode, filename) =>
          clipActions.useFile(
            item.id,
            (mode === 'default') === store.autoPaste ? 'opposite' : 'default',
            filename
          ),
      },
      {
        id: 'saveFile',
        label: name('存储为文件', 'Save as file'),
        pinyin: 'cun chu wei wen jian',
        preview,
        keepOpen: true,
        run: (_, filename) => clipActions.saveFile(item.id, filename),
      }
    );
  }
  if (
    full?.contentType === 'files' &&
    !clipDetails.needsDownload(item) &&
    !full.truncated &&
    full.filePaths.length
  ) {
    const reveal = revealAction(item, full);
    if (reveal) actions.push(reveal);
    actions.push(
      pathsAction(() => full.filePaths.join('\n')),
      ...contextualActions(item, full)
    );
  }
  if (store.canShowInHistory)
    actions.push({
      id: 'history',
      label: name('在历史中查看', 'Show in history'),
      pinyin: 'zai li shi zhong cha kan',
      run: () => store.showInHistory(item),
    });
  if (!clipDetails.needsDownload(item))
    actions.push({
      id: 'view',
      label: name('完整预览', t.fullPreview),
      pinyin: 'wan zheng yu lan',
      run: () => host.detail('view'),
    });
  const app = item.sourceApp;
  if (app) {
    actions.push({
      id: 'filter',
      label: i18n.format(t.filterSource, { app }),
      pinyin: 'zhi kan lai zi ' + app.toLowerCase() + ' de ji lu',
      run: () => host.filter(app),
    });
    if (isMac && !store.ignoredApps.some((x) => x.toLowerCase() === app.toLowerCase()))
      actions.push({
        id: 'exclude',
        label: i18n.format(labels.exclude, { app }),
        pinyin: 'bu zai ji lu lai zi ' + app.toLowerCase() + ' de nei rong',
        run: async () => {
          await invoke('exclude_source', { sourceApp: app });
          toastStore.add(labels.excluded, 'success');
        },
      });
  }
  actions.push(
    ...standardActions(item, full).filter((action) => !action.disabled),
    ...itemActions(item, host).filter((action) => action.id !== 'annotate'),
    deleteAction(item)
  );
  return actions;
}

export function sequenceAction() {
  return {
    id: 'sequence',
    label: i18n.t.sequence,
    pinyin: 'lian xu zhan tie',
    run: async () => {
      if (await clipActions.startSequence()) finishTip('sequence');
    },
  } satisfies Action;
}

export function selectionActions(items: ClipItem[], full?: ClipDetail | null) {
  const actions: Action[] = [];
  const t = i18n.t;
  const ids = items.map((item) => item.id);
  if (items.length === 1)
    actions.push(...standardActions(items[0], full).filter((action) => !action.disabled));
  if (items.length >= 2) {
    if (items.every((item) => item.contentType === 'image'))
      actions.push({
        id: 'stitch',
        label: name('拼接图片', 'Stitch images'),
        pinyin: 'pin jie tu pian',
        take: 'default',
        options: [name('竖排', 'Vertical'), name('横排', 'Horizontal')],
        imagePreview: (option) => clipActions.prepareImage(ids, option === 1),
        run: (mode, _, image) => clipActions.useImage(image!.token, mode),
      });
    else
      actions.push({
        id: 'merge',
        label: name('合并', 'Merge'),
        pinyin: 'he bing',
        take: 'default',
        preview: items.some((item) => clipDetails.needsDownload(item))
          ? undefined
          : () => invoke<string>('preview_clip_text', { ids, joinLines: false }),
        run: (mode) => clipActions.useSelectedClips(mode),
      });
    actions.push(sequenceAction());
    if (items.some((item) => item.contentType !== 'image')) {
      for (const layout of ['row', 'column'] as const) {
        const row = layout === 'row';
        actions.push({
          id: layout,
          layout,
          label: row
            ? name('粘贴为一行', 'Paste as a row')
            : name('粘贴为一列', 'Paste as a column'),
          pinyin: row ? 'zhan tie wei yi hang' : 'zhan tie wei yi lie',
          take: 'default',
          tablePreview: items.some((item) => clipDetails.needsDownload(item))
            ? undefined
            : () => invoke<string[]>('preview_table_cells', { ids }),
          run: (mode) => clipActions.useSelectedClips(mode, layout),
        });
      }
    }
  }
  const pinned = items.every((item) => item.isPinned);
  actions.push(
    {
      id: 'pin',
      label: pinned ? t.batchUnpin : t.batchPin,
      shortcut: 'CommandOrControl+P',
      pinyin: pinned ? 'qu xiao shou cang' : 'shou cang xuan zhong',
      run: () => store.batchTogglePin(ids),
    },
    {
      id: 'delete',
      label: t.deleteSelected,
      shortcut: 'CommandOrControl+Backspace',
      pinyin: 'shan chu xuan zhong',
      run: () => store.batchDeleteItems(ids),
    }
  );
  return actions;
}
