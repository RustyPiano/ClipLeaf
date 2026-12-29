import { test, expect } from '@playwright/test';
import { calls, hold } from './tauri-mock';
import { expectMotion, record } from './motion';
import { useQuickbarMock, expectMenu, take, save, organize } from './quickbar-fixture';

useQuickbarMock();

for (const autoPaste of [false, true]) {
  test(
    'inline, preview and selection shortcuts follow auto paste ' + autoPaste,
    async ({ page }) => {
      await page.evaluate((enabled) => {
        for (const tip of ['menu', 'drag', 'firstUse', 'edit', 'sequence'])
          localStorage.setItem('learned-' + tip, '3');
        (window as any).autoPaste = enabled;
        (window as any).emitTestEvent('settings-changed');
      }, autoPaste);
      const primary = autoPaste ? 'Paste' : 'Copy';
      const alternate = autoPaste ? 'Copy' : 'Paste';
      for (const index of [0, 2, 4]) {
        const row = page.locator('#clip-item-clip-' + index);
        if (index) {
          await page.keyboard.press('ArrowDown');
          await page.keyboard.press('ArrowDown');
        }
        await expect(row).toHaveAttribute('aria-selected', 'true');
        await expect(page.locator('aside footer .qb-go')).toContainText(primary);
        const button = page
          .locator('aside footer')
          .getByRole('button', { name: alternate, exact: true });
        await expect(button).toHaveAttribute('data-tip-keys', /⌘↵|Ctrl\+Enter/);
        await page.keyboard.press('Meta+Shift+i');
        await expect(row.getByRole('button', { name: alternate, exact: true })).toHaveAttribute(
          'data-tip-keys',
          /⌘↵|Ctrl\+Enter/
        );
        await expect(page.locator('.qb-hint-text').first()).toContainText(primary);
        await expect(page.locator('.qb-hint-text').nth(1)).toContainText(alternate);
        await page.keyboard.press('Meta+Shift+i');
      }
      await page.keyboard.press('Home');
      await page.keyboard.press('Shift+ArrowDown');
      await expect(page.locator('[data-selection] .qb-go')).toContainText(
        autoPaste ? 'Merge paste' : 'Merge and copy'
      );
      await page.keyboard.press('Meta+k');
      await page.locator('#action-column').click();
      await expect(page.locator('[data-result=column] .qb-tabs button')).toHaveText([
        primary + ' as a column',
        primary + ' as a row',
      ]);
      await page.keyboard.press('Escape');
      await page.keyboard.press('Meta+Enter');
      await expect
        .poll(async () => (await calls(page, 'paste_clips'))[0]?.args.mode)
        .toBe(alternate.toLowerCase());
    }
  );

  test('menu Enter follows auto paste ' + autoPaste, async ({ page }) => {
    await page.evaluate((value) => {
      (window as any).autoPaste = value;
      (window as any).emitTestEvent('settings-changed');
    }, autoPaste);
    await page.keyboard.press('Meta+k');
    const primary = autoPaste ? 'paste' : 'copy';
    const alternate = autoPaste ? 'copy' : 'paste';
    const rows = page.getByRole('menuitem');
    await expect(rows.first()).toHaveId('action-' + primary);
    await expect(rows.nth(1)).toHaveId('action-' + alternate);
    await expect(rows.first().locator('kbd')).toHaveText(/^(Enter|↵)$/);
    await page.keyboard.press('ArrowDown');
    await expect(rows.nth(1).locator('kbd')).toHaveText(/^(Enter|↵)$/);
    await expect(rows.first().locator('kbd')).toHaveText(/⌘↵|Ctrl\+Enter/);
    if (!autoPaste) await page.keyboard.press('ArrowUp');
    await page.keyboard.press(autoPaste ? 'Meta+Enter' : 'Enter');
    await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.mode).toBe(primary);
  });
}

test('pure list text offers only lowercase for case conversion and skips an unavailable saved choice', async ({
  page,
}) => {
  await page.evaluate(() => {
    localStorage.setItem('action-option-upper', '2');
    (window as any).splitExample('- A\n- B', null);
  });
  await expect(page.locator('#clip-item-split-example')).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Meta+k');
  await expect(page.locator('#action-transform')).toBeVisible();
  await expect(page.locator('#action-joinLines')).toHaveCount(0);
  await page.locator('#action-transform').click();
  await expect(page.locator('#action-sort')).toHaveCount(0);
  const result = page.locator('[data-result=upper]');
  await expect(result.locator('.qb-tabs')).toHaveCount(0);
  await expect(result.locator('pre').first()).toHaveText('- a\n- b');
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await calls(page, 'use_draft'))[0]?.args.text).toBe('- a\n- b');
});

