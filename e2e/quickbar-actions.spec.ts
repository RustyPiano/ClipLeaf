import { test, expect } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock, expectMenu, take, save, organize } from './quickbar-fixture';

useQuickbarMock();

test('actions filter by name, pinyin and initials, preview results, and restore search and scroll', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await input.fill('many');
  await expect(page.getByRole('grid')).toHaveAttribute('aria-rowcount', '1000');
  for (let i = 0; i < 22; i++) await input.press('ArrowDown');
  const scroll = await page.locator('#clipboard-results').evaluate((el) => el.scrollTop);
  await input.press('Meta+k');
  const search = page.getByPlaceholder('Search actions');
  await expect(search).toBeFocused();
  for (const term of ['file', 'wenjianming', 'zcwjm']) {
    await search.fill(term);
    await expect(page.getByRole('menuitem')).toHaveCount(term === 'file' ? 3 : 1);
    await expect(page.locator('#menu-entries hr')).toHaveCount(0);
    await expect(search).toHaveAttribute('aria-activedescendant', 'action-filename');
  }
  await search.fill('case');
  await search.press('ArrowDown');
  await search.press('Enter');
  await expect(page.locator('aside pre').first()).toHaveText('clipboard entry 22');
  await page.keyboard.press('Escape');
  await expect(input).toHaveValue('many');
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-22');
  await expect(page.locator('#clip-item-clip-22')).toBeInViewport();
  expect(await page.locator('#clipboard-results').evaluate((el) => el.scrollTop)).toBe(scroll);
  expect(await calls(page, 'search_clips')).toHaveLength(1);
  expect(await calls(page, 'paste_clip', 'use_draft', 'hide_quickbar')).toEqual([]);
});

test('action Enter ignores composition and takes the preview exactly once', async ({ page }) => {
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  const action = page.getByPlaceholder('Search actions');
  await action.fill('uppercase');
  await expect(page.locator('#action-upper')).toBeVisible();
  await action.evaluate((el) => {
    for (const options of [{ isComposing: true }, { keyCode: 229 }]) {
      el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, ...options }));
    }
  });
  await action.dispatchEvent('compositionstart');
  await action.press('Enter');
  await action.dispatchEvent('compositionend');
  await expect(action).toBeFocused();
  await action.press('Enter');
  await expect(page.locator('aside pre').first()).toContainText('KEEP COMMON ACTIONS');
  const expected = await page.locator('aside pre').first().textContent();
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft', 'paste_clip', 'update_clip_content'))
    .toEqual([{ cmd: 'use_draft', args: { text: expected, mode: 'default' } }]);
});

test('action results overlay the list in a narrow window and support opposite mode', async ({
  page,
}) => {
  await page.setViewportSize({ width: 510, height: 450 });
  await page.evaluate(() => {
    (window as any).autoPaste = false;
    (window as any).emitTestEvent('settings-changed');
  });
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  await page.getByPlaceholder('Search actions').fill('zdx');
  await page.locator('#action-upper').click();
  await expect(page.locator('aside pre').first()).toContainText('KEEP COMMON ACTIONS');
  await expect(page.locator('aside footer button').last()).toContainText('Copy');
  await input.press('Control+Enter');
  await expect.poll(async () => (await calls(page, 'use_draft'))[0]?.args.mode).toBe('opposite');
});

test('multi-selection actions preview in selection order and preserve selection on Escape', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await input.press('Shift+ArrowDown');
  await input.press('Control+k');
  await expectMenu(page, [['merge', 'sequence', 'row', 'column'], ['pin'], ['delete']]);
  await page.locator('#action-merge').click();
  await expect(page.locator('aside pre')).toContainText('developer.apple.com');
  await input.press('Escape');
  await expect(page.getByRole('row', { selected: true })).toHaveCount(2);
  await input.press('Shift+F10');
  await expectMenu(page, [['merge', 'sequence', 'row', 'column'], ['pin'], ['delete']]);
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clips'))
    .toEqual([{ cmd: 'paste_clips', args: { ids: ['clip-0', 'clip-1'], mode: 'default' } }]);
});

