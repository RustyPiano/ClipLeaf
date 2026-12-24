import { test, expect, type Locator } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock } from './quickbar-fixture';

useQuickbarMock();

test('device badges follow the sender in rows, preview and the image grid', async ({ page }) => {
  await page.evaluate(async () => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    const items = clipboardStore.recentItems;
    for (const [index, sourceDevice, fromPhone] of [
      [0, 'iPhone', true],
      [2, 'Android', true],
      [4, 'iPad', true],
      [5, 'iPhone', false],
    ] as const) {
      (window as any).capture({
        ...items[index],
        sourceApp: null,
        sourceDevice,
        fromPhone,
        localFiles: index === 4,
      });
    }
  });
  for (const [index, icon] of [
    [0, 'smartphone'],
    [2, 'smartphone'],
    [4, 'tablet'],
    [5, 'monitor'],
  ] as const) {
    const row = page.locator('#clip-item-clip-' + index);
    await expect(row.locator('.badge .lucide-' + icon)).toHaveCSS('width', '14px');
    await row.hover();
    await expect(row).toHaveAttribute('data-active', 'true');
    await expect(page.locator('aside dl .lucide-' + icon)).toBeVisible();
  }
  await page.locator('.qb-filters').getByText('Images').click();
  const photo = page.locator('.gallery #clip-item-clip-2');
  const device = photo.locator('.badge');
  await expect(device.locator('.lucide-smartphone')).toBeVisible();
  await photo.locator('.clip-glyph').click();
  const check = photo.locator('.clip-check');
  await expect(check).toHaveText('1');
  const badge = (await device.boundingBox())!;
  expect(badge.y + badge.height).toBeLessThan((await check.boundingBox())!.y);
});

test('preview metadata keeps labels for screen readers and puts the full time in the tooltip', async ({
  page,
}) => {
  const metadata = page.locator('aside dl');
  await expect(metadata.locator('[data-tip^="Last used "]')).toHaveText('Just now');
  await expect(metadata.locator('dt:not(.sr-only)')).toHaveCount(0);
  const url = 'https://www.example.org/source';
  await page.evaluate(async (sourceUrl) => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    (window as any).capture({
      ...clipboardStore.recentItems[0],
      copiedAt: 946728000.25,
      sourceUrl,
    });
  }, url);
  await expect(metadata.locator('[data-tip^="Copied "][data-tip*="2000"]')).toBeVisible();
  const site = metadata.getByRole('button', { name: 'example.org', exact: true });
  await expect(site).toHaveAttribute('data-tip', url);
  await site.click();
  await expect.poll(() => calls(page, 'open_url')).toEqual([{ cmd: 'open_url', args: { url } }]);
});

test('tracking cleanup leads the common actions and cleaned links keep extras in the menu', async ({
  page,
}) => {
  const input = page.locator('#quickbar-search');
  const preview = page.locator('aside');
  const featured = preview.locator('footer .featured > button');
  await input.fill('tracked');
  await expect(featured).toHaveText(['Open link', 'QR code']);
  await expect(preview.locator('dl button')).toHaveCount(1);
  await expect(preview.locator('dl')).not.toContainText('utm_source');
  await input.press('Control+k');
  await expect(page.locator('#action-original')).toContainText('Paste original link');
  await expect(page.locator('#action-report')).toContainText('Report a link cleaning issue');
  await page.keyboard.press('Escape');
  await input.fill('uncleaned');
  await expect(featured).toHaveText(['Clean link', 'Open link']);
  await expect(featured.first()).toHaveAccessibleName('Remove tracking parameters');
  await expect(preview.locator('dl button')).toHaveCount(1);
  await page.keyboard.press('Control+Shift+i');
  await expect(
    page.locator('#clip-item-uncleaned').getByRole('button', { name: 'Remove tracking parameters' })
  ).toBeVisible();
  await page.keyboard.press('Control+Shift+i');
  await featured.first().click();
  await expect(page.locator('[data-result=cleanLinks] pre').first()).toHaveText(
    'https://example.org/'
  );
  expect(await calls(page, 'use_draft')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'use_draft'))[0]?.args)
    .toEqual({ text: 'https://example.org/', mode: 'default' });
  expect(await page.evaluate(() => localStorage.getItem('learned-clean'))).toBe('3');
});

