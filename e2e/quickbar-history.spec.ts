import { test, expect } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock, showInHistory, searchForHistoryAnchor } from './quickbar-fixture';

useQuickbarMock();

test('repeating or evicting an unloaded item keeps the total accurate', async ({ page }) => {
  const search = page.getByRole('combobox');
  await expect(search).toHaveAttribute('placeholder', 'Search 1001 items');
  await page.evaluate(async () => {
    const path = '/clipboard.js';
    const { clipboardStore } = await import(path);
    const item = { ...clipboardStore.recentItems[0], id: 'clip-400', timestamp: Date.now() / 1000 };
    (window as any).capture(item);
  });
  await expect(page.locator('#clip-item-clip-400')).toBeVisible();
  await expect(search).toHaveAttribute('placeholder', 'Search 1001 items');
  await page.evaluate(() => (window as any).trim('clip-1000'));
  await expect(search).toHaveAttribute('placeholder', 'Search 1000 items');
});

test('copy history centers the copy, keeps both page boundaries stable and restores the search', async ({
  page,
}) => {
  const search = page.getByRole('combobox');
  await expect(search).toHaveAttribute('placeholder', 'Search 1001 items');
  await searchForHistoryAnchor(page);
  await expect(page.locator('.qb-count')).toContainText('first 1000 results');
  const grid = page.locator('#clipboard-results');
  const scroll = await grid.evaluate((el) => {
    el.scrollTop -= 32;
    return el.scrollTop;
  });
  expect(scroll).toBeGreaterThan(0);
  await showInHistory(page);
  await expect(page.locator('.qb-header')).toContainText('Clipboard entry 22');
  await expect(page.locator('.qb-hints')).toContainText('Back to search results');
  await expect(grid).toHaveAttribute('aria-multiselectable', 'false');
  const copied = await page.locator('aside dl dd[data-tip]').first().innerText();
  await expect(page.locator('#clip-item-clip-22 .row-meta')).toContainText(copied);
  await expect(page.locator('.qb-count')).toHaveCount(0);
  await expect(grid).toHaveAttribute('aria-rowcount', '101');
  await expect(page.locator('#clip-item-clip-22')).toHaveAttribute('data-active', 'true');
  await expect(
    page.locator('#clip-item-clip-500 + #clip-item-clip-22 + #clip-item-clip-501')
  ).toHaveCount(1);
  await expect
    .poll(() =>
      grid.evaluate((el) => {
        const row = el.querySelector('[data-active=true]')!.getBoundingClientRect();
        return Math.abs(
          row.top + row.height / 2 - el.getBoundingClientRect().top - el.clientHeight / 2
        );
      })
    )
    .toBeLessThan(1);
  await grid.evaluate((el) => (el.scrollTop = 0));
  await expect(grid).toHaveAttribute('aria-rowcount', '151');
  await expect
    .poll(() =>
      grid.evaluate((el) => {
        const first = el.querySelector('#clip-item-clip-451');
        return first
          ? Math.abs(first.getBoundingClientRect().top - el.getBoundingClientRect().top - 4)
          : Infinity;
      })
    )
    .toBeLessThan(1);
  await grid.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(grid).toHaveAttribute('aria-rowcount', '201');
  await expect
    .poll(() =>
      grid.evaluate((el) => {
        const last = el.querySelector('#clip-item-clip-550');
        return last
          ? Math.abs(el.getBoundingClientRect().bottom - last.getBoundingClientRect().bottom - 44)
          : Infinity;
      })
    )
    .toBeLessThan(1);
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('#clip-item-clip-501')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Escape');
  const input = page.getByRole('combobox');
  await expect(input).toBeFocused();
  await expect(input).toHaveValue('many');
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-22');
  await expect(grid).toHaveAttribute('aria-rowcount', '1000');
  expect(await grid.evaluate((el) => el.scrollTop)).toBe(scroll);
  expect(await calls(page, 'search_clips')).toHaveLength(1);
});

test('copy history can delete its anchor, load another page and paste the next row', async ({
  page,
}) => {
  await searchForHistoryAnchor(page);
  await showInHistory(page);
  await page.keyboard.press('ControlOrMeta+Backspace');
  await expect(page.locator('#clip-item-clip-22')).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-501')).toHaveAttribute('data-active', 'true');
  const grid = page.locator('#clipboard-results');
  await grid.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(grid).toHaveAttribute('aria-rowcount', '150');
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe('clip-501');
  await expect(page.getByRole('combobox')).toHaveValue('');
});