test('actions transform the full clip beyond the detail limit', async ({ page }) => {
  const input = page.getByRole('combobox');
  await input.fill('large');
  await expect(page.locator('#clip-item-large')).toBeVisible();
  await input.press('Control+k');
  await expect(page.locator('#action-transform')).toBeVisible();
  await expect(page.locator('#action-split')).toHaveCount(0);
  await page.getByPlaceholder('Search actions').fill('upper');
  await page.locator('#action-upper').click();
  await input.press('Enter');
  await expect
    .poll(async () =>
      page.evaluate(() =>
        (window as any).calls.find((entry: any) => entry.cmd === 'use_draft')?.args.text.slice(-9)
      )
    )
    .toBe('LONG TAIL');
});

test('late QR preview cannot take a result after canceling the result', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = (cmd: string, args: any) =>
      cmd === 'decode_qr_code'
        ? new Promise((resolve) => (w.finishQr = resolve))
        : invoke(cmd, args);
  });
  const input = page.getByRole('combobox');
  await input.press('ArrowDown');
  await input.press('ArrowDown');
  await input.press('Control+k');
  await page.locator('#action-scan').click();
  await page.waitForFunction(() => !!(window as any).finishQr);
  await input.press('Enter');
  await input.press('Escape');
  await page.evaluate(() => (window as any).finishQr('old'));
  await expect(page.locator('#clipboard-results')).toBeVisible();
  expect(await calls(page, 'use_draft', 'copy_plain_text', 'paste_clip')).toEqual([]);
});

test('reveal lists each available basename', async ({ page }) => {
  await page.locator('#clip-item-clip-4 .clip-hit').click({ button: 'right' });
  await page.locator('#action-reveal').click();
  await expect(page.locator('#submenu [role=menuitem]')).toHaveText(['report.pdf', 'budget.xlsx']);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'reveal_in_folder'))[0]?.args.paths)
    .toEqual(['/tmp/budget.xlsx']);
});

test('the rich text menu offers formatting and the favorite shortcut still works', async ({
  page,
}) => {
  await page.locator('#clip-item-clip-3 .clip-hit').click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Format JSON' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Paste as plain text' })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByRole('combobox').press('Control+p');
  await expect.poll(async () => (await calls(page, 'toggle_pin'))[0]?.args.id).toBe('clip-3');
});

for (const [id, groups] of [
  [0, [take, ['split', 'transform'], save, organize, ['delete']]],
  [1, [take, ['open', 'qr'], save, organize, ['delete']]],
  [
    2,
    [
      take,
      ['scan', 'compress'],
      ['copyFile', 'saveFile', 'paths', 'sendToPhone'],
      ['pin', 'annotate', 'label', 'selectMultiple', 'source'],
      ['delete'],
    ],
  ],
  [3, [[...take, 'format'], ['formatJson', 'compactJson'], save, organize, ['delete']]],
  [
    4,
    [
      take,
      ['reveal'],
      ['paths', 'sendToPhone'],
      ['pin', 'label', 'selectMultiple', 'source'],
      ['delete'],
    ],
  ],
] as [number, string[][]][]) {
  test(
    'item action groups for ' + ['multiline text', 'link', 'image', 'JSON', 'files'][id],
    async ({ page }) => {
      await page.locator('#clip-item-clip-' + id + ' .clip-hit').click({ button: 'right' });
      await expectMenu(page, groups);
      await expect(page.locator('#menu-entries button > svg:first-child')).toHaveCount(
        groups.flat().length
      );
    }
  );
}

test('pointer and keyboard share exactly one highlight without focus outlines', async ({
  page,
}) => {
  await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
  const menu = page.getByRole('menu');
  await expect(menu).toBeFocused();
  const active = menu.locator('[data-active=true]');
  await expect(active).toHaveCount(0);
  await page.locator('#action-copy').hover();
  await expect(active).toHaveId('action-copy');
  await page.keyboard.press('ArrowDown');
  await expect(active).toHaveId('action-split');
  await expect(menu).toHaveAttribute('aria-activedescendant', 'action-split');
  expect(
    await menu
      .getByRole('menuitem')
      .evaluateAll((nodes) => nodes.every((node) => getComputedStyle(node).outlineStyle === 'none'))
  ).toBe(true);
});