test('a sole deduplication choice uses the original option in a merge', async ({ page }) => {
  await page.evaluate(() => (window as any).splitExample('A\nA', null));
  await expect(page.locator('#clip-item-split-example')).toBeVisible();
  for (const id of ['split-example', 'clip-6']) {
    await page.locator('#clip-item-' + id + ' .clip-glyph').click();
  }
  await page.keyboard.press('Meta+k');
  await page.locator('#action-sort').click();
  const result = page.locator('[data-result=sort]');
  const expected = 'A\nbun run check && bun run test:ui';
  await expect(result.locator('pre')).toHaveText(expected);
  await expect(result.locator('.qb-tabs')).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await calls(page, 'use_draft'))[0]?.args.text).toBe(expected);
});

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
  for (const term of ['uppercase', 'zhuandaxie', 'zdx']) {
    await search.fill(term);
    await expect(page.getByRole('menuitem')).toHaveCount(1);
    await expect(page.locator('#menu-entries hr')).toHaveCount(0);
    await expect(search).toHaveAttribute('aria-activedescendant', 'action-upper');
  }
  await search.fill('case');
  await search.press('ArrowRight');
  await expect(page.locator('[data-result=upper] pre').first()).toHaveText('clipboard entry 22');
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
  const preview = page.locator('[data-result=upper] pre').first();
  await expect(preview).toContainText('KEEP COMMON ACTIONS');
  const expected = await preview.textContent();
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft', 'paste_clip', 'update_clip_content'))
    .toEqual([{ cmd: 'use_draft', args: { text: expected, mode: 'paste' } }]);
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
  await expect.poll(async () => (await calls(page, 'use_draft'))[0]?.args.mode).toBe('paste');
});

test('multi-selection actions preview in selection order and preserve selection on Escape', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await input.press('Shift+ArrowDown');
  await input.press('Control+k');
  await expectMenu(page, [
    ['merge', 'sequence', 'sort', 'column', 'copyFile'],
    ['pin'],
    ['delete'],
  ]);
  await page.locator('#action-merge').click();
  await expect(page.locator('[data-result=merge] pre')).toContainText('developer.apple.com');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('row', { selected: true })).toHaveCount(2);
  await input.press('Shift+F10');
  await expectMenu(page, [
    ['merge', 'sequence', 'sort', 'column', 'copyFile'],
    ['pin'],
    ['delete'],
  ]);
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clips'))
    .toEqual([{ cmd: 'paste_clips', args: { ids: ['clip-0', 'clip-1'], mode: 'paste' } }]);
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
  await page.keyboard.press('Enter');
  await expect
    .poll(async () =>
      page.evaluate(() =>
        (window as any).calls.find((entry: any) => entry.cmd === 'use_draft')?.args.text.slice(-9)
      )
    )
    .toBe('LONG TAIL');
});

test('failed QR preview explains the unreadable code once in the result', async ({ page }) => {
  await page.evaluate(() => {
    const api = (window as any).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    api.invoke = (cmd: string, args: unknown) =>
      cmd === 'decode_qr_code'
        ? Promise.reject('Found a QR code but could not read its content')
        : invoke(cmd, args);
  });
  await page.locator('#clip-item-clip-2 .clip-hit').click({ button: 'right' });
  await page.locator('#action-scan').click();
  await expect(page.locator('[data-result=scan] [role=status]')).toHaveText(
    'A QR code was found, but its contents could not be read.'
  );
  await expect(page.locator('.qb-toast-pill')).toHaveCount(0);
});

test('hover keeps the parent menu until ArrowRight opens the submenu', async ({ page }) => {
  await page.keyboard.press('Shift+F10');
  const transform = page.locator('#action-transform');
  await page.clock.install();
  await transform.hover();
  await expect(transform).toHaveAttribute('data-active', 'true');
  await page.clock.fastForward(600);
  await expect(transform).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('#action-upper')).toBeVisible();
  await expect(transform).toHaveCount(0);
});

test('moving diagonally from the menu to its result keeps the current action', async ({ page }) => {
  await page.clock.install();
  await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
  await page.locator('#action-transform').click();
  const upper = page.locator('#action-upper');
  await upper.hover();
  await expect(upper).toHaveAttribute('data-active', 'true');
  const from = (await upper.boundingBox())!;
  const x = from.x + from.width - 60;
  const y = from.y + from.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.move(x + 100, y + 90, { steps: 10 });
  await expect(page.locator('[data-result=upper]')).toBeVisible();
  await page.clock.runFor(200);
  await expect(upper).toHaveAttribute('data-active', 'true');
});

test('moving from any action to the main button keeps the action', async ({ page }) => {
  await page.getByRole('combobox').press('ControlOrMeta+k');
  const button = page.locator('[data-actions-menu] .qb-go');
  const box = (await button.boundingBox())!;
  for (const id of ['paste', 'copy', 'pin']) {
    const action = page.locator('#action-' + id);
    const row = (await action.boundingBox())!;
    for (const from of [60, 300]) {
      await page.mouse.move(from, row.y + row.height / 2 - 4);
      await page.mouse.move(from, row.y + row.height / 2);
      await expect(action).toHaveAttribute('data-active', 'true');
      await page.waitForTimeout(100);
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 40 });
      await expect(action).toHaveAttribute('data-active', 'true');
    }
  }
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
  await page.keyboard.press('Enter');
  await page.keyboard.press('Escape');
  await page.evaluate(() => (window as any).finishQr('old'));
  await expect(page.locator('#clipboard-results')).toBeVisible();
  expect(await calls(page, 'use_draft', 'copy_plain_text', 'paste_clip')).toEqual([]);
});

