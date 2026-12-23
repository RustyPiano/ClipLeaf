import { test, expect, type Page } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock } from './quickbar-fixture';

useQuickbarMock();

async function preview(page: Page, text: string, html: string | null = null) {
  await page.evaluate(({ text, html }) => (window as any).splitExample(text, html), { text, html });
  await page.locator('#clip-item-split-example').hover();
  await expect(page.locator('#clip-item-split-example')).toHaveAttribute('data-active', 'true');
  return page.locator('aside');
}

test('rich preview uses only matching text for heading and list styling', async ({ page }) => {
  const panel = await preview(
    page,
    'Notes\nFirst item',
    '<h3>Notes</h3><ul><li>First item</li></ul><img src="https://example.org/never.jpg">'
  );
  await expect(panel.locator('pre .heading')).toHaveText('Notes');
  await expect(panel.locator('pre .bullet')).toHaveText('First item');
  await expect(panel.locator('.preview-body img')).toHaveCount(0);
  await panel.getByRole('button', { name: 'Paste as plain text' }).click();
  await expect(panel.locator('pre .heading')).toHaveCount(0);
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args)
    .toEqual({
      id: 'split-example',
      mode: 'default',
      plain: true,
    });
});

test('preview picks sentences and clears a partial selection before leaving', async ({ page }) => {
  const panel = await preview(page, '第一句。第二句！第三句。');
  const input = page.getByRole('combobox');
  await expect(panel.locator('pre [data-part]')).toHaveCount(3);
  await input.press('ArrowRight');
  await input.press('Shift+ArrowDown');
  await expect(panel.locator('footer')).toContainText('2 sentences selected');
  await input.press('Escape');
  await expect(panel.locator('pre .picked')).toHaveCount(0);
  expect(await calls(page, 'hide_quickbar')).toEqual([]);
  await panel.getByText('第二句！', { exact: true }).click();
  await panel.locator('footer .qb-go').click();
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { text: '第二句！', mode: 'default' } }]);
  expect(await calls(page, 'paste_clip')).toEqual([]);
});

test('selected table cells retain row and column boundaries', async ({ page }) => {
  const panel = await preview(page, 'item\tcount\tprice\nA\t002\t30\nB\t8\t40');
  const cells = panel.locator('[data-part]');
  await expect(cells).toHaveCount(9);
  await cells.nth(4).hover();
  await page.mouse.down();
  await cells.nth(8).hover();
  await page.mouse.up();
  await expect(panel.locator('[data-part][aria-pressed=true]')).toHaveText([
    '002',
    '30',
    '8',
    '40',
  ]);
  await page.keyboard.press('Control+c');
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([
      {
        cmd: 'use_draft',
        args: {
          mode: 'copy',
          plain: false,
          cells: [
            ['002', '30'],
            ['8', '40'],
          ],
        },
      },
    ]);
  await panel.getByRole('button', { name: 'Paste in order' }).click();
  await expect
    .poll(() => calls(page, 'start_fragment_sequence'))
    .toEqual([{ cmd: 'start_fragment_sequence', args: { fragments: ['002', '30', '8', '40'] } }]);
});

test('file preview sends selected indices instead of file names', async ({ page }) => {
  await page.locator('#clip-item-clip-4').hover();
  const file = page.locator('aside li').nth(1).locator('[data-part]');
  await file.click();
  await expect(file).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_file_selection'))
    .toEqual([
      { cmd: 'use_file_selection', args: { mode: 'default', id: 'clip-4', indices: [1] } },
    ]);
  expect(await calls(page, 'paste_clip', 'use_draft')).toEqual([]);
});

test('one click on recognized text pastes a complete line', async ({ page }) => {
  await page.locator('#clip-item-clip-9').hover();
  await page.locator('aside [data-line="1"]').first().click();
  await expect(page.locator('aside footer')).toContainText('1 area selected');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { mode: 'default', text: 'Review  design notes' } }]);
});