test('screenshots cover the text submenu with arrows, hover and diagonal movement', async ({
  page,
}, info) => {
  await page.keyboard.press('Shift+F10');
  const transform = page.locator('#action-transform');
  await transform.hover();
  const submenu = page.locator('#submenu');
  await expect(submenu).toBeVisible();
  await expect(submenu.getByRole('menuitem')).toHaveText([
    'Remove duplicate lines',
    'Sort lines',
    'Uppercase',
    'Lowercase',
    'Capitalize words',
    'Convert to filename',
  ]);
  await submenu.evaluate((node) =>
    Promise.all(node.getAnimations().map((animation) => animation.finished))
  );
  await page.screenshot({
    path: info.outputPath('quickbar-transform.png'),
    animations: 'disabled',
  });
  const target = (await page.locator('#action-filename').boundingBox())!;
  await page.mouse.move(target.x + target.width / 2, target.y + target.height / 2, { steps: 10 });
  await expect(page.locator('#action-filename')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('ArrowLeft');
  await expect(submenu).toHaveCount(0);
  await expect(transform).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('#action-unique')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Escape');
  await expect(transform).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
});

test('gear groups window commands and the count has a unit', async ({ page }) => {
  const footer = page.locator('.qb-footer');
  await expect(footer).toContainText(/\d+\+ items/);
  await expect(footer.getByRole('button', { name: 'More', exact: true })).toHaveCount(0);
  const gear = footer.getByRole('button', { name: 'Settings and more' });
  await expect(gear).toHaveAttribute('title', 'Settings and more');
  await gear.click();
  const linux = await page.evaluate(() => /linux/i.test(navigator.userAgent));
  await expectMenu(page, [
    linux ? ['newPinned', 'phone', 'pause'] : ['newPinned', 'phone', 'keepOpen', 'pause'],
    ['delete'],
    ['shortcuts'],
    ['settings'],
  ]);
  await page.locator('#action-shortcuts').click();
  await expect(page.locator('#submenu')).toContainText('More actions');
  await page.keyboard.press('Escape');
  await page.getByRole('menuitem', { name: 'Settings…' }).click();
  await expect.poll(() => calls(page, 'open_settings_window')).toHaveLength(1);
});

for (const [platform, visible] of [
  ['Windows NT 10.0', true],
  ['Linux', false],
] as const) {
  test(`source menu exclusion on ${platform}`, async ({ page }) => {
    await page.addInitScript((value) => {
      Object.defineProperty(navigator, 'userAgent', { get: () => value });
    }, platform);
    await page.reload();
    await expect(page.getByRole('row').first()).toBeVisible();
    await page.locator('#clip-item-clip-1 .clip-hit').click({ button: 'right' });
    await page.locator('#action-source').hover();
    await expect(page.locator('#action-filter')).toBeVisible();
    await expect(page.locator('#action-exclude')).toHaveCount(visible ? 1 : 0);
    if (visible) await expect(page.locator('#action-exclude')).toContainText('Stop recording from');
  });
}

test('featured actions and fixed controls follow selection only with the preview hidden', async ({
  page,
}) => {
  const controls = page.locator('.row-actions');
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('aside footer .featured button')).toHaveText(['Open link', 'QR code']);
  await expect(page.locator('aside footer .featured-label:visible')).toHaveCount(2);
  await expect(controls).toHaveCount(0);
  await page.keyboard.press('Control+Shift+i');
  const row = page.locator('#clip-item-clip-1');
  const buttons = row.locator('.row-actions button');
  const labels = ['Open link', 'Show QR code', 'Copy', 'Favorite', 'Delete', 'Item actions'];
  await expect(buttons).toHaveCount(labels.length);
  for (const [index, label] of labels.entries()) {
    await expect(buttons.nth(index)).toHaveAccessibleName(label);
    await expect(buttons.nth(index)).toHaveAttribute('title', label);
  }
  await expect(row.locator('.featured span').first()).toBeVisible();
  await expect(controls).toHaveCount(1);
  await expect(row.locator('.featured svg').first()).toHaveCSS('width', '14px');
  await expect(row.locator('.row-action-btn:not(.featured) svg').first()).toHaveCSS(
    'width',
    '16px'
  );
  await page.setViewportSize({ width: 560, height: 500 });
  await expect(row.locator('.featured span:visible')).toHaveCount(0);
  await expect(row.locator('.featured svg:visible')).toHaveCount(2);
  await expect(row.locator('.featured svg').first()).toHaveCSS('width', '16px');
  await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(resolve)));
  await page.keyboard.press('Control+Shift+i');
  await expect(controls).toHaveCount(0);
  await expect(page.locator('aside footer .featured button')).toHaveCount(2);
  await page.keyboard.press('Escape');
  await row.getByRole('button', { name: 'Copy', exact: true }).click();
  await expect(row.getByRole('button', { name: 'Copied' })).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await expect(row.locator('.row-actions')).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-2 .row-actions')).toBeVisible();
  await page.keyboard.press('Shift+ArrowDown');
  await expect(controls).toHaveCount(0);
});

