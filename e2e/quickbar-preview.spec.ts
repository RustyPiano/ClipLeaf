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
      mode: 'paste',
      plain: true,
    });
});

async function holdPreview(page: Page, command: string, id: string) {
  await page.evaluate(
    ({ command, id }) => {
      const w = window as any;
      const invoke = w.__TAURI_INTERNALS__.invoke;
      const pending = new Promise<void>((resolve) => (w.releaseDetail = resolve));
      w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
        if (cmd === command && args.id === id) await pending;
        return invoke(cmd, args);
      };
    },
    { command, id }
  );
  return () => page.evaluate(() => (window as any).releaseDetail());
}

test('plain text keeps the same selectable lines while details arrive', async ({ page }) => {
  const release = await holdPreview(page, 'get_clip', 'split-example');
  const panel = await preview(page, '第一行\n第二行');
  const line = panel.locator('pre [data-part="1"]');
  await expect(line).toHaveText('第二行');
  const node = await line.elementHandle();
  await line.click();
  await release();
  await expect(panel.locator('.preview-body')).toHaveAttribute('aria-busy', 'false');
  expect(await node.evaluate((el) => el.isConnected)).toBe(true);
  await expect(panel.locator('pre .picked')).toHaveText('第二行');
});

test('a complete favorite renders fields on the first preview', async ({ page }) => {
  const release = await holdPreview(page, 'get_clip', 'template');
  await showTemplate(page, '你好，{{姓名}}！\n请确认{{日期}}的申请。');
  const slot = page.locator('aside pre .slot');
  await expect(slot).toHaveText('姓名');
  const before = await slot.boundingBox();
  await release();
  await expect(page.locator('aside .preview-body')).toHaveAttribute('aria-busy', 'false');
  expect(await slot.boundingBox()).toEqual(before);
  await slot.click();
  await expect(page.locator('aside textarea').first()).toBeFocused();
});

test('a rich table never renders as tab-separated text while loading', async ({ page }) => {
  const release = await holdPreview(page, 'get_clip_html', 'split-example');
  const panel = await preview(
    page,
    'A\tB\n1\t2',
    '<table><tr><td>A</td><td>B</td></tr><tr><td>1</td><td>2</td></tr></table>'
  );
  await expect(panel.locator('.preview-body')).toHaveAttribute('aria-busy', 'true');
  await expect(panel.locator('pre')).toHaveCount(0);
  await release();
  await expect(panel.locator('.cell-value')).toHaveText(['A', 'B', '1', '2']);
});

test('a single file keeps its name in place while the photo decodes', async ({ page }) => {
  const release = await holdPreview(page, 'file_info', 'clip-8');
  await page.evaluate(() => {
    const w = window as any;
    w.fileInfo = { 'clip-8': [{ bytes: 2048, thumbnail: w.readImage('thumb', 'clip-9') }] };
  });
  await page.locator('#clip-item-clip-8').hover();
  const name = page.locator('aside li .name');
  await expect(name).toBeVisible();
  const before = await name.boundingBox();
  await release();
  const photo = page.locator('aside img.photo');
  await expect(photo).toBeVisible();
  await photo.evaluate((img: HTMLImageElement) => img.decode());
  expect(await name.boundingBox()).toEqual(before);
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
    .toEqual([{ cmd: 'use_draft', args: { text: '第二句！', mode: 'paste' } }]);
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
          mode: 'copyAndStay',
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
    .toEqual([{ cmd: 'use_file_selection', args: { mode: 'paste', id: 'clip-4', indices: [1] } }]);
  expect(await calls(page, 'paste_clip', 'use_draft')).toEqual([]);
});

test('one click on recognized text pastes a complete line', async ({ page }) => {
  await page.locator('#clip-item-clip-9').hover();
  await page.locator('aside [data-line="1"]').first().click();
  await expect(page.locator('aside footer')).toContainText('1 area selected');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { mode: 'paste', text: 'Review  design notes' } }]);
});

test('clicking the current row uses the selected line only', async ({ page }) => {
  const panel = await preview(page, 'First line\nSecond line');
  await panel.locator('[data-part="1"]').click();
  await page.locator('#clip-item-split-example .clip-hit').click();
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { text: 'Second line', mode: 'paste' } }]);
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