test('reveal lists each available basename', async ({ page }) => {
  await page.locator('#clip-item-clip-4 .clip-hit').click({ button: 'right' });
  await page.locator('#action-reveal').click();
  await expect(page.locator('#menu-entries [role=menuitem]')).toHaveText([
    'report.pdf',
    'budget.xlsx',
  ]);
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
  [3, [[...take, 'format'], ['formatJson'], save, organize, ['delete']]],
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
  await expect(page.getByPlaceholder('Search actions')).toBeFocused();
  const active = menu.locator('[data-active=true]');
  await expect(active).toHaveId('action-paste');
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

test('the action button keeps its layout when switching to a longer label', async ({ page }) => {
  await page.locator('#clip-item-clip-2 .clip-hit').click({ button: 'right' });
  const button = page.locator('[data-actions-menu] footer .qb-go');
  await page.locator('#action-pin').hover();
  await expect(page.locator('#action-pin')).toHaveAttribute('data-active', 'true');
  const initial = await button.evaluate((el) => el.clientWidth);
  await page.locator('#action-sendToPhone').hover();
  await expect(page.locator('#action-sendToPhone')).toHaveAttribute('data-active', 'true');
  const widths = await button.evaluate(async (el) => {
    const samples = [el.clientWidth];
    for (let i = 0; i < 12; i++) {
      await new Promise(requestAnimationFrame);
      samples.push(el.clientWidth);
    }
    return samples;
  });
  expect(widths[0]).toBeGreaterThan(initial);
  expect(new Set(widths).size).toBe(1);
});

test('the text action list supports keyboard and pointer navigation', async ({ page }, info) => {
  await page.keyboard.press('Shift+F10');
  const transform = page.locator('#action-transform');
  await transform.click();
  const submenu = page.locator('#menu-entries');
  await expect(submenu).toBeVisible();
  await expect(submenu.getByRole('menuitem')).toHaveText([
    'Sort lines',
    'Change case',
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
  await expect(page.locator('#action-filename')).toHaveCount(0);
  await expect(transform).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('#action-sort')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Escape');
  await expect(transform).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
});

test('settings replaces the list and restores the current query on return', async ({ page }) => {
  const search = page.getByRole('combobox');
  await search.fill('many');
  await expect(page.getByRole('grid')).toHaveAttribute('aria-rowcount', '1000');
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const settings = page.locator('.settings-shell');
  expect(await settings.evaluate((node) => node.getAnimations().length)).toBe(0);
  await expect(settings.locator('h2')).toHaveText('General');
  await expect(settings.locator('nav button')).toHaveCount(7);
  await expect(page.locator('.qb-body').first()).toHaveJSProperty('inert', true);
  await expect(page.locator('#clipboard-results')).toHaveCSS('opacity', '1');
  await page.keyboard.press('Escape');
  await expect(search).toHaveValue('many');
  await expect(search).toBeFocused();
  expect(await calls(page, 'paste_clip')).toHaveLength(0);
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
    await page.locator('#action-source').click();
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
  await expect(page.locator('aside footer .featured button span:visible')).toHaveCount(2);
  const group = page.locator('aside footer .featured');
  for (const width of [820, 760, 620]) {
    await page.setViewportSize({ width, height: 600 });
    await expect
      .poll(() =>
        group.evaluate(
          (node) =>
            node.scrollWidth <= node.clientWidth &&
            [...node.querySelectorAll('span')].every(
              (span) =>
                getComputedStyle(span).visibility === 'hidden' ||
                (span.clientWidth >= span.scrollWidth &&
                  span.getBoundingClientRect().right <=
                    span.parentElement!.getBoundingClientRect().right)
            )
        )
      )
      .toBe(true);
  }
  await page.setViewportSize({ width: 820, height: 600 });
  await expect(page.locator('aside footer .featured button span:visible')).toHaveCount(2);
  await expect(controls).toHaveCount(0);
  await page.keyboard.press('Control+Shift+i');
  const row = page.locator('#clip-item-clip-1');
  const buttons = row.locator('.row-actions button');
  const labels = ['Open link', 'Show QR code', 'Copy', 'Favorite', 'Delete', 'Item actions'];
  await expect(buttons).toHaveCount(labels.length);
  for (const [index, label] of labels.entries()) {
    await expect(buttons.nth(index)).toHaveAccessibleName(label);
    await expect(buttons.nth(index)).toHaveAttribute('data-tip', label);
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

test('switching links keeps the toolbar in place without running stale actions', async ({
  page,
}) => {
  await page.evaluate(() => (window as any).loadMetadataExamples());
  const bar = page.locator('aside footer');
  const buttons = bar.locator('.featured button');
  const menu = bar.getByRole('button', { name: 'Item actions' });
  await page.locator('#clip-item-meta-tracked').hover();
  await expect(buttons).toHaveText(['Clean link', 'Open link']);
  const before = await menu.boundingBox();
  const now = Date.now();
  await page.clock.install({ time: now });
  await page.clock.pauseAt(now + 1000);
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    const pending = new Promise<void>((resolve) => (w.releaseLink = resolve));
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'get_clip' && args.id === 'meta-cleaned') await pending;
      return invoke(cmd, args);
    };
  });
  await page.keyboard.press('ArrowDown');
  await page.clock.runFor(60);
  await expect(page.locator('#clip-item-meta-cleaned')).toHaveAttribute('data-active', 'true');
  expect(await menu.boundingBox()).toEqual(before);
  await expect(buttons).toHaveText(['Clean link', 'Open link']);
  await buttons.last().evaluate((button: HTMLButtonElement) => button.click());
  expect(await calls(page, 'open_clip_url')).toEqual([]);
  await page.clock.runFor(100);
  await expect(buttons).toHaveCount(0);
  expect(await menu.boundingBox()).toEqual(before);
  await page.evaluate(() => (window as any).releaseLink());
  await page.clock.resume();
  await expect(buttons).toHaveText(['Open link', 'QR code']);
  expect(await menu.boundingBox()).toEqual(before);
  await buttons.first().click();
  expect(await calls(page, 'open_clip_url')).toEqual([
    { cmd: 'open_clip_url', args: { id: 'meta-cleaned' } },
  ]);
});

test('copy-only mode puts Paste on the selected row', async ({ page }) => {
  await page.evaluate(() => {
    (window as any).autoPaste = false;
    (window as any).emitTestEvent('settings-changed');
  });
  await page.keyboard.press('Control+Shift+i');
  await page.locator('.row-actions').getByRole('button', { name: 'Paste', exact: true }).click();
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.mode).toBe('paste');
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
    await expect(page.locator('.qb-hints').filter({ hasText: 'Drag this row' })).toHaveCount(0);
    for (let i = 0; i < id; i++) await page.keyboard.press('ArrowDown');
    await page.clock.runFor(900);
    await expect(page.locator('.qb-hints')).toContainText('Drag this row');
    await page.keyboard.press('ArrowDown');
    await expect(page.locator('.qb-hints').filter({ hasText: 'Drag this row' })).toHaveCount(0);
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
  await expect(page.locator('aside footer .suggested')).toHaveAccessibleName('Item actions');
  await page.locator('aside footer .suggested').click();
  await expect(hint.filter({ hasText: 'Right-click' })).toHaveCount(0);
});

test('result closes on keyboard selection, menu and edit without changing history', async ({
  page,
}) => {
  for (const key of ['ArrowDown', 'Control+k', 'Control+e']) {
    await page.locator('#clip-item-clip-3 .clip-hit').hover();
    await page.locator('aside footer').getByRole('button', { name: 'Format JSON' }).click();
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

test('row, preview and right-click open the same actions in the left column', async ({ page }) => {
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
  for (const container of [page.locator('aside footer'), row]) {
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
    await button.click();
    await expect(items).toHaveText(commands);
    await expect(page.getByPlaceholder('Search actions')).toBeFocused();
    await expect(menu).toBeInViewport({ ratio: 1 });
    await expect(menu).toHaveCSS('width', '352px');
    await expect(page.locator('.qb-body').first()).toHaveJSProperty('inert', true);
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
  await expect(page.locator('[data-result=qr] footer button')).toHaveText([/^Done/]);
  await page.locator('[data-result=qr] footer button').click();
  await expect(link).toHaveAttribute('data-active', 'true');
  await expect(page.getByRole('combobox')).toBeFocused();
  await page.locator('#clip-item-clip-3').hover();
  await page.locator('aside footer').getByRole('button', { name: 'Format JSON' }).click();
  await expect(page.locator('[data-result=formatJson]')).toBeVisible();
  await expect(page.locator('aside pre').first()).toContainText('"autoPaste": true');
  await page.locator('[data-result=formatJson] button').first().focus();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('combobox')).toBeFocused();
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
  await expect(open).toHaveAttribute('data-tip', 'Open link');
  await expect(open.locator('svg')).toBeVisible();
  await expect(
    page.locator('aside footer').getByRole('button', { name: 'Show QR code' }).locator('span')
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
  await expect(row.locator('.clip-check')).toHaveCSS('width', '20px');
  await expect(row.locator('.clip-check svg')).toHaveCount(0);
  await expect(row.locator('.clip-glyph')).toHaveCSS('width', '36px');
  await page.keyboard.press('Control+Shift+i');
  const hints = page.locator('.qb-hints');
  await expect(hints).toContainText('More actions');
  await expect(hints.locator('button')).toHaveCount(0);
});

test('the menu starts multiple selection and the second item enables paste in order', async ({
  page,
}) => {
  const bar = page.locator('[data-selection]');
  const sequence = bar.getByRole('button', { name: 'Paste in order' });
  await page.locator('#clip-item-clip-1').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Select multiple' }).click();
  await expect(page.locator('#clip-item-clip-1')).toHaveAttribute('data-multi', 'true');
  await expect(sequence).toHaveCount(0);
  await page.locator('#clip-item-clip-0 .clip-hit').click();
  await expect(sequence).toBeVisible();
  await bar.getByRole('button', { name: 'More actions' }).click();
  await page.locator('#action-column').click();
  await expect(page.getByRole('button', { name: 'Paste as a row', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Paste as a column', exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await sequence.click();
  await expect
    .poll(async () => (await calls(page, 'start_paste_sequence'))[0]?.args.ids)
    .toEqual(['clip-1', 'clip-0']);
});

test('right click on a checked row keeps the separator and skips file paths in a text merge', async ({
  page,
}) => {
  for (const id of [3, 4, 5]) await page.locator('#clip-item-clip-' + id + ' .clip-glyph').click();
  const panel = page.locator('[data-selection]');
  await expect(panel.locator('.card small')).toHaveText('Skipped in merge');
  await panel.getByRole('button', { name: 'Comma', exact: true }).click();
  await page.locator('#clip-item-clip-3 .clip-hit').click({ button: 'right' });
  await expect(page.locator('#action-paths')).toBeVisible();
  await expect(page.locator('[data-result=merge] pre')).toContainText('}, 周会纪要');
  await page.keyboard.press('Control+Enter');
  await expect
    .poll(() => calls(page, 'paste_clips'))
    .toEqual([
      {
        cmd: 'paste_clips',
        args: { ids: ['clip-3', 'clip-5'], mode: 'copy', separator: ', ' },
      },
    ]);
});

for (const width of [520, 820]) {
  test(
    'multiple file records paste as files with no preview at ' + width + 'px',
    async ({ page }) => {
      await page.setViewportSize({ width, height: 520 });
      if (width === 820) await page.keyboard.press('Control+Shift+i');
      await page.locator('#clip-item-clip-4 .clip-glyph').click();
      await page.locator('#clip-item-clip-7 .clip-glyph').click();
      await page.keyboard.press('Enter');
      await expect
        .poll(() => calls(page, 'paste_clips'))
        .toEqual([
          {
            cmd: 'paste_clips',
            args: {
              ids: ['clip-4', 'clip-7'],
              mode: 'paste',
              bundleFiles: true,
            },
          },
        ]);
    }
  );
}

test('one template and one image paste in order with the entered values', async ({ page }) => {
  await page.evaluate(() => (window as any).loadTemplate('Hi {{Name}} from {{clipboard}}', 'QA'));
  await page.locator('#clip-item-template .clip-glyph').click();
  await page.locator('#clip-item-clip-2 .clip-glyph').click();
  const panel = page.locator('[data-selection]');
  const field = panel.getByRole('textbox', { name: 'Name' });
  await expect(panel.locator('.qb-go')).toContainText('Paste in order');
  await expect(field).toBeVisible();
  await panel.locator('.qb-go').click();
  await expect(field).toBeFocused();
  expect(await calls(page, 'start_paste_sequence')).toHaveLength(0);
  await field.fill('Jay');
  await field.press('Enter');
  await expect
    .poll(() => calls(page, 'start_paste_sequence'))
    .toEqual([
      {
        cmd: 'start_paste_sequence',
        args: { ids: ['template', 'clip-2'], templates: { template: 'Hi Jay from QA' } },
      },
    ]);
});

test('merged template fields are synchronized and converted to a text file in selection order', async ({
  page,
}) => {
  await page.evaluate(() => (window as any).loadTemplate('Hi {{Name}} {{Name}}', ''));
  await page.locator('#clip-item-template .clip-glyph').click();
  await page.locator('#clip-item-clip-5 .clip-glyph').click();
  const panel = page.locator('[data-selection]');
  const fields = panel.getByRole('textbox', { name: 'Name' });
  await fields.first().fill('Jay');
  await expect(fields.last()).toHaveValue('Jay');
  await panel.getByRole('button', { name: 'Comma', exact: true }).click();
  await panel.getByRole('button', { name: 'More actions', exact: true }).click();
  await page.locator('#action-copyFile').click();
  await expect(page.locator('[data-result=copyFile]')).toContainText('Merged text.txt');
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'use_clip_file'))[0]?.args)
    .toMatchObject({
      id: 'template',
      name: 'Merged text.txt',
      mode: 'paste',
      text: expect.stringMatching(/^Hi Jay Jay, 周会纪要/),
    });
});

test('action search previews and copies a selected conversion without opening a second result page', async ({
  page,
}) => {
  await page.keyboard.press('Control+k');
  const search = page.getByPlaceholder('Search actions');
  await search.fill('lowercase');
  const result = page.locator('[data-result=upper]');
  await expect(result.locator('pre').first()).toContainText('keep common actions');
  await search.press('ArrowRight');
  await search.press('ArrowRight');
  await expect(result.getByRole('button', { name: 'Capitalize words' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await search.press('Control+c');
  await expect
    .poll(async () => (await calls(page, 'use_draft'))[0]?.args)
    .toMatchObject({ mode: 'copy', text: expect.stringMatching(/^Keep Common Actions/) });
});

test('hidden selection loads only when requested and keeps filters available', async ({ page }) => {
  const input = page.getByRole('combobox');
  await input.press('Control+Shift+i');
  await expect(page.locator('aside')).toHaveCount(0);
  await input.evaluate(async (node) => {
    for (let i = 0; i < 99; i++) {
      node.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'ArrowDown',
          shiftKey: true,
          bubbles: true,
          cancelable: true,
        })
      );
      await Promise.resolve();
    }
  });
  await expect(page.locator('.selection')).toContainText('100 selected');
  await expect(page.locator('.qb-hints')).toContainText('6 files');
  expect(await calls(page, 'preview_table_cells')).toEqual([]);
  await page.locator('.qb-filters').getByText('Images').click();
  await expect(page.getByRole('grid')).toHaveAttribute('aria-busy', 'false');
  await expect(page.getByRole('button', { name: /^Favorites/ })).toBeVisible();
  await input.press('Control+Shift+i');
  await expect(page.locator('[data-selection] [aria-busy]')).toContainText('Clipboard entry 99');
  const reads = await calls(page, 'preview_table_cells');
  expect(reads).toHaveLength(1);
  expect(reads[0].args.ids).toHaveLength(95);
});

test('selection reads each text once while extending and reordering with no separator', async ({
  page,
}) => {
  await page.evaluate(() => (window as any).loadTemplate('Hi {{Name}}', ''));
  await page.locator('#clip-item-template .clip-glyph').click();
  const panel = page.locator('[data-selection]');
  const field = panel.getByRole('textbox', { name: 'Name' });
  await field.fill('Jay');
  const read = await hold(page, 'preview_table_cells');
  for (const id of [0, 1]) await page.locator('#clip-item-clip-' + id + ' .clip-glyph').click();
  await read.waiting();
  await panel.getByRole('button', { name: 'None', exact: true }).click();
  await panel.locator('.grip').first().press('ArrowDown');
  await panel.locator('.grip').nth(1).press('ArrowDown');
  await read.release();
  await expect(field).toHaveValue('Jay');
  expect((await calls(page, 'preview_table_cells')).flatMap((call) => call.args.ids)).toEqual([
    'template',
    'clip-0',
    'clip-1',
  ]);
  await panel.locator('.qb-go').click();
  await expect
    .poll(async () => (await calls(page, 'use_draft'))[0]?.args.text)
    .toMatch(/guidelines\/Hi Jay$/);
});

test('copy-only mixed selection never starts a paste sequence on Copy', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    w.autoPaste = false;
    w.emitTestEvent('settings-changed');
  });
  await expect(page.locator('aside .qb-go')).toContainText('Copy');
  for (const id of [0, 2]) await page.locator('#clip-item-clip-' + id + ' .clip-glyph').click();
  const input = page.getByRole('combobox');
  await input.press('Control+c');
  await expect(page.locator('.qb-toast-pill')).toContainText('instead of copying');
  expect(await calls(page, 'start_paste_sequence')).toEqual([]);
  await input.press('Control+Enter');
  await expect.poll(() => calls(page, 'start_paste_sequence')).toHaveLength(1);
});

test('narrow window uses the transformation matched by the action query', async ({ page }) => {
  await page.setViewportSize({ width: 520, height: 480 });
  await page.getByRole('combobox').press('Control+k');
  const query = page.getByPlaceholder('Search actions');
  await query.fill('lowercase');
  await expect(page.locator('#action-upper')).toBeVisible();
  await query.press('Enter');
  await expect(page.locator('aside pre').first()).toContainText('keep common actions');
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'use_draft'))[0]?.args.text)
    .toMatch(/^keep common actions/);
});