test('copy history is available from filters and favorites, with no nested or unfiltered entry', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  await expect(page.locator('#action-delete')).toBeVisible();
  await expect(page.locator('#action-view,#action-keepOpen,#action-more')).toHaveCount(0);
  await expect(page.locator('#action-history')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Show clips from Editor', exact: true }).click();
  await showInHistory(page);
  await expect(page.locator('#clip-item-clip-1')).toBeVisible();
  await input.press('Escape');
  await expect(page.getByRole('button', { name: 'Clear source filter (Editor)' })).toBeVisible();
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(3);
  await page.setViewportSize({ width: 420, height: 520 });
  await showInHistory(page);
  await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-active', 'true');
  await expect(page.locator('aside')).toHaveCount(0);
  await input.press('Control+k');
  await expect(page.locator('#action-delete')).toBeVisible();
  await expect(page.locator('#action-view,#action-keepOpen,#action-more')).toHaveCount(0);
  await expect(page.locator('#action-history')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await input.press('Escape');
  await expect(page.getByRole('button', { name: 'Files', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.getByRole('button', { name: 'Clear source filter (Editor)' })).toBeVisible();
  await input.press('Control+p');
  await expect(page.locator('[data-pinned-count]')).toHaveText('1');
  await page
    .getByRole('button', { name: /Favorites/ })
    .first()
    .click();
  await expect(page.getByRole('row')).toHaveCount(1);
  await showInHistory(page);
  await expect(page.locator('.qb-hints')).toContainText('Back to list');
  await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-pinned', 'true');
  await input.press('Control+p');
  await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-pinned', 'false');
  await input.press('Control+2');
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe('clip-1');
});

test('undo refreshes the copy-time list and detail without closing history', async ({ page }) => {
  await searchForHistoryAnchor(page);
  await showInHistory(page);
  await page.keyboard.press('Control+e');
  const field = page.locator('aside textarea');
  await field.fill('Revised');
  await expect(page.locator('.qb-hints')).toContainText('S');
  await field.press('Control+s');
  await expect(page.locator('aside pre')).toHaveText('Revised');
  await page.locator('.qb-toast-pill button').click();
  await expect(page.locator('#clip-item-clip-22')).toContainText('Clipboard entry 22');
  await expect(page.locator('aside pre')).toHaveText('Clipboard entry 22');
  await expect(page.getByRole('combobox')).toHaveValue('Sorted by copy time');
});

test('undo replaces edited text in an already prepared template merge', async ({ page }) => {
  await page.evaluate(() => (window as any).loadTemplate('Hi {{clipboard}}', 'Title'));
  await expect(page.locator('#clip-item-template')).toBeVisible();
  const row = page.locator('#clip-item-clip-0');
  await row.hover();
  await expect(row).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Control+e');
  const editor = page.locator('aside textarea');
  await editor.fill('Withdrawn');
  await editor.press('Control+s');
  await expect(row).toContainText('Withdrawn');
  for (const id of ['template', 'clip-0'])
    await page.locator('#clip-item-' + id + ' .clip-glyph').click();
  const body = page.locator('aside .fields');
  await expect(body).toContainText('Withdrawn');
  await page.locator('.qb-toast-pill button').click();
  await expect(body).toContainText('Keep common');
  await page.locator('aside .qb-go').click();
  await expect
    .poll(async () => (await calls(page, 'use_draft'))[0]?.args.text)
    .toMatch(/^Hi Title\nKeep common/);
});

test('single delete undo expires after eight seconds without hovering', async ({ page }) => {
  await page.clock.install();
  await page.keyboard.press('Control+Backspace');
  const undo = page.locator('.qb-toast-pill button');
  await expect(undo).toBeVisible();
  await page.clock.fastForward(8100);
  await expect(undo).toHaveCount(0);
  await page.keyboard.press('Control+z');
  expect(await calls(page, 'undo_delete_clip')).toHaveLength(0);
});

test('search deletion remains undoable after hovering past its deadline', async ({ page }) => {
  const input = page.getByRole('combobox');
  await input.fill('many');
  await expect(page.getByRole('grid')).toHaveAttribute('aria-rowcount', '1000');
  await page.clock.install();
  await page.locator('aside').getByRole('button', { name: 'Delete', exact: true }).click();
  const undo = page.locator('.qb-toast-pill button');
  await undo.hover();
  await page.clock.fastForward(9000);
  await expect(undo).toBeVisible();
  await input.press('Control+z');
  await expect.poll(() => calls(page, 'undo_delete_clip')).toHaveLength(1);
  await expect(input).toHaveValue('many');
});

test('confirmed batch deletion removes rows immediately and preserves unrelated drafts', async ({
  page,
}) => {
  await page.keyboard.press('Shift+ArrowDown');
  await page
    .locator('aside header')
    .getByRole('button', { name: /Delete/ })
    .click();
  await page
    .getByRole('alertdialog')
    .getByRole('button', { name: /Delete/ })
    .click();
  await expect(page.locator('.qb-toast-pill')).toHaveText('Deleted 2 items');
  await expect(page.locator('.qb-toast-pill button')).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-0, #clip-item-clip-1')).toHaveCount(0);
  expect((await calls(page, 'batch_delete_clips'))[0].args).toEqual({ ids: ['clip-0', 'clip-1'] });
  await page.keyboard.press('Control+e');
  const editor = page.locator('aside textarea');
  await editor.fill('Pending');
  await page.evaluate(() => (window as any).emitTestEvent('history-cleared', ['clip-6']));
  await expect(editor).toHaveValue('Pending');
});

test('opening settings invalidates an unfinished remote paste', async ({ page }) => {
  await page.evaluate(() => (window as any).loadRemoteFiles());
  await expect(page.locator('#clip-item-remote-0')).toBeVisible();
  await page.getByRole('combobox').press('Enter');
  await expect.poll(() => calls(page, 'fetch_remote_files')).toHaveLength(1);
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.getByPlaceholder('Search settings')).toBeFocused();
  await page.evaluate(() => (window as any).finishFiles('remote-0'));
  await page.keyboard.press('Escape');
  await expect(page.getByRole('combobox')).toBeFocused();
  expect(await calls(page, 'paste_clip')).toEqual([]);
  expect(await calls(page, 'set_window_held')).toEqual([]);
});

test('a paused sequence continues only on request and capture errors persist until recovery', async ({
  page,
}) => {
  await page.evaluate(() => (window as any).emitTestEvent('sequence-paused', 2));
  await expect(page.locator('.qb-toast-pill')).toContainText('2 items left');
  expect(await calls(page, 'resume_paste_sequence')).toEqual([]);
  await page.getByRole('button', { name: 'Continue', exact: true }).click();
  await expect.poll(() => calls(page, 'resume_paste_sequence')).toHaveLength(1);
  await page.evaluate(() => (window as any).emitTestEvent('capture-failed', true));
  await expect(page.getByRole('alert')).toContainText('Check available space');
  await page.evaluate(() => (window as any).emitTestEvent('capture-failed', false));
  await expect(page.getByRole('alert')).toHaveCount(0);
});

test('undoing a text edit dismisses a stale conversion', async ({ page }) => {
  await page.keyboard.press('Control+e');
  const editor = page.locator('aside textarea');
  await editor.fill('banana');
  await editor.press('Control+s');
  await expect(page.locator('aside pre')).toHaveText('banana');
  await page.setViewportSize({ width: 510, height: 480 });
  await page.getByRole('combobox').press('Control+k');
  await page.getByPlaceholder('Search actions').fill('uppercase');
  await page.locator('#action-upper').click();
  await expect(page.locator('aside pre').first()).toContainText('BANANA');
  await page.keyboard.press('Control+z');
  await expect(page.locator('[data-result]')).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-0')).toContainText('Keep common');
  expect(await calls(page, 'use_draft')).toEqual([]);
});

test('editing the record invalidates a disconnected phone retry', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    w.connectPhone();
    w.holdSend = true;
  });
  await page.locator('aside footer').getByRole('button', { name: 'Send to phone' }).click();
  await expect.poll(() => calls(page, 'send_to_phone')).toHaveLength(1);
  await page.evaluate(() => {
    const w = window as any;
    w.endPhoneLink();
    w.finishSend();
  });
  const retry = page.getByRole('button', { name: 'Reconnect and send' });
  await expect(retry).toBeVisible();
  await page.keyboard.press('Control+e');
  const editor = page.locator('aside textarea');
  await editor.fill('new text');
  await editor.press('Control+s');
  await expect(page.locator('aside pre')).toHaveText('new text');
  await expect(retry).toHaveCount(0);
});
