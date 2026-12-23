import { test, expect, type Page } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock, showTemplate } from './quickbar-fixture';

useQuickbarMock();

async function preview(page: Page, text: string, html: string | null = null) {
  await page.evaluate(({ text, html }) => (window as any).splitExample(text, html), { text, html });
  await expect(page.locator('#clip-item-split-example')).toBeVisible();
  await page.locator('#quickbar-search').press('ArrowDown');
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

test('clicking the current row uses the selected line only', async ({ page }) => {
  const panel = await preview(page, 'First line\nSecond line');
  await panel.locator('[data-part="1"]').click();
  await page.locator('#clip-item-split-example .clip-hit').click();
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { text: 'Second line', mode: 'default' } }]);
  expect(await calls(page, 'paste_clip')).toEqual([]);
});

test('saving rich text creates a separate plain copy and undo removes only the copy', async ({
  page,
}) => {
  const panel = await preview(page, 'Notes', '<p><strong>Notes</strong></p>');
  await panel.getByRole('button', { name: 'Edit content' }).click();
  await panel.locator('textarea').fill('Updated notes');
  await panel.locator('textarea').press('Control+s');
  await expect(panel.locator('pre')).toHaveText('Updated notes');
  await expect(page.locator('#clip-item-split-example')).toContainText('Notes');
  expect(await calls(page, 'update_clip_content')).toEqual([]);
  await page.keyboard.press('Control+z');
  await expect(page.locator('#clip-item-plain-split-example')).toHaveCount(0);
  await expect(panel.locator('pre')).toHaveText('Notes');
  await expect(panel.getByRole('button', { name: 'Paste as plain text' })).toBeVisible();
});

test('clicked template occurrence is editable, and edited template can be used once', async ({
  page,
}) => {
  await showTemplate(page, 'Hi {{name}}, {{message}} / {{name}}', 'Offer');
  await page.locator('aside .slot').nth(1).click();
  await expect(page.locator('aside textarea').nth(1)).toBeFocused();
  await page.locator('aside textarea').last().fill('Jay');
  await expect(page.locator('aside textarea').first()).toHaveValue('Jay');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+e');
  await page.locator('aside textarea').fill('Hey {{who}} · {{clipboard}}');
  await page.locator('aside textarea').press('Control+Enter');
  const who = page.getByRole('textbox', { name: 'who' });
  await expect(who).toBeFocused();
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
  await who.fill('Jay');
  await who.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { text: 'Hey Jay · Offer', mode: 'default' } }]);
  expect(await calls(page, 'save_plain_copy', 'update_clip_content')).toEqual([]);
});

test('selected files can be used one at a time in file order', async ({ page }) => {
  await page.locator('#clip-item-clip-4').hover();
  const files = page.locator('aside li [data-part]');
  await files.last().click();
  await files.first().click();
  await page.locator('aside').getByRole('button', { name: 'Paste in order' }).click();
  await expect
    .poll(() => calls(page, 'start_file_sequence'))
    .toEqual([
      {
        cmd: 'start_file_sequence',
        args: { id: 'clip-4', indices: [0, 1], withoutLocation: false },
      },
    ]);
  expect(await calls(page, 'start_fragment_sequence')).toEqual([]);
});

test('photo metadata removal is previewed before the file is used', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    w.fileInfo = { 'clip-8': [{ bytes: 2048, thumbnail: w.readImage('thumb', 'clip-9') }] };
  });
  await page.locator('#clip-item-clip-8').hover();
  await expect(page.locator('aside img.photo')).toBeVisible();
  await expect(page.locator('aside li')).toContainText('2.0 KB');
  const remove = page.locator('aside footer').getByRole('button', { name: 'Remove location data' });
  await remove.click();
  await expect(remove).toHaveAttribute('aria-pressed', 'true');
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args.action)
    .toBe('withoutLocation');
});

test('expanded image keeps selected text and limits zoom to 8x', async ({ page }) => {
  await page.locator('#clip-item-clip-9').hover();
  await page.locator('aside [data-line="1"]').first().click();
  await page.keyboard.press('Space');
  const editor = page.getByRole('region', { name: 'Annotate' });
  await expect(editor.getByRole('button', { name: 'Select text' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(editor.locator('.selected')).toHaveCount(1);
  for (let i = 0; i < 7; i++) await page.keyboard.press('Control+=');
  await expect(editor.getByRole('button', { name: 'Reset zoom' })).toHaveText('800%');
  await expect(editor.getByRole('button', { name: 'Zoom in' })).toBeDisabled();
  await page.keyboard.press('Control+0');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { text: 'Review  design notes', mode: 'default' } }]);
  expect(await calls(page, 'save_annotation', 'paste_clip')).toEqual([]);
});