test('stitch query chooses horizontal and the user can override it', async ({ page }) => {
  for (const id of [2, 9]) await page.locator('#clip-item-clip-' + id + ' .clip-glyph').click();
  await page.getByRole('combobox').press('Control+k');
  const query = page.getByPlaceholder('Search actions');
  await query.fill('horizontal');
  const result = page.locator('[data-result=stitch]');
  await expect(result.locator('[data-stitch-size]')).toHaveText('1840 × 520');
  await result.getByRole('button', { name: 'Vertical' }).click();
  await expect(result.locator('[data-stitch-size]')).toHaveText('800 × 920');
});

test('narrow merge result returns to the missing template field before submitting', async ({
  page,
}) => {
  await page.setViewportSize({ width: 520, height: 480 });
  await page.evaluate(() => (window as any).loadTemplate('Hi {{Name}}', ''));
  for (const id of ['template', 'clip-0'])
    await page.locator('#clip-item-' + id + ' .clip-glyph').click();
  await page.getByRole('combobox').press('Control+k');
  await page.locator('#action-merge').click();
  await expect(page.locator('[data-result=merge] pre')).toContainText('Keep common actions');
  await page.keyboard.press('Enter');
  const field = page.locator('[data-selection] textarea');
  await expect(field).toBeFocused();
  expect(await calls(page, 'use_draft', 'paste_clips')).toEqual([]);
  await field.fill('Jay');
  await field.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'use_draft'))[0]?.args.text)
    .toMatch(/^Hi Jay\nKeep common/);
});

