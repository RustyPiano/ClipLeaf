import { test, expect } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock, showInHistory, searchForHistoryAnchor } from './quickbar-fixture';

useQuickbarMock();

test('copy history centers the copy, keeps both page boundaries stable and restores the search', async ({
  page,
}) => {
  await searchForHistoryAnchor(page);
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
  const copied = await page.locator('aside dl dd[title]').first().innerText();
  await expect(page.locator('#clip-item-clip-22 .row-meta')).toContainText(copied);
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
          ? Math.abs(first.getBoundingClientRect().top - el.getBoundingClientRect().top)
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
          ? Math.abs(last.getBoundingClientRect().bottom - el.getBoundingClientRect().bottom)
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