test('actions restore cleaned text and report only cleaning metadata', async ({ page }) => {
  await page.getByRole('combobox').fill('tracked');
  const preview = page.locator('aside');
  await expect(preview.locator('footer .featured > button')).toHaveText(['Open link', 'QR code']);
  await expect(preview.locator('dl')).not.toContainText('utm_source');
  const input = page.locator('#quickbar-search');
  await input.press('Control+k');
  await page.locator('#action-original').click();
  await expect(preview.locator('[data-result=original] pre')).toContainText(
    '&utm_source=feed&spm_id_from=333'
  );
  await expect(preview.getByText('Original', { exact: true })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await input.press('Control+k');
  await page.locator('#action-report').click();
  await expect.poll(async () => (await calls(page, 'open_url')).length).toBe(1);
  const [report] = await calls(page, 'open_url');
  const reportUrl = new URL(report.args.url);
  expect(reportUrl.pathname).toBe('/RustyPiano/ClipLeaf/issues/new');
  expect(reportUrl.searchParams.get('title')).toBe('Link cleaning problem: example.com');
  const reportBody = reportUrl.searchParams.get('body');
  expect(reportBody).toContain('utm_*, spm_id_from');
  expect(reportBody).not.toContain('https://');
  expect(reportBody).not.toContain('reader');
  expect(reportBody).not.toContain('8443');
  await input.fill('shared-post');
  await expect(page.locator('#clip-item-shared-post')).toBeVisible();
  await input.press('Control+k');
  await page.locator('#action-original').click();
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'use_draft')).at(-1)?.args)
    .toEqual({
      text: 'Read this: https://reader@example.com:8443/post?id=1&utm_source=feed&spm_id_from=333',
      mode: 'default',
    });
});