test('narrow text merge skips remote downloads while file bundles show cancellable progress', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 520, height: 480 });
  await page.evaluate(() => (window as any).loadRemoteFiles());
  for (const id of ['remote-0', 'clip-3', 'clip-5'])
    await page.locator('#clip-item-' + id + ' .clip-glyph').click();
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  await page.locator('#action-merge').click();
  await expect(page.locator('[data-result=merge] pre')).toContainText('周会纪要');
  expect(await calls(page, 'fetch_remote_files')).toEqual([]);
  await page.keyboard.press('Escape');
  await input.press('Escape');
  await page.setViewportSize({ width: 820, height: 600 });
  for (const id of [0, 1]) await page.locator('#clip-item-remote-' + id + ' .clip-glyph').click();
  await input.press('Enter');
  const footer = page.locator('[data-selection] footer');
  await expect(footer.getByRole('progressbar')).toBeVisible();
  await footer.getByRole('button', { name: 'Cancel' }).click();
  await expect
    .poll(() => calls(page, 'cancel_remote_files'))
    .toEqual([{ cmd: 'cancel_remote_files', args: { id: 'remote-0' } }]);
  expect(await calls(page, 'paste_clips')).toEqual([]);
});

test('Enter reuses a pending stitch preview for the current image order', async ({ page }) => {
  await page.evaluate(() => ((window as any).holdStitch = true));
  for (const id of [2, 9]) await page.locator('#clip-item-clip-' + id + ' .clip-glyph').click();
  await expect.poll(() => calls(page, 'prepare_stitch')).toHaveLength(1);
  await page.getByRole('combobox').press('Enter');
  await page.evaluate(() => {
    const w = window as any;
    w.autoPaste = false;
    w.emitTestEvent('settings-changed');
  });
  await expect(page.locator('[data-selection] .qb-go')).toContainText('Stitch and copy');
  await page.evaluate(() => (window as any).finishStitch());
  await expect
    .poll(async () => (await calls(page, 'use_image_result'))[0]?.args.mode)
    .toBe('paste');
  expect(await calls(page, 'prepare_stitch')).toHaveLength(1);
});