test('oversized repeated template input keeps the last valid value for paste', async ({ page }) => {
  await showTemplate(page, '{{Name}}'.repeat(100));
  await page.keyboard.press('Enter');
  const field = page.locator('aside textarea').first();
  await field.fill('Jay');
  await field.evaluate((input: HTMLTextAreaElement) => {
    input.value = 'x'.repeat(500001);
    input.dispatchEvent(new InputEvent('input', { bubbles: true }));
  });
  await expect(page.getByText('Merged content cannot exceed 50 MB.')).toBeVisible();
  await expect(field).toHaveValue('Jay');
  await field.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args.templateText)
    .toBe('Jay'.repeat(100));
  await expect(field).toHaveCount(0);
  await page.unrouteAll({ behavior: 'wait' });
});

test('Tab and Shift+Tab visit a repeated template field once', async ({ page }) => {
  await showTemplate(page, '{{Name}} {{City}} {{Name}} {{Date of visit}}');
  await page.keyboard.press('Enter');
  const fields = page.locator('aside textarea');
  await expect(fields.first()).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(fields.nth(1)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(fields.last()).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(fields.nth(1)).toBeFocused();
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
    .toEqual([{ cmd: 'use_draft', args: { text: 'Hey Jay · Offer', mode: 'paste' } }]);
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
        args: { id: 'clip-4', indices: [0, 1] },
      },
    ]);
  expect(await calls(page, 'start_fragment_sequence')).toEqual([]);
});

async function selectPhoto(page: Page) {
  await page.evaluate(() => {
    const w = window as any;
    w.fileInfo = { 'clip-8': [{ bytes: 2048, thumbnail: w.readImage('thumb', 'clip-9') }] };
  });
  await page.locator('#clip-item-clip-8').hover();
  await expect(page.locator('aside img.photo')).toBeVisible();
  await expect(page.locator('aside li')).toContainText('2.0 KB');
  const remove = page.locator('aside footer').getByRole('button', { name: 'Remove location data' });
  await remove.click();
  await expect
    .poll(() => calls(page, 'set_without_location'))
    .toEqual([{ cmd: 'set_without_location', args: { id: 'clip-8', enabled: true } }]);
}

test('photo metadata removal persists across menus and closing the preview', async ({ page }) => {
  await selectPhoto(page);
  const keep = page.locator('aside footer').getByRole('button', { name: 'Keep location' });
  await expect(keep).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Control+k');
  await expect(page.locator('#action-withoutLocation')).toContainText('Keep location');
  await page.keyboard.press('Escape');
  await expect(keep).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Control+Shift+i');
  await expect(page.locator('#clip-item-clip-8')).toContainText('No location');
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args)
    .toEqual({ id: 'clip-8', mode: 'paste', plain: false });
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
    .toEqual([{ cmd: 'use_draft', args: { text: 'Review  design notes', mode: 'paste' } }]);
  expect(await calls(page, 'save_annotation', 'paste_clip')).toEqual([]);
});

test('mixed rich content keeps notes around the table in the preview', async ({ page }) => {
  const panel = await preview(
    page,
    'Internal note\nA\tB\nEnd',
    '<p>Internal note</p><table><tr><td>A</td><td>B</td></tr></table><p>End</p>'
  );
  await expect(panel.locator('.preview-body')).toHaveAttribute('aria-busy', 'false');
  await expect(panel.locator('pre [data-part]')).toHaveCount(3);
  await expect(panel.locator('pre')).toHaveText('Internal note\nA\tB\nEnd');
  await panel.locator('[data-part="1"]').click();
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { text: 'A\tB', mode: 'paste' } }]);
});

test('word selection survives expanding and panning an image', async ({ page }) => {
  await page.locator('#clip-item-clip-9').hover();
  await page.locator('aside [data-line="1"]').first().dblclick();
  await expect(page.locator('aside footer')).toContainText('6 characters selected');
  await page.keyboard.press('Space');
  const editor = page.getByRole('region', { name: 'Annotate' });
  await expect(editor.locator('.selected')).toHaveCount(1);
  await page.keyboard.press('Control+=');
  await page.keyboard.down('Space');
  await page.mouse.move(400, 250);
  await page.mouse.down();
  await page.mouse.move(430, 240);
  await page.mouse.up();
  await page.keyboard.up('Space');
  await expect(editor.locator('.selected')).toHaveCount(1);
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft', 'paste_clip'))
    .toEqual([{ cmd: 'use_draft', args: { text: 'Review', mode: 'paste' } }]);
});