test('screenshots cover preview metadata for links, text, images and files', async ({
  page,
}, info) => {
  await page.evaluate(() => (window as any).loadRemoteFiles());
  await page.evaluate(() => (window as any).loadMetadataExamples());
  await expect(page.locator('#clip-item-meta-tracked')).toBeVisible();
  const preview = page.locator('aside');
  const metadata = preview.locator('dl');
  const rows = metadata.locator(':scope > div');
  const featured = preview.locator('footer .featured > button');
  const time = metadata.locator('[data-tip^="Copied "]');
  const select = async (id: string) => {
    const active = page.locator('[data-active=true]');
    const from = Number(await active.getAttribute('aria-rowindex'));
    const to = await page.evaluate(async (id) => {
      const path = '/src/lib/stores/clipboard.svelte.ts';
      const { clipboardStore } = await import(path);
      return clipboardStore.panelItems.findIndex((item: { id: string }) => item.id === id) + 1;
    }, id);
    expect(to).toBeGreaterThan(0);
    for (let step = 0; step < Math.abs(to - from); step++)
      await page.getByRole('combobox').press(to > from ? 'ArrowDown' : 'ArrowUp');
    await expect(active).toHaveId('clip-item-' + id);
  };
  const shot = (name: string) =>
    preview.screenshot({ animations: 'disabled', path: info.outputPath(name) });
  const truncated = (element: Locator) => element.evaluate((el) => el.scrollWidth > el.clientWidth);

  await select('meta-tracked');
  await expect(featured).toHaveText(['Clean link', 'Open link']);
  await expect(rows).toHaveCount(1);
  await expect(
    metadata.getByRole('button', { name: 'Show clips from Google Chrome' })
  ).toBeVisible();
  await expect(metadata.getByRole('button', { name: 'bilibili.com' })).toHaveCount(0);
  await expect(time).toHaveText('Just now');
  await shot('metadata-link-tracking.png');

  await select('meta-cleaned');
  await expect(featured).toHaveText(['Open link', 'QR code']);
  await expect(rows.nth(1).locator('dd')).toHaveText('Tracking removed');
  await expect(metadata.getByRole('button', { name: 'news.ycombinator.com' })).toHaveAttribute(
    'data-tip',
    'https://news.ycombinator.com/item?id=42'
  );
  await expect(time).toHaveText(/^\d+m ago$/);
  const chrome = metadata.getByRole('button', { name: 'Show clips from Google Chrome' });
  expect(await truncated(chrome.locator('span'))).toBe(false);
  expect(await truncated(time)).toBe(false);
  await shot('metadata-link-cleaned.png');

  await select('meta-notes');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(1).locator('dd')).toHaveText(['274 chars', '· 6 lines', '· Rich text']);
  await expect(metadata.getByRole('button', { name: 'developer.apple.com' })).toBeVisible();
  await shot('metadata-text.png');

  await select('clip-2');
  await expect(rows.nth(1).locator('dd')).toHaveText(['80 × 40', '· 750.0 KB']);
  await expect(metadata.getByRole('button', { name: 'Show clips from Editor' })).toBeVisible();
  await shot('metadata-image.png');

  await select('clip-4');
  await expect(rows.nth(1).locator('dd')).toHaveText(['2 files']);
  await shot('metadata-files.png');

  await page.setViewportSize({ width: 390, height: 480 });
  await expect(preview).toHaveCount(0);
  await select('meta-notes');
  await page.keyboard.press('Control+Shift+i');
  expect((await preview.boundingBox())!.width).toBeGreaterThan(370);
  await expect(metadata.getByRole('button', { name: 'developer.apple.com' })).toBeVisible();
  await shot('metadata-narrow.png');

  const longName = 'A Very Long Source Application Name That Forces Metadata Truncation';
  await page.evaluate(async (sourceApp) => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    (window as any).capture({
      ...clipboardStore.recentItems.find((item: { id: string }) => item.id === 'meta-notes'),
      sourceApp,
    });
  }, longName);
  const longApp = metadata.getByRole('button', { name: 'Show clips from ' + longName });
  await expect(longApp).toBeVisible();
  const site = metadata.getByRole('button', { name: 'developer.apple.com' });
  expect(await truncated(site)).toBe(true);
  expect(await truncated(longApp.locator('span'))).toBe(true);
  expect(await truncated(time)).toBe(false);
  const fontSize = await site.evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
  expect((await site.locator('..').boundingBox())!.width).toBeCloseTo(fontSize * 4.5, 0);
  await shot('metadata-narrow-long-source.png');

  await page.keyboard.press('Escape');
  await expect(page.getByRole('combobox')).toBeFocused();

  await page.setViewportSize({ width: 820, height: 600 });
  await select('remote-0');
  await expect(rows.first()).toContainText('Office PC');
  await expect(metadata.getByRole('button', { name: 'Show clips from Editor' })).toBeVisible();
  await expect(metadata.locator('img')).toHaveCount(0);
  await expect(rows.nth(1).locator('dd')).toHaveText(['2 files', '· 2.0 KB']);
  await shot('metadata-remote-files.png');

  for (const id of ['clip-2', 'clip-4']) {
    const row = page.locator('#clip-item-' + id);
    await row.hover();
    await row.getByRole('button', { name: 'Select / deselect' }).click();
  }
  await expect(preview.locator('[data-selection] .card')).toHaveCount(2);
  await expect(metadata).toHaveCount(0);
  await shot('metadata-multi.png');
  await page.keyboard.press('Escape');

  await page.evaluate(() => {
    const w = window as any;
    w.locale = 'zh-CN';
    w.emitTestEvent('settings-changed');
  });
  await select('meta-tracked');
  await expect(featured).toHaveText(['清理链接', '打开链接']);
  await select('meta-notes');
  await expect(rows.nth(1).locator('dd')).toHaveText(['274 字符', '· 6 行', '· 富文本']);
  await expect(metadata.locator('[data-tip^="复制时间 "]')).toHaveText('24分钟前');
  await shot('metadata-text-zh.png');
});

test('metadata starts with the source app icon and name', async ({ page }) => {
  const meta = page.locator('#clip-item-clip-0');
  await expect(meta.locator('img')).toHaveAttribute('src', /^data:image\/png;base64,/);
  await expect(meta.locator('.clip-hit')).toHaveAccessibleDescription(/^Editor\u00a0·\u00a0/);
  await expect(page.locator('#clip-item-clip-1 .clip-glyph img')).toHaveCount(0);
});