test('closing the selection releases a stitch result that arrives after unmount', async ({
  page,
}) => {
  await page.evaluate(() => ((window as any).holdStitch = true));
  for (const id of [2, 9]) await page.locator('#clip-item-clip-' + id + ' .clip-glyph').click();
  await page.waitForFunction(() => !!(window as any).finishStitch);
  await page.getByRole('combobox').press('Escape');
  await expect(page.locator('[data-selection]')).toHaveCount(0);
  await page.evaluate(() => (window as any).finishStitch());
  await expect
    .poll(() => calls(page, 'discard_image', 'use_image_result'))
    .toEqual([{ cmd: 'discard_image', args: { token: 1 } }]);
});

test('a manually filled clipboard field stays editable after reopening preview', async ({
  page,
}) => {
  await page.evaluate(() => (window as any).loadTemplate('{{date}} {{clipboard}}', ''));
  await page.locator('#clip-item-template .clip-glyph').click();
  const panel = page.locator('[data-selection]');
  const field = panel.getByRole('textbox', { name: 'clipboard' });
  await field.fill('draft');
  await page.keyboard.press('Control+Shift+i');
  await expect(page.locator('aside')).toHaveCount(0);
  await page.getByRole('combobox').press('Control+Shift+i');
  await expect(field).toHaveValue('draft');
  await expect(panel.locator('.automatic')).toHaveCount(1);
  await field.fill('final');
  await field.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args.templateText)
    .toMatch(/ final$/);
});

