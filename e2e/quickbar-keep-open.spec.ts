import { test, expect } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock, editRowLabel, showTemplate, keepQuickBarOpen } from './quickbar-fixture';

useQuickbarMock();

test.describe('Keep open', () => {
  test.use({ userAgent: 'Windows NT 10.0' });

  test('pin, drag regions, unpin and action search', async ({ page }) => {
    const header = page.locator('.qb-header');
    const previewHeader = page.locator('.qb-preview header');
    const drag = 'plugin:window|start_dragging';
    await header.click({ position: { x: 24, y: 3 } });
    expect(await calls(page, drag)).toHaveLength(0);
    await keepQuickBarOpen(page);
    await header.click({ position: { x: 24, y: 3 } });
    await previewHeader.click({ position: { x: 8, y: 3 } });
    expect(await calls(page, drag)).toHaveLength(2);
    const unpin = page.getByRole('button', { name: 'Unpin window' });
    await unpin.click();
    await expect(unpin).toHaveCount(0);
    await expect(header.getByRole('button', { name: 'Keep open' })).toHaveAttribute(
      'aria-pressed',
      'false'
    );
    expect(await calls(page, 'hide_quickbar')).toHaveLength(0);
    const search = page.getByRole('combobox');
    await search.press('Control+k');
    await expect(page.locator('#action-keepOpen')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await keepQuickBarOpen(page);
    await expect(unpin).toBeVisible();
    await expect(unpin).toHaveAttribute('aria-pressed', 'true');
    await search.press('Escape');
    await expect(unpin).toHaveCount(0);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(header.getByRole('button', { name: 'Keep open' })).toHaveAttribute(
      'aria-pressed',
      'false'
    );
    await search.press('Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
    expect((await calls(page, 'set_quickbar_keep_open')).map((c) => c.args.enabled)).toEqual([
      true,
      false,
      true,
    ]);
  });

  test('screenshots cover dark and narrow target labels, exit and copy mode', async ({
    page,
  }, info) => {
    await keepQuickBarOpen(page);
    const footer = page.locator('.qb-hints');
    await expect(page.locator('aside footer')).toContainText('Paste to PowerPoint');
    await page.evaluate(() =>
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }))
    );
    await expect(page.locator('html')).toHaveClass(/dark/);
    await page.screenshot({ path: info.outputPath('keep-open-dark.png') });
    const change = (target: string | null) =>
      page.evaluate((name) => {
        const w = window as any;
        w.pasteTarget = name;
        w.emitTestEvent('quickbar-target-changed');
      }, target);
    const long = 'Very long application name '.repeat(5).trim();
    await change(long);
    await page.setViewportSize({ width: 390, height: 480 });
    const label = footer.locator('[data-tip="Paste to ' + long + '"]');
    await expect(label).toHaveCSS('text-overflow', 'ellipsis');
    expect(await label.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
    expect(await footer.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    await page.screenshot({ path: info.outputPath('keep-open-narrow.png') });
    await change(null);
    await expect(label).toHaveCount(0);
    await page.locator('#quickbar-search').press('Enter');
    await expect(footer).toContainText('Copied. Automatic paste was unavailable');
    await page.evaluate(() => {
      const w = window as any;
      w.autoPaste = false;
      w.emitTestEvent('settings-changed');
    });
    await change('Notes');
    await page.locator('#quickbar-search').press('Enter');
    await expect(footer).toHaveText('Copied');
    await expect(footer).not.toContainText('Notes');
    await expect(footer).not.toContainText('Copied');
  });

  test('take preserves selection, order, scroll and search through blur and refocus', async ({
    page,
  }) => {
    await keepQuickBarOpen(page);
    const search = page.getByRole('combobox');
    const grid = page.locator('#clipboard-results');
    const reads = await calls(page, 'get_recent_clips');
    for (let i = 0; i < 20; i++) await search.press('ArrowDown');
    const scroll = await grid.evaluate((el) => el.scrollTop);
    expect(scroll).toBeGreaterThan(0);
    const order = () => grid.getByRole('row').evaluateAll((rows) => rows.map((row) => row.id));
    const before = await order();
    await search.press('Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
    await expect(search).toHaveAttribute('aria-activedescendant', 'clip-item-clip-20');
    expect(await order()).toEqual(before);
    expect(await grid.evaluate((el) => el.scrollTop)).toBe(scroll);
    expect(await calls(page, 'get_recent_clips')).toHaveLength(reads.length);
    await search.fill('many');
    await expect(grid).toHaveAttribute('aria-rowcount', '1000');
    await search.press('ArrowDown');
    const selected = await search.getAttribute('aria-activedescendant');
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await expect(page.getByPlaceholder('Search settings')).toBeFocused();
    await page.evaluate(() => {
      window.dispatchEvent(new Event('blur'));
      (window as any).emitTestEvent('quickbar-focus-search');
    });
    await expect(search).toBeFocused();
    await expect(search).toHaveValue('many');
    await expect(search).toHaveAttribute('aria-activedescendant', selected!);
    await search.press('Control+k');
    await page.getByPlaceholder('Search actions').fill('uppercase');
    await page.locator('#action-upper').click();
    await page.keyboard.press('Enter');
    await expect(page.locator('[data-result]')).toHaveCount(0);
    await expect(search).toHaveValue('many');
    await expect(search).toHaveAttribute('aria-activedescendant', selected!);
  });

  test('text and label drafts survive blur and opening settings', async ({ page }) => {
    await keepQuickBarOpen(page);
    await page.getByRole('combobox').press('Control+e');
    const text = page.locator('aside textarea');
    await text.fill('Still editing');
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await expect(page.getByPlaceholder('Search settings')).toBeFocused();
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await page.keyboard.press('Escape');
    await expect(page.locator('.settings-shell')).toHaveCount(0);
    await expect(text).toHaveValue('Still editing');
    await expect(text).toBeFocused();
    await page.keyboard.type(' now');
    await expect(text).toHaveValue('Still editing now');
    await text.press('Escape');
    const row = page.locator('#clip-item-clip-0');
    await row.hover();
    await editRowLabel(page, row);
    const label = row.getByRole('textbox');
    await label.fill('Label in progress');
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(label).toHaveValue('Label in progress');
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await expect(page.getByPlaceholder('Search settings')).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(label).toBeFocused();
    await expect(label).toHaveValue('Label in progress');
    expect(await calls(page, 'hide_quickbar', 'update_clip_content', 'set_clip_label')).toEqual([]);
  });

  test('mouse takes preserve rows until reopening, and a sequence dismisses the window', async ({
    page,
  }) => {
    await keepQuickBarOpen(page);
    for (const id of ['clip-1', 'clip-2']) {
      await page.locator('#clip-item-' + id + ' .clip-hit').click();
      await expect(page.locator('[data-active=true]')).toHaveId('clip-item-' + id);
      await expect(page.getByRole('row').first()).toHaveId('clip-item-clip-0');
    }
    expect((await calls(page, 'paste_clip')).map((call) => call.args.id)).toEqual([
      'clip-1',
      'clip-2',
    ]);
    const search = page.getByRole('combobox');
    await search.press('Escape');
    await expect.poll(() => calls(page, 'hide_quickbar')).toHaveLength(1);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(page.getByRole('row').first()).toHaveId('clip-item-clip-2');
    await keepQuickBarOpen(page);
    await search.press('Shift+ArrowDown');
    await page.getByRole('button', { name: /Paste in order/ }).click();
    await expect.poll(() => calls(page, 'start_paste_sequence')).toHaveLength(1);
    await expect(page.getByRole('button', { name: 'Unpin window' })).toHaveCount(0);
  });

  test('template fields survive blur and close after use', async ({ page }) => {
    await showTemplate(page, 'Hi {{Name}}');
    await keepQuickBarOpen(page);
    await page.locator('#quickbar-search').press('Enter');
    const field = page.getByRole('textbox', { name: 'Name' });
    await field.fill('Lee');
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(field).toHaveValue('Lee');
    await field.press('Enter');
    await expect(field).toHaveCount(0);
    expect((await calls(page, 'paste_clip'))[0].args.templateText).toBe('Hi Lee');
    await expect(page.getByRole('button', { name: 'Unpin window' })).toBeVisible();
  });
});

test.describe('Linux', () => {
  test.use({ userAgent: 'Linux' });
  test('does not offer Keep open', async ({ page }) => {
    await expect(page.getByRole('button', { name: 'Keep open' })).toHaveCount(0);
    await page.getByRole('combobox').press('Control+k');
    await expect(page.locator('#action-delete')).toBeVisible();
    await expect(page.locator('#action-keepOpen')).toHaveCount(0);
  });
});

test('favorite template fields, composition, multiline, escape and dark preview', async ({
  page,
}, testInfo) => {
  await showTemplate(page, 'Hi {{ Name }},\n{{Message}}\nThanks, {{Name}}');
  await expect(page.locator('aside pre button.slot')).toHaveCount(3);
  await page.keyboard.press('Enter');
  const name = page.getByRole('textbox', { name: 'Name', exact: true }).first();
  const message = page.getByRole('textbox', { name: 'Message', exact: true });
  await expect(name).toBeFocused();
  await expect(page.locator('aside textarea')).toHaveCount(3);
  for (const key of ['Enter', 'Escape']) {
    await name.dispatchEvent('keydown', { key, isComposing: true });
    await expect(name).toBeFocused();
  }
  await name.fill('小叶');
  await name.press('Enter');
  await expect(message).toBeFocused();
  await message.press('Shift+Tab');
  await expect(name).toBeFocused();
  await name.press('Tab');
  await message.fill('收到');
  await message.press('End');
  await message.press('Shift+Enter');
  await page.keyboard.insertText('明天见');
  await expect(message).toHaveValue('收到\n明天见');
  await expect(name).toHaveValue('小叶');
  await expect(page.locator('aside textarea').last()).toHaveValue('小叶');
  await page.evaluate(() =>
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }))
  );
  await expect(page.locator('html')).toHaveClass(/dark/);
  await page.screenshot({ path: testInfo.outputPath('template-dark.png') });
  await message.press('Escape');
  await expect(page.locator('#quickbar-search')).toBeFocused();
  await expect(page.locator('#quickbar-search')).toHaveAttribute(
    'aria-activedescendant',
    'clip-item-template'
  );
  expect(await calls(page, 'paste_clip', 'read_clipboard_text', 'hide_quickbar')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect(name).toHaveValue('');
  await name.fill('Lee');
  await name.press('Control+Enter');
  await expect(message).toBeFocused();
  await expect(page.getByText('Some fields are empty')).toBeVisible();
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await message.press('Control+Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args)
    .toEqual({
      id: 'template',
      mode: 'opposite',
      plain: true,
      templateText: 'Hi Lee,\n\nThanks, Lee',
    });
});

test('automatic template reads clipboard once and skips the editor', async ({ page }) => {
  await showTemplate(page, '{{日期}} {{CLIPBOARD}} / {{剪贴板}}', 'Offer');
  await page.clock.setFixedTime(new Date(2026, 11, 17, 12));
  await page.keyboard.press('Control+1');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args.templateText)
    .toBe('2026年12月17日 Offer / Offer');
  expect(await calls(page, 'read_clipboard_text')).toHaveLength(1);
  await expect(page.locator('aside textarea')).toHaveCount(0);
});