for (const preview of [true, false]) {
  test(
    'loading details preserves fixed button positions with preview ' + preview,
    async ({ page }) => {
      if (!preview) await page.keyboard.press('Control+Shift+i');
      await page.evaluate(() => {
        const w = window as any;
        const invoke = w.__TAURI_INTERNALS__.invoke;
        w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
          if (cmd === 'get_clip' && args.id === 'clip-1')
            await new Promise<void>((resolve) => (w.releaseDetail = resolve));
          return invoke(cmd, args);
        };
      });
      await page.keyboard.press('ArrowDown');
      await page.waitForFunction(() => !!(window as any).releaseDetail);
      const bar = page.locator(preview ? 'aside footer' : '.row-actions');
      const copy = bar.getByRole('button', { name: 'Copy', exact: true });
      const qr = bar.getByRole('button', { name: 'Show QR code' });
      await expect(qr).toHaveCount(0);
      await copy.hover();
      const before = await copy.boundingBox();
      await page.evaluate(() => (window as any).releaseDetail());
      await expect(qr).toBeVisible();
      expect(await copy.boundingBox()).toEqual(before);
      await qr.click();
      await expect(page.locator('[data-result=qr]')).toBeVisible();
      await expect(page.locator('.row-actions')).toHaveCount(0);
    }
  );
}

test('copy-only mode puts Paste on the selected row', async ({ page }) => {
  await page.evaluate(() => {
    (window as any).autoPaste = false;
    (window as any).emitTestEvent('settings-changed');
  });
  await page.keyboard.press('Control+Shift+i');
  await page.locator('.row-actions').getByRole('button', { name: 'Paste', exact: true }).click();
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.mode).toBe('opposite');
});

for (const preview of [true, false]) {
  test(
    'menu tip highlights the only visible menu button with preview ' + preview,
    async ({ page }) => {
      await page.evaluate(() => localStorage.setItem('learned-firstUse', '3'));
      if (!preview) await page.keyboard.press('Control+Shift+i');
      await page.keyboard.press('ArrowDown');
      await expect(page.locator('.qb-hints')).toContainText('Right-click or click …');
      const highlighted = page.locator('.suggested[aria-haspopup=menu]');
      await expect(highlighted).toHaveCount(1);
      await expect(highlighted).toBeVisible();
      expect(await highlighted.evaluate((node) => !!node.closest('aside'))).toBe(preview);
    }
  );
}

for (const id of [2, 4]) {
  test('drag tip requires a local ' + (id === 2 ? 'image' : 'file'), async ({ page }) => {
    const now = Date.now();
    await page.clock.install({ time: now });
    await page.clock.pauseAt(now + 1000);
    await page.clock.runFor(900);
    await expect(page.locator('.qb-hints')).not.toContainText('Drag this row');
    for (let i = 0; i < id; i++) await page.keyboard.press('ArrowDown');
    await page.clock.runFor(900);
    await expect(page.locator('.qb-hints')).toContainText('Drag this row');
    await page.keyboard.press('ArrowDown');
    await expect(page.locator('.qb-hints')).not.toContainText('Drag this row');
  });
}

test('menu discovery follows the first use tip and points at the preview menu', async ({
  page,
}) => {
  await page.evaluate(() => localStorage.setItem('learned-firstUse', '0'));
  await page.reload();
  const hint = page.locator('.qb-hints');
  await expect(hint).toContainText('Click a row to paste');
  await hint.getByRole('button', { name: 'Got it' }).click();
  await page.evaluate(() => {
    const w = window as any;
    w.emitTestEvent('quickbar-hidden');
  });
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  await expect(hint).toContainText('Right-click or click …');
  await expect(page.locator('aside header .suggested')).toHaveAccessibleName('Item actions');
  await page.locator('aside header .suggested').click();
  await expect(hint).not.toContainText('Right-click');
});