test('a checked template keeps the filled value when preview is hidden', async ({ page }) => {
  await page.evaluate(() => (window as any).loadTemplate('Hi {{Name}}', ''));
  await page.locator('#clip-item-template .clip-glyph').click();
  await page.locator('[data-selection] textarea').fill('Jay');
  await page.keyboard.press('Control+Shift+i');
  await expect(page.locator('aside')).toHaveCount(0);
  await page.getByRole('combobox').press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip'))[0]?.args.templateText)
    .toBe('Hi Jay');
});

for (const action of ['copy', 'copyFile', 'column', 'sequence', 'change'])
  test('filling a selection preserves the requested output for ' + action, async ({ page }) => {
    await page.evaluate(() => (window as any).loadTemplate('Hi {{Name}}', ''));
    for (const id of ['template', 'clip-5'])
      await page.locator('#clip-item-' + id + ' .clip-glyph').click();
    const input = page.locator('#quickbar-search');
    if (action === 'copy' || action === 'change') await input.press('Control+c');
    else {
      await input.press('Control+k');
      await page.locator('#action-' + action).click();
      if (action !== 'sequence') {
        await expect(page.locator('[data-result=' + action + ']')).toBeVisible();
        if (action === 'column') await page.keyboard.press('ArrowRight');
        await page.keyboard.press('Control+Enter');
      }
    }
    const field = page.locator('[data-selection] textarea');
    await expect(field).toBeFocused();
    await expect(page.locator('.qb-toast-pill')).toContainText('Some fields are empty');
    if (action === 'change') await page.locator('#clip-item-clip-0 .clip-glyph').click();
    await field.fill('Jay');
    const footer = page.locator('[data-selection] footer');
    if (action === 'copy') {
      await expect(footer.locator('.qb-go')).toContainText('Copy');
      const alternate = footer.getByRole('button', { name: 'Paste', exact: true });
      await expect(alternate).toHaveAttribute('data-tip', 'Paste');
      await expect(alternate).toHaveAttribute('data-tip-keys', /⌘↵|Ctrl\+Enter/);
      await field.press('Control+Enter');
    } else if (action === 'column') await footer.locator('.qb-go').click();
    else if (action === 'copyFile') await input.press('Enter');
    else await field.press('Enter');
    const output = () =>
      calls(page, 'use_draft', 'use_clip_file', 'start_paste_sequence', 'paste_clips');
    await expect.poll(output).toHaveLength(1);
    const [result] = await output();
    if (action === 'sequence')
      expect(result).toMatchObject({
        cmd: 'start_paste_sequence',
        args: { templates: { template: 'Hi Jay' } },
      });
    else if (action === 'column')
      expect(result).toMatchObject({
        cmd: 'use_draft',
        args: { mode: 'copy', cells: [['Hi Jay', expect.stringMatching(/^周会/)]] },
      });
    else
      expect(result).toMatchObject({
        cmd: action === 'copyFile' ? 'use_clip_file' : 'use_draft',
        args: {
          mode: action === 'change' || action === 'copy' ? 'paste' : 'copy',
          ...(action === 'copyFile' && { name: 'Merged text.txt' }),
          text: expect.stringMatching(/^Hi Jay\n周会/),
        },
      });
  });