test('empty clipboard opens a narrow template and accepts manual text', async ({ page }) => {
  await page.setViewportSize({ width: 520, height: 460 });
  await page.clock.setFixedTime(new Date(2026, 11, 17, 12));
  await showTemplate(page, '{{date}}: {{clipboard}}');
  await page.locator('#clip-item-template .clip-hit').first().click();
  const field = page.getByRole('textbox', { name: 'clipboard', exact: true });
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('');
  await expect(page.locator('aside textarea')).toHaveCount(1);
  expect((await page.locator('aside').boundingBox())!.width).toBeGreaterThan(500);
  await field.fill('manual');
  await field.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args.templateText)
    .toBe('December 17, 2026: manual');
  expect(await calls(page, 'read_clipboard_text')).toHaveLength(1);
});

for (const entry of ['list', 'form', 'actions']) {
  test('literal template from ' + entry, async ({ page }) => {
    await showTemplate(page, '{{name}} {{clipboard}}', 'sample');
    if (entry === 'actions') {
      await page.keyboard.press('Control+k');
      await page.locator('#action-literal').click();
    } else {
      if (entry === 'form') {
        await page.keyboard.press('Enter');
        await expect(page.locator('aside textarea').first()).toBeFocused();
      }
      await page.keyboard.press('Alt+Enter');
    }
    await expect
      .poll(async () => (await calls(page, 'paste_clip'))[0]?.args)
      .toEqual({
        id: 'template',
        plain: true,
        mode: 'default',
      });
    expect(await calls(page, 'read_clipboard_text')).toHaveLength(entry === 'form' ? 1 : 0);
  });
}

for (const entry of ['preview', 'actions', 'menu']) {
  test('template copy from ' + entry, async ({ page }) => {
    await showTemplate(page, '{{Name}}');
    if (entry === 'actions') {
      await page.keyboard.press('Control+k');
      await page.locator('#action-copy').click();
    } else if (entry === 'menu') {
      await page.locator('#clip-item-template').click({ button: 'right' });
      await page.getByRole('menuitem', { name: /^Copy/ }).first().click();
    } else {
      await page.locator('aside').getByRole('button', { name: 'Copy', exact: true }).click();
    }
    const field = page.getByRole('textbox', { name: 'Name', exact: true });
    await expect(field).toBeFocused();
    await field.fill('Kim');
    await field.press('Enter');
    await expect
      .poll(async () => (await calls(page, 'paste_clip'))[0]?.args)
      .toEqual({
        id: 'template',
        plain: true,
        mode: 'opposite',
        templateText: 'Kim',
      });
  });
}