test('result closes on keyboard selection, menu and edit without changing history', async ({
  page,
}) => {
  for (const key of ['ArrowDown', 'Control+k', 'Control+e']) {
    await page.locator('#clip-item-clip-3 .clip-hit').click({ button: 'right' });
    await page.locator('#action-formatJson').click();
    await expect(page.locator('[data-result=formatJson]')).toBeVisible();
    await expect(page.locator('#clipboard-results')).toBeVisible();
    await expect(page.locator('.qb-hints button')).toHaveCount(0);
    await page.keyboard.press(key);
    await expect(page.locator('[data-result]')).toHaveCount(0);
    if (key === 'ArrowDown')
      await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-active', 'true');
    else {
      await expect(
        page.locator(key === 'Control+k' ? '#menu-entries' : 'aside textarea')
      ).toBeVisible();
      await page.keyboard.press('Escape');
    }
  }
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
});

test('right-click opens the stored link directly with preview hidden', async ({ page }) => {
  await page.getByRole('button', { name: 'Toggle preview' }).click();
  await page.locator('#clip-item-clip-1 .clip-hit').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Open link' }).click();
  await expect
    .poll(() => calls(page, 'open_clip_url'))
    .toEqual([{ cmd: 'open_clip_url', args: { id: 'clip-1' } }]);
  await expect(page.locator('aside, [role=menu]')).toHaveCount(0);
});

test('row and preview menus match right-click, align to the button and work from the keyboard', async ({
  page,
}) => {
  const row = page.locator('#clip-item-clip-1');
  const menu = page.getByRole('menu');
  const items = menu.getByRole('menuitem');
  await row.locator('.clip-hit').click({ button: 'right' });
  await expect(items).toHaveText([
    /^\s*Paste/,
    /^\s*Copy/,
    'Open link',
    'Show QR code',
    'Copy as file',
    'Save as file',
    'Send to phone',
    /^\s*Favorite/,
    /^\s*Edit content/,
    'Edit label',
    'Select multiple',
    /^\s*From A Very Long/,
    /^\s*Delete/,
  ]);
  await expect(menu.getByRole('separator')).toHaveCount(4);
  const commands = await items.allTextContents();
  await page.keyboard.press('Escape');
  await row.hover();
  for (const container of [page.locator('aside header'), row]) {
    if (container === row) {
      await page.keyboard.press('Control+Shift+i');
      await expect(row.getByRole('button', { name: 'Show QR code' })).toBeVisible();
      await row.evaluate((el) =>
        Promise.all(
          el
            .closest('.qb-body')!
            .getAnimations()
            .map((animation) => animation.finished)
        )
      );
    }
    const button = container.getByRole('button', { name: 'Item actions' });
    const bounds = (await button.boundingBox())!;
    await button.click();
    await expect(button).toHaveAttribute('aria-expanded', 'true');
    await expect(items).toHaveText(commands);
    await expect
      .poll(async () => {
        const box = (await menu.boundingBox())!;
        return Math.abs(box.x + box.width - bounds.x - bounds.width);
      })
      .toBeLessThan(2);
    await menu.evaluate((el) =>
      Promise.all(el.getAnimations({ subtree: true }).map((animation) => animation.finished))
    );
    const box = (await menu.boundingBox())!;
    const fitsBelow = box.y >= bounds.y + bounds.height;
    const keptInWindow = Math.abs(box.y + box.height - (page.viewportSize()!.height - 6)) < 1;
    expect(fitsBelow || keptInWindow).toBe(true);
    await page.keyboard.press('Escape');
  }
  await page.keyboard.press('Shift+F10');
  await page.keyboard.press('ArrowUp');
  await expect(menu).toHaveAttribute('aria-activedescendant', 'action-delete');
  for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowDown');
  await expect(menu).toHaveAttribute('aria-activedescendant', 'action-open');
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(page, 'open_clip_url')).toHaveLength(1);
});