test('Make field leaves existing fields and adjacent braces intact', async ({ page }) => {
  const original = 'Hello {{first name}}! {city}';
  await showTemplate(page, original);
  await page.keyboard.press('Control+e');
  const text = page.locator('aside textarea');
  for (const label of ['first name', 'irs', 'city']) {
    const start = original.indexOf(label);
    await text.evaluate(
      (node: HTMLTextAreaElement, [a, b]) => node.setSelectionRange(a, b),
      [start, start + label.length]
    );
    await page.getByRole('button', { name: 'Make field' }).click();
    await expect(text).toHaveValue(original);
    await expect(page.locator('.qb-toast-pill').first()).toContainText('braces');
  }
});

test('making a field uses editor offsets after a Windows line break', async ({ page }) => {
  await showTemplate(page, 'A\r\n姓名');
  await page.keyboard.press('Control+e');
  const text = page.locator('aside textarea');
  await text.evaluate((node: HTMLTextAreaElement) => node.setSelectionRange(2, 4));
  await page.getByRole('button', { name: 'Make field' }).click();
  await expect(text).toHaveValue('A\n{{姓名}}');
});

test('a new draft invalidates undo for the discarded draft', async ({ page }) => {
  const text = page.locator('aside textarea');
  await page.keyboard.press('Control+e');
  await text.fill('Old draft');
  await text.press('Escape');
  const undo = page.locator('.qb-toast-pill button');
  await expect(undo).toBeVisible();
  await page.keyboard.press('Control+e');
  await text.fill('Second draft');
  await expect(undo).toHaveCount(0);
  await expect(text).toHaveValue('Second draft');
});

test('dense JSON preserves all text without constructing a node per token', async ({ page }) => {
  const value = JSON.stringify(Array(40000).fill(0));
  const panel = await preview(page, value);
  const code = panel.locator('pre.code');
  await expect(code).toHaveText(value);
  expect(await code.locator('span').count()).toBeLessThan(8);
});

for (const sequence of [false, true]) {
  test(
    'location removal applies only to the chosen files in a ' + (sequence ? 'sequence' : 'bundle'),
    async ({ page }) => {
      await selectPhoto(page);
      await page.locator('#clip-item-clip-8 .clip-glyph').click();
      await page.locator('#clip-item-clip-4 .clip-glyph').click();
      if (sequence) {
        await page.locator('aside footer').getByRole('button', { name: 'Paste in order' }).click();
        await expect
          .poll(async () => (await calls(page, 'start_paste_sequence'))[0]?.args)
          .toEqual({ ids: ['clip-8', 'clip-4'] });
      } else {
        await page.keyboard.press('Enter');
        await expect
          .poll(async () => (await calls(page, 'paste_clips'))[0]?.args)
          .toEqual({
            ids: ['clip-8', 'clip-4'],
            mode: 'paste',
            bundleFiles: true,
          });
      }
    }
  );
}

test('extensionless file names stay in place as sizes load', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    const pending = new Promise<void>((resolve) => (w.release = resolve));
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'file_info' || cmd === 'get_clip') await pending;
      return invoke(cmd, args);
    };
    w.loadFolder();
    w.fileInfo = { folder: [{ directory: false, bytes: 2048 }] };
  });
  await page.locator('#clip-item-folder').hover();
  const file = page.locator('aside li');
  const name = file.locator('.name');
  await expect(name).toHaveText('Projects');
  const before = await name.boundingBox();
  await expect(file).toHaveText('Projects');
  await page.evaluate(() => (window as any).release());
  await expect(file).toContainText('2.0 KB');
  expect(await name.boundingBox()).toEqual(before);
  await page.keyboard.press('Control+k');
  await expect(page.locator('#action-sendToPhone')).toBeVisible();
});

test('plain output shows notes that are absent from the HTML table', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    w.__setPasteFormat('takePlain');
    w.emitTestEvent('settings-changed');
  });
  const panel = await preview(
    page,
    'Internal notes\nA\tB',
    '<table><tr><td>A</td><td>B</td></tr></table>'
  );
  await expect(panel.locator('pre')).toContainText('Internal notes');
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.plain).toBe(true);
});

test('undoing a deletion restores the photo privacy choice', async ({ page }) => {
  await selectPhoto(page);
  await page.keyboard.press('Control+Backspace');
  await expect(page.locator('#clip-item-clip-8')).toHaveCount(0);
  await page.keyboard.press('Control+z');
  const row = page.locator('#clip-item-clip-8');
  await expect(row).toBeVisible();
  await row.hover();
  await expect(
    page.locator('aside footer').getByRole('button', { name: 'Keep location' })
  ).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args)
    .toEqual({ id: 'clip-8', mode: 'paste', plain: false });
});
