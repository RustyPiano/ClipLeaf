import { i18n } from '$lib/i18n';
import type { ClipItem } from '$lib/types';
import { decodeFilePaths, fileBasename } from '$lib/utils/clip-items';

export function clipSummary(item: ClipItem) {
  const t = i18n.t;
  if (item.label) return item.label;
  if (item.contentType === 'image')
    return item.imageWidth ? t.image + ' · ' + item.imageWidth + ' × ' + item.imageHeight : t.image;
  if (item.contentType === 'files')
    return decodeFilePaths(item)
      .map(fileBasename)
      .join(i18n.locale === 'zh-CN' ? '、' : ', ');
  return item.content || t.emptyContent;
}