test('QR shows only Done and JSON formatting stays beside the list', async ({ page }) => {
  const link = page.locator('#clip-item-clip-1');
  await link.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Show QR code' }).click();
  await expect(page.locator('aside svg[role=img]')).toBeVisible();
  await expect(page.locator('aside footer button')).toHaveText([/^Done/]);
  await page.locator('aside footer button').click();
  await expect(link).toHaveAttribute('data-active', 'true');
  await expect(page.getByRole('combobox')).toBeFocused();
  await page.locator('#clip-item-clip-3').hover();
  await page.locator('aside footer').getByRole('button', { name: 'Format JSON' }).click();
  await expect(page.locator('[data-result=formatJson]')).toBeVisible();
  await expect(page.locator('aside pre').first()).toContainText('"autoPaste": true');
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
});

test('preview footer opens links, reveals files and splits multiline text directly', async ({
  page,
}) => {
  const bar = page.locator('aside footer');
  await page.locator('#clip-item-clip-1').hover();
  await bar.getByRole('button', { name: 'Open link' }).click();
  await expect
    .poll(() => calls(page, 'open_clip_url'))
    .toEqual([{ cmd: 'open_clip_url', args: { id: 'clip-1' } }]);
  await page.locator('#clip-item-clip-4').hover();
  await bar.getByRole('button', { name: /Reveal in Finder|Show in folder/ }).click();
  await expect
    .poll(() => calls(page, 'reveal_in_folder'))
    .toEqual([
      { cmd: 'reveal_in_folder', args: { paths: ['/tmp/report.pdf', '/tmp/budget.xlsx'] } },
    ]);
  await page.locator('#clip-item-clip-0').hover();
  await bar.getByRole('button', { name: 'Split paste', exact: true }).click();
  await expect(page.getByRole('region', { name: 'Split paste' })).toBeVisible();
  await expect(page.locator('#menu-entries')).toHaveCount(0);
});

test('a narrow preview keeps the featured icon and a menu near the bottom stays in bounds', async ({
  page,
}) => {
  await page.setViewportSize({ width: 620, height: 400 });
  await page.locator('#clip-item-clip-1').hover();
  const open = page.locator('aside footer').getByRole('button', { name: 'Open link' });
  await expect(open).toHaveAttribute('title', 'Open link');
  await expect(open.locator('svg')).toBeVisible();
  await expect(
    page
      .locator('aside footer')
      .getByRole('button', { name: 'Show QR code' })
      .locator('.featured-label')
  ).toBeHidden();
  await page.keyboard.press('Control+Shift+i');
  const row = page.locator('#clip-item-clip-3');
  await row.hover();
  await row.getByRole('button', { name: 'Item actions' }).click();
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem', { name: 'Format JSON' })).toBeVisible();
  await expect(menu).toBeInViewport({ ratio: 1 });
});

test('only hovering the glyph shows the selection circle and footer shortcuts are plain text', async ({
  page,
}) => {
  const row = page.locator('#clip-item-clip-0');
  await row.hover();
  await expect(row.locator('.clip-check')).toBeHidden();
  await expect(row.locator('.row-actions button')).toHaveCount(0);
  await row.locator('.clip-glyph').hover();
  await expect(row.locator('.clip-check')).toBeVisible();
  const hints = page.locator('.qb-footer [aria-live]');
  await expect(hints).toContainText('More actions');
  await expect(hints.locator('button')).toHaveCount(0);
});

test('the menu starts multiple selection and the second item enables paste in order', async ({
  page,
}) => {
  const bar = page.locator('.qb-filter-bar');
  const sequence = bar.getByRole('button', { name: 'Paste in order' });
  await page.locator('#clip-item-clip-1').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Select multiple' }).click();
  await expect(page.locator('#clip-item-clip-1')).toHaveAttribute('data-multi', 'true');
  await expect(sequence).toHaveCount(0);
  await page.locator('#clip-item-clip-0 .clip-hit').click();
  await expect(sequence).toBeVisible();
  await bar.getByRole('button', { name: 'More actions' }).click();
  await expect(page.locator('#action-row')).toBeVisible();
  await expect(page.locator('#action-column')).toBeVisible();
  await page.keyboard.press('Escape');
  await sequence.click();
  await expect
    .poll(async () => (await calls(page, 'start_paste_sequence'))[0]?.args.ids)
    .toEqual(['clip-1', 'clip-0']);
});