test('menu copy of selected images shares the preview request', async ({ page }) => {
  await page.clock.install();
  for (const id of [2, 9]) await page.locator('#clip-item-clip-' + id + ' .clip-glyph').click();
  await page.getByRole('combobox').press('Control+k');
  const query = page.getByPlaceholder('Search actions');
  await query.fill('Paste in order');
  await expect(page.locator('#action-sequence')).toBeVisible();
  await page.evaluate(() => ((window as any).holdStitch = true));
  const before = (await calls(page, 'prepare_stitch')).length;
  await query.press('Control+c');
  await page.waitForFunction(() => !!(window as any).finishStitch);
  await page.clock.runFor(180);
  expect(await calls(page, 'prepare_stitch')).toHaveLength(before + 1);
  await page.evaluate(() => (window as any).finishStitch());
  await expect.poll(async () => (await calls(page, 'use_image_result'))[0]?.args.mode).toBe('copy');
});

test.describe('preview motion', () => {
  test.use({ reducedMotion: 'no-preference' });

  for (const size of [
    { width: 510, height: 450 },
    { width: 820, height: 600 },
  ]) {
    test(
      'removing a selected item moves the text below smoothly at ' + size.width,
      async ({ page }) => {
        for (const id of [0, 1, 3])
          await page.locator('#clip-item-clip-' + id + ' .clip-glyph').click();
        await page.setViewportSize(size);
        if (size.width === 510) await page.keyboard.press('Control+Shift+I');
        const text = '[data-selection] .select-text';
        await expect(page.locator(text)).toBeVisible();
        const remove = page
          .locator('[data-selection]')
          .getByRole('button', { name: 'Remove' })
          .first();
        await remove.hover();
        await page.waitForFunction(
          () => !document.getAnimations().some(({ playState }) => playState === 'running')
        );
        const film = await record(page, { text }, () => remove.click());
        expectMotion(film, { text: 'smooth' });
      }
    );
  }

  test('opening a QR code never empties the preview', async ({ page }) => {
    await page.locator('#clip-item-clip-1 .clip-hit').hover();
    const button = page.locator('aside footer').getByRole('button', { name: 'Show QR code' });
    await expect(button).toBeVisible();
    const film = await record(page, { preview: 'aside' }, () => button.click());
    expectMotion(film, { preview: 'still' });
    await expect(page.locator('aside svg[role=img]')).toBeVisible();
  });
});

test('the temporary menu preview loads original images and photo thumbnails', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    w.fileInfo = { 'clip-8': [{ bytes: 2048, thumbnail: w.readImage('thumb', 'clip-9') }] };
  });
  await page.keyboard.press('ControlOrMeta+Shift+i');
  const pane = page.locator('.quickbar-panel > .qb-body > aside');
  await expect(pane).toHaveCount(0);
  await page.locator('#clip-item-clip-2 .clip-hit').click({ button: 'right' });
  await expect(pane.locator('.img-checkerboard img:visible')).toHaveAttribute(
    'src',
    /\/image\/clip-2\?v=original$/
  );
  await expect(pane).toContainText('https://clipleaf.app/');
  await page.keyboard.press('Escape');
  await expect(pane).toHaveCount(0);
  await page.locator('#clip-item-clip-8 .clip-hit').click({ button: 'right' });
  await expect(pane.locator('img.photo')).toBeVisible();
});

test('actions hide every preview control that cannot be clicked', async ({ page }) => {
  for (const id of ['clip-0', 'clip-2', 'clip-4']) {
    await page.locator('#clip-item-' + id + ' .clip-hit').click({ button: 'right' });
    await expect(page.locator('#action-delete')).toBeVisible();
    await expect
      .poll(() =>
        page.locator('.qb-body.side > aside').evaluate((aside) =>
          [...aside.querySelectorAll('.preview-icon-btn, .qb-action, .qb-go, .zoom')]
            .map((node) => (node.matches('.preview-icon-btn') ? node.firstElementChild! : node))
            .filter((node) => {
              const { opacity, visibility } = getComputedStyle(node);
              return visibility === 'visible' && Number(opacity) > 0;
            })
            .map((node) => node.outerHTML.slice(0, 80))
        )
      )
      .toEqual([]);
    await page.keyboard.press('Escape');
    await expect(page.locator('[data-actions-menu]')).toHaveCount(0);
  }
});

for (const preview of [true, false]) {
  test(`menu fits and keeps the clip in view with preview ${preview ? 'on' : 'off'}`, async ({
    page,
  }) => {
    if (!preview) await page.keyboard.press('ControlOrMeta+Shift+i');
    await page.getByRole('combobox').press('ControlOrMeta+k');
    await expect(page.locator('#action-delete')).toBeInViewport({ ratio: 1 });
    await expect(page.locator('.qb-body > aside [data-select-text]')).toContainText(
      'Keep common actions close to the content.'
    );
    await expect(page.locator('[data-actions-menu] footer .qb-go')).toContainText('Paste');
    await page.keyboard.press('Escape');
    await expect(page.locator('[data-actions-menu]')).toHaveCount(0);
    await expect(page.locator('.qb-body > aside')).toHaveCount(preview ? 1 : 0);
  });
}
