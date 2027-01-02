import { test, expect, type Page } from '@playwright/test';
import { encode as encodeQrCode } from 'uqr';
import { calls, expectFixedWindow, expectInternalScroll, hold } from './tauri-mock';
import {
  useQuickbarMock,
  editRowLabel,
  hideWithoutAnimation,
  expectListOnReopen,
  pressCenter,
} from './quickbar-fixture';

useQuickbarMock();

test('the system context menu opens only in text fields or on selected text', async ({ page }) => {
  const result = await page.locator('aside pre').evaluate((preview) => {
    function prevented(target: Element, clientX = 0, clientY = 0) {
      const event = new MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        clientX,
        clientY,
      });
      target.dispatchEvent(event);
      return event.defaultPrevented;
    }

    const selection = window.getSelection()!;
    selection.removeAllRanges();
    const text = document.createTreeWalker(preview, NodeFilter.SHOW_TEXT).nextNode()!;
    const range = document.createRange();
    range.setStart(text, 0);
    range.setEnd(text, 4);
    const rect = range.getClientRects()[0];
    const x = rect.left + rect.width / 2;
    const y = rect.top + rect.height / 2;
    const header = prevented(document.querySelector('.qb-header')!);
    const search = prevented(document.querySelector('[role="combobox"]')!);
    const unselected = prevented(preview, x, y);
    selection.addRange(range);
    const inside = prevented(preview, x, y);
    const outside = prevented(preview, rect.right + 5, y);
    return { header, search, unselected, inside, outside };
  });
  expect(result).toEqual({
    header: true,
    search: false,
    unselected: true,
    inside: false,
    outside: true,
  });
});

test('row drag starts beyond five pixels and cancellation preserves focus and selection', async ({
  page,
}) => {
  const search = page.getByRole('combobox');
  await page.evaluate(() => ((window as any).holdDrag = true));
  await page.locator('#clip-item-clip-4 .clip-glyph').click();
  await page.locator('#clip-item-clip-0 .clip-glyph').click();
  await page.locator('#clip-item-clip-2 .clip-glyph').click();
  await search.focus();
  const image = page.locator('#clip-item-clip-2 .clip-hit');
  const { x, y } = await pressCenter(page, image);
  await page.mouse.move(x + 3, y + 4);
  expect(await calls(page, 'drag_clips')).toEqual([]);
  await page.mouse.move(x + 4, y + 4);
  await page.mouse.move(x + 12, y);
  await expect
    .poll(() => calls(page, 'drag_clips'))
    .toEqual([
      {
        cmd: 'drag_clips',
        args: {
          sourceId: 'clip-2',
          items: [
            ['clip-4', null],
            ['clip-0', expect.stringMatching(/^Text .*\.txt$/)],
            ['clip-2', expect.stringMatching(/^Screenshot .*\.png$/)],
          ],
        },
      },
    ]);
  await page.keyboard.press('Escape');
  await page.evaluate(() => (window as any).cancelDrag());
  await page.mouse.up();
  await expect(search).toBeFocused();
  await expect(page.locator('.clip-row[data-multi=true]')).toHaveCount(3);
  expect(
    await calls(page, 'hide_quickbar', 'paste_clip', 'paste_clips', 'copy_to_system_clipboard')
  ).toEqual([]);
});

test('row drag excludes controls and label input and leaves small movements as clicks', async ({
  page,
}) => {
  const row = page.locator('#clip-item-clip-0');
  await page.keyboard.press('Control+Shift+i');
  await row.hover();
  for (const target of [
    row.locator('.clip-glyph'),
    row.getByRole('button', { name: 'Item actions', exact: true }),
  ]) {
    const { x, y } = await pressCenter(page, target);
    await page.mouse.move(x + 30, y + 36);
    await page.mouse.up();
    await row.hover();
  }
  await editRowLabel(page, row);
  const input = row.getByRole('textbox');
  const start = await pressCenter(page, input);
  await page.mouse.move(start.x + 30, start.y);
  await page.mouse.up();
  await input.press('Escape');
  const { x, y } = await pressCenter(page, row.locator('.clip-hit'));
  await page.mouse.move(x + 5, y);
  await page.mouse.up();
  await expect.poll(async () => (await calls(page, 'paste_clip')).length).toBe(1);
  expect(await calls(page, 'drag_clips')).toEqual([]);
});

test('row drag reports missing and unreceived files without starting a transfer', async ({
  page,
}) => {
  await page.evaluate(() => ((window as any).missingFiles = [0]));
  await page.locator('#clip-item-clip-4').hover();
  const local = page.locator('#clip-item-clip-4 .clip-hit');
  await expect(local).toBeDisabled();
  const first = await pressCenter(page, local);
  await page.mouse.move(first.x + 10, first.y);
  await page.mouse.up();
  await expect(page.getByText('The file or folder no longer exists.').first()).toBeVisible();
  await page.evaluate(() => (window as any).loadRemoteFiles());
  const second = await pressCenter(page, page.locator('#clip-item-remote-0 .clip-hit'));
  await page.mouse.move(second.x + 10, second.y);
  await page.mouse.up();
  await expect(page.getByText('Receive the files first.')).toBeVisible();
  expect(await calls(page, 'fetch_remote_files', 'paste_clip')).toEqual([]);
});

test('renders a bounded list and keyboard navigation reveals the selected row', async ({
  page,
}) => {
  expect(await page.getByRole('row').count()).toBeLessThan(20);
  await page.getByRole('combobox').focus();
  for (let i = 0; i < 30; i++) await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('combobox')).toHaveAttribute(
    'aria-activedescendant',
    'clip-item-clip-30'
  );
  await expect(page.locator('#clip-item-clip-30')).toBeInViewport();
  expect(await page.getByRole('row').count()).toBeLessThan(20);
});

for (const index of [10, 25]) {
  test(`reopening a draft reveals the edited row at index ${index}`, async ({ page }) => {
    const input = page.getByRole('combobox');
    const row = page.locator(`#clip-item-clip-${index}`);
    const draft = page.locator('aside textarea');
    await input.focus();
    for (let i = 0; i < index; i++) await page.keyboard.press('ArrowDown');
    await expect(row).toBeInViewport();
    await page.locator('aside').getByRole('button', { name: 'Edit content' }).click();
    await draft.fill('Unsaved draft');
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(page.locator('#clip-item-clip-0')).toBeInViewport();
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(draft).toHaveValue('Unsaved draft');
    await expect(row).toBeInViewport();
    await expect(row).toHaveAttribute('data-active', 'true');
    await draft.press('Escape');
    await expect(input).toBeFocused();
    await input.press('Enter');
    await expect
      .poll(async () => (await calls(page, 'paste_clip')).map((c) => c.args.id))
      .toEqual([`clip-${index}`]);
  });
}

test('Enter submits the current query once without waiting for debounce', async ({ page }) => {
  await page.getByRole('combobox').fill('needle');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([{ cmd: 'paste_clip', args: { id: 'needle', mode: 'paste', plain: false } }]);
});

test('takePlain paste format makes Enter plain and ⌥Enter rich', async ({ page }) => {
  await page.evaluate(() => (window as any).__setPasteFormat('takePlain'));
  await page.evaluate(() => (window as any).emitTestEvent('settings-changed'));
  await page.waitForFunction(async () => {
    const path = '/clipboard.js';
    return (await import(path)).clipboardStore.pasteFormat === 'takePlain';
  });
  await page.getByRole('combobox').fill('plain-default');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([{ cmd: 'paste_clip', args: { id: 'plain-default', mode: 'paste', plain: true } }]);
  await page.getByRole('combobox').fill('plain-inverted');
  await page.keyboard.press('Alt+Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).map((c) => c.args.plain))
    .toEqual([true, false]);
});

test('closing the session cancels Enter while a search is running', async ({ page }) => {
  const pending = await hold(page, 'search_clips');
  await page.getByRole('combobox').evaluate((input: HTMLInputElement) => {
    input.value = 'cancelled';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    for (const key of ['Enter', 'Escape'])
      input.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  });
  await pending.waiting();
  await pending.release();
  await expect(page.getByRole('grid')).toHaveAttribute('aria-busy', 'false');
  const used = await calls(page, 'search_clips', 'paste_clip');
  expect(used.map((c) => c.cmd)).toEqual(['search_clips']);
  expect(used[0].args.query).toBe('cancelled');
});

test('large searches show a truncation notice and reset the scroller', async ({ page }) => {
  await page.locator('#clipboard-results').evaluate((el) => {
    el.scrollTop = 1200;
  });
  await page.getByRole('combobox').fill('many');
  await expect(page.getByText('Showing the first 1000 results. Refine your search.')).toBeVisible();
  await expect(page.getByRole('combobox')).toHaveAttribute(
    'aria-activedescendant',
    'clip-item-clip-0'
  );
  expect(await page.getByRole('row').count()).toBeLessThan(20);
});

test('IME composition does not search or paste before composition ends', async ({ page }) => {
  await page.clock.install();
  const input = page.getByRole('combobox');
  await input.dispatchEvent('compositionstart');
  await input.fill('中');
  await input.dispatchEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true });
  await page.clock.runFor(60);
  expect(await calls(page, 'search_clips', 'paste_clip')).toEqual([]);
  await input.dispatchEvent('compositionend');
  await expect.poll(async () => (await calls(page, 'search_clips')).length > 0).toBe(true);
});

test('IME confirmation after compositionend leaves Enter available for the next paste', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  const prevented = await input.evaluate((element: HTMLInputElement) => {
    element.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    element.value = '中文';
    element.dispatchEvent(new InputEvent('input', { bubbles: true, isComposing: true }));
    element.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }));
    const confirmation = new KeyboardEvent('keydown', {
      key: 'Enter',
      keyCode: 229,
      isComposing: false,
      bubbles: true,
      cancelable: true,
    });
    element.dispatchEvent(confirmation);
    return confirmation.defaultPrevented;
  });
  expect(prevented).toBe(false);
  await expect(page.getByRole('row')).toHaveCount(1);
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await input.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([{ cmd: 'paste_clip', args: { id: '中文', mode: 'paste', plain: false } }]);
});

test('Tab reaches controls and screenshots cover both panel sizes', async ({
  page,
  browserName,
}, testInfo) => {
  await page.getByRole('combobox').focus();
  await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
  await expect(page.locator('.qb-header button:enabled').first()).toBeFocused();
  await page.screenshot({ path: testInfo.outputPath('quickbar-wide.png') });
  const link = page.locator('#clip-item-clip-1');
  await link.hover();
  await expect(
    page.locator('aside footer').getByRole('button', { name: 'Open link' })
  ).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-link-preview.png'),
  });
  await expect(
    page.locator('aside footer').getByRole('button', { name: 'Show QR code' })
  ).toBeVisible();
  await page.keyboard.press('Control+Shift+i');
  await expect(link.getByRole('button', { name: 'Show QR code' })).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-link-row.png'),
  });
  await page.keyboard.press('Control+Shift+i');
  await page.locator('aside footer').getByRole('button', { name: 'Item actions' }).click();
  await expect(page.getByRole('menuitem', { name: 'Show QR code' })).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-link-menu.png'),
  });
  await page.keyboard.press('Escape');
  await page.locator('#clip-item-clip-2').hover();
  await expect(page.locator('aside header').getByRole('button', { name: 'Annotate' })).toHaveCount(
    0
  );
  await expect(
    page.locator('aside footer').getByRole('button', { name: 'Annotate' })
  ).toBeVisible();
  await expect(page.locator('aside .img-checkerboard img:visible')).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-image-preview.png'),
  });
  await page.mouse.move(400, 20);
  await page.locator('#clip-item-clip-0').hover();
  await expect(page.locator('aside footer').getByRole('button', { name: 'Split' })).toBeVisible();
  await page.evaluate(() => {
    localStorage.setItem('theme', 'dark');
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }));
  });
  await expect(page.locator('html')).toHaveClass(/dark/);
  await page.screenshot({ path: testInfo.outputPath('quickbar-dark.png') });
  await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Split paste' })).toBeVisible();
  await page.locator('#action-transform').click();
  await expect(page.locator('#action-upper')).toBeVisible();
  await page.locator('#action-upper').click();
  await expect(page.locator('[data-result=upper] .qb-tabs button')).toHaveCount(3);
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-text-menu-dark.png'),
  });
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.locator('#clip-item-clip-3 .clip-hit').click({ button: 'right' });
  await page.locator('#action-formatJson').click();
  await expect(page.locator('[data-result=formatJson] .qb-tabs button')).toHaveCount(2);
  await expect(page.locator('[data-result=formatJson] pre').first()).toContainText(
    '"autoPaste": true'
  );
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-json-result.png'),
  });
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.locator('.settings-shell h2')).toHaveText('General');
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('quickbar-settings.png'),
  });
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 560, height: 480 });
  await expect(page.locator('aside')).toHaveCount(0);
  await page.screenshot({ path: testInfo.outputPath('quickbar-narrow.png') });
  await page.setViewportSize({ width: 820, height: 600 });
  await page.evaluate(() => {
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'light-pink' }));
  });
  await expect(page.locator('html')).toHaveClass(/light-pink/);
  await page.screenshot({ path: testInfo.outputPath('quickbar-pink.png') });
});

for (const alpha of ['opaque', 'transparent']) {
  test('screenshots cover ' + alpha + ' image bounds in all themes', async ({ page }, info) => {
    if (alpha === 'transparent') {
      await page.evaluate(() => {
        const canvas = document.createElement('canvas');
        canvas.width = 240;
        canvas.height = 144;
        const ctx = canvas.getContext('2d')!;
        ctx.fillStyle = '#476ac7';
        ctx.fillRect(0, 0, 240, 144);
        ctx.clearRect(60, 32, 120, 80);
        (window as any).qrImage = canvas.toDataURL();
      });
    }
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    const frame = page.locator('aside .img-checkerboard');
    await expect(frame.locator('img:visible')).toHaveAttribute('src', /clip\/image\//);
    await expect(frame).toHaveCSS('background-image', /linear-gradient/);
    await expect(frame.locator('..')).toHaveCSS('background-image', 'none');
    expect(await frame.boundingBox()).toEqual(await frame.locator('img:visible').boundingBox());
    expect((await frame.locator('..').boundingBox())!.width).toBeGreaterThan(
      (await frame.boundingBox())!.width
    );
    for (const theme of ['light', 'dark', 'light-pink']) {
      if (theme !== 'light') {
        await page.evaluate(
          (newValue) =>
            window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue })),
          theme
        );
        await expect(page.locator('html')).toHaveClass(new RegExp(theme));
      }
      await page.screenshot({
        path: info.outputPath('quickbar-' + alpha + '-' + theme + '.png'),
        animations: 'disabled',
      });
    }
  });
}

test('screenshots cover multi-selection widths and stitch tabs', async ({ page }, info) => {
  for (const id of [2, 9]) {
    const row = page.locator('#clip-item-clip-' + id);
    await row.hover();
    await row.getByRole('button', { name: 'Select / deselect' }).click();
  }
  const bar = page.locator('[data-selection], .qb-filter-bar:has(.selection)');
  const sequence = bar.getByRole('button', { name: 'Paste in order' });
  const stitch = bar.getByRole('button', { name: 'Stitch and paste' });
  const cancel = bar.getByRole('button', { name: 'Cancel' });
  await expect(sequence).toBeVisible();
  for (const label of ['Favorite selected', 'Delete selected']) {
    const button = bar.getByRole('button', { name: label });
    await expect(button).toHaveAttribute('data-tip', label);
    await expect(button).toHaveText('');
    await expect(button.locator('svg')).toHaveCSS('width', '16px');
  }
  await expect(bar.locator('img:visible')).toHaveCount(2);
  await page.screenshot({
    path: info.outputPath('quickbar-multi-wide.png'),
    animations: 'disabled',
  });
  await page.setViewportSize({ width: 420, height: 480 });
  await expect(sequence).toBeHidden();
  await expect(stitch).toBeVisible();
  await expect(cancel).toBeInViewport({ ratio: 1 });
  expect((await stitch.boundingBox())!.y).toEqual((await cancel.boundingBox())!.y);
  await expect(page.locator('[data-selection]')).toHaveCount(0);
  expect(await bar.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await page.screenshot({
    path: info.outputPath('quickbar-multi-narrow.png'),
    animations: 'disabled',
  });
  await bar.getByRole('button', { name: 'More actions' }).click();
  await expect(page.getByRole('menuitem', { name: 'Paste in order' })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 820, height: 600 });
  const result = page.locator('[data-selection]');
  await expect(result).toHaveCSS('animation-duration', '0.14s');
  const tabs = result.locator('.qb-tabs');
  await expect(tabs.locator('button')).toHaveText(['Vertical', 'Horizontal']);
  await tabs.getByText('Horizontal').click();
  await expect(result.locator('[data-stitch-size]')).toHaveText('1840 × 520');
  await expect(tabs).toHaveAttribute('data-sliding', '');
  await expect(tabs.locator('[aria-pressed=true]')).toHaveText('Horizontal');
  await page.screenshot({
    path: info.outputPath('quickbar-stitch-tabs.png'),
    animations: 'disabled',
  });
  await page.keyboard.press('ArrowRight');
  await expect(tabs.locator('[aria-pressed=true]')).toHaveText('Horizontal');
  await page.keyboard.press('ArrowLeft');
  await expect(tabs.locator('[aria-pressed=true]')).toHaveText('Vertical');
  await expect(result.locator('[data-stitch-size]')).toHaveText('800 × 920');
});

for (const layout of ['split', 'hidden', 'narrow']) {
  test(
    'screenshots cover toast near the bottom of the list with layout ' + layout,
    async ({ page }, info) => {
      if (layout === 'hidden') await page.keyboard.press('Control+Shift+i');
      if (layout === 'narrow') await page.setViewportSize({ width: 520, height: 480 });
      await expect(page.locator('aside')).toHaveCount(layout === 'split' ? 1 : 0);
      await page.keyboard.press('Control+p');
      const pill = page.locator('.qb-toast-pill');
      await expect(pill).toContainText('Added to Favorites');
      const { toast, list } = await pill.evaluate((node) => ({
        toast: node.getBoundingClientRect().toJSON(),
        list: document.querySelector('main')!.getBoundingClientRect().toJSON(),
      }));
      await page.screenshot({
        path: info.outputPath('quickbar-toast-' + layout + '.png'),
        animations: 'disabled',
      });

      expect(Math.abs(toast.x + toast.width / 2 - list.x - list.width / 2)).toBeLessThan(1);
      expect(toast.y).toBeGreaterThan(list.y + list.height / 2);
      expect(toast.y + toast.height).toBeLessThanOrEqual(list.y + list.height);
      expect(toast.x + toast.width).toBeLessThanOrEqual(list.x + list.width);
    }
  );
}

test('one tooltip follows neighboring buttons and leaves on press', async ({ page }) => {
  const now = Date.now();
  await page.clock.install({ time: now });
  await page.clock.pauseAt(now + 1000);
  const tip = page.locator('.tip');
  const settings = page.getByRole('button', { name: 'Settings', exact: true });
  const toggle = page.getByRole('button', { name: 'Toggle preview', exact: true });
  await page.locator('aside footer [data-tip-clipped]').last().hover();
  await page.clock.runFor(700);
  await expect(tip).toBeHidden();
  await settings.hover();
  await expect(tip).toBeHidden();
  await page.clock.runFor(700);
  await expect(tip).toBeVisible();
  await expect(tip.locator('span')).toHaveText('Settings');
  await expect(tip.locator('kbd')).toHaveText(/^(Ctrl\+|⌘),$/);
  await toggle.hover();
  await page.clock.runFor(32);
  expect(await tip.locator('span').innerText()).toBe('Toggle preview');
  const box = (await tip.boundingBox())!;
  const anchor = (await toggle.boundingBox())!;
  expect(box.y).toBeGreaterThanOrEqual(anchor.y + anchor.height);
  await page.mouse.down();
  await expect(tip).toBeHidden();
  await page.mouse.up();
});

test('preview titles match link and file counts while filters stay plural', async ({ page }) => {
  const title = page.locator('aside fieldset');
  await page.keyboard.press('ArrowDown');
  await expect(title).toHaveAccessibleName('Link');
  await expect(page.locator('aside strong')).toHaveText('developer.apple.com');
  await expect(page.locator('.qb-filters')).toContainText('Links');
  for (let i = 1; i < 4; i++) await page.keyboard.press('ArrowDown');
  await expect(title).toHaveAccessibleName('Files');
  for (let i = 4; i < 8; i++) await page.keyboard.press('ArrowDown');
  await expect(title).toHaveAccessibleName('File');
  await expect(page.locator('aside dd').filter({ hasText: '1 file' })).toHaveText('1 file');
  await expect(page.locator('.qb-filters')).toContainText('Files');
});

test('color formats omit icons and align with the other menu labels', async ({ page }) => {
  await page.evaluate(() => (window as any).splitExample('#476ac7', null));
  await page.locator('#clip-item-split-example .clip-hit').click({ button: 'right' });
  const formats = page.locator('#action-hex, #action-rgb, #action-hsl');
  await expect(formats).toHaveText(['HEX', 'RGB', 'HSL']);
  await expect(formats.locator('svg')).toHaveCount(0);
  const labels = page.locator(
    '#action-copy span.truncate, #action-hex span.truncate, #action-rgb span.truncate, #action-hsl span.truncate'
  );
  await expect(labels).toHaveCount(4);
  expect(
    new Set(
      await labels.evaluateAll((nodes) => nodes.map((node) => (node as HTMLElement).offsetLeft))
    ).size
  ).toBe(1);
});

for (const os of ['Macintosh', 'Windows']) {
  test(`QuickBar opens without animation on ${os} even on rapid reopen`, async ({ page }) => {
    await page.addInitScript((os) => {
      Object.defineProperty(navigator, 'userAgent', { get: () => os });
    }, os);
    await page.reload();
    await expect(page.getByRole('row').first()).toBeVisible();
    const panel = page.locator('.quickbar-panel');
    const frames = await panel.evaluate(async (el) => {
      const emit = (window as any).emitTestEvent;
      const results = [];
      for (const panel of ['recent', 'pinned', 'recent']) {
        emit('quickbar-hidden');
        emit('quickbar-opened', { panel });
        await new Promise(requestAnimationFrame);
        results.push([getComputedStyle(el).opacity, el.getAnimations().length]);
      }
      return results;
    });
    expect(frames).toEqual([
      ['1', 0],
      ['1', 0],
      ['1', 0],
    ]);
  });
}

test('hiding QuickBar removes the menu without animation frames', async ({ page }) => {
  await page.keyboard.press('Control+k');
  await expect(page.getByPlaceholder('Search actions')).toBeFocused();
  await hideWithoutAnimation(page);
  await expectListOnReopen(page);
});

test('a toast that expires while hidden leaves no exit on reopen', async ({ page }) => {
  await page.clock.install();
  await page.keyboard.press('Control+p');
  const toast = page.locator('.qb-toast-pill');
  await expect(toast).toContainText('Added to Favorites');
  await hideWithoutAnimation(page);
  await page.clock.fastForward(8100);
  expect(await toast.count()).toBe(0);
  await expectListOnReopen(page);
  expect(await toast.count()).toBe(0);
});

test('hiding QuickBar removes a narrow result without animation frames', async ({ page }) => {
  await page.setViewportSize({ width: 510, height: 450 });
  await page.keyboard.press('Control+k');
  await page.getByPlaceholder('Search actions').fill('upper');
  await page.locator('#action-upper').click();
  await expect(page.locator('[data-result="upper"]')).toBeVisible();
  await hideWithoutAnimation(page);
  await expectListOnReopen(page);
  await expect(page.locator('aside')).toHaveCount(0);
});

test('action list slides in, restores focus and resets its own search on reopen', async ({
  page,
}) => {
  const query = page.getByPlaceholder('Search actions');
  for (let index = 0; index < 2; index++) {
    await page.keyboard.press('Control+k');
    await expect(query).toBeFocused();
    await expect(query).toHaveValue('');
    await expect(page.locator('[data-actions-menu]')).toBeVisible();
    await expect(page.locator('#clipboard-results')).toHaveCSS('opacity', '0');
    await expect(page.getByRole('menu')).toHaveCount(1);
    await expect(page.locator('.qb-body').first()).toHaveJSProperty('inert', true);
    await query.fill('uppercase');
    await expect(page.locator('#action-upper')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(0);
    await expect(page.locator('#clipboard-results')).toHaveCSS('opacity', '1');
    await expect(page.locator('#quickbar-search')).toBeFocused();
  }
});

test('filter indicator slides and the Favorites toggle preserves the active filter', async ({
  page,
}) => {
  const group = page.locator('.qb-filters');
  const indicator = () =>
    group.evaluate((node) => {
      const pressed = node.querySelector<HTMLElement>('[aria-pressed=true]')!;
      const style = getComputedStyle(node, '::before');
      return {
        duration: style.transitionDuration,
        easing: style.transitionTimingFunction,
        offset: new DOMMatrixReadOnly(style.transform).m41,
        target: pressed.offsetLeft,
      };
    });
  expect((await indicator()).duration).toBe('0s');
  await group.getByRole('button', { name: 'Links', exact: true }).click();
  await expect.poll(async () => (await indicator()).duration).toContain('0.14s');
  expect((await indicator()).easing).toContain('cubic-bezier(0.2, 0.8, 0.2, 1)');
  await expect
    .poll(async () => {
      const { offset, target } = await indicator();
      return Math.abs(offset - target);
    })
    .toBeLessThan(1);
  await group.evaluate((node) =>
    Promise.all(node.getAnimations().map((animation) => animation.finished))
  );
  const favorites = page.getByRole('button', { name: /^Favorites/ }).first();
  await favorites.click();
  await expect(favorites).toHaveAttribute('aria-pressed', 'true');
  await expect(group.getByRole('button', { name: 'Links' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await page.setViewportSize({ width: 560, height: 490 });
  expect(await group.evaluate((node) => node.getAnimations().length)).toBe(0);
});

for (const searching of [false, true]) {
  test(
    'image grid switches directly to links during ' + (searching ? 'search' : 'history browsing'),
    async ({ page }) => {
      const filters = page.locator('.qb-filters');
      const grid = page.locator('#clipboard-results');
      const preview = page.locator('aside');
      if (searching) {
        await page.getByRole('combobox').fill('many');
        await expect(grid).toHaveAttribute('aria-rowcount', '1000');
      }
      await filters.getByText('Images').click();
      await expect(grid).toHaveClass(/gallery/);
      await grid.locator('#clip-item-clip-9').hover();
      await expect(preview.locator('[data-preview-image="clip-9"] img:visible')).toBeVisible();
      await page.evaluate(() => {
        const w = window as any;
        const invoke = w.__TAURI_INTERNALS__.invoke;
        const pending = new Promise<void>((resolve) => (w.releaseFilter = resolve));
        w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
          if ((cmd === 'get_recent_clips' || cmd === 'search_clips') && args.filter === 'link')
            await pending;
          return invoke(cmd, args);
        };
        const animate = Element.prototype.animate;
        w.rowAnimations = 0;
        Element.prototype.animate = function (...args) {
          if (this.matches('.clip-row')) w.rowAnimations++;
          return animate.apply(this, args);
        };
      });
      await filters.getByText('Links').click();
      await expect(grid).toHaveAttribute('aria-busy', 'true');
      await expect(grid).toHaveClass(/gallery/);
      await expect(grid.locator('.photo')).toHaveCount(2);
      await expect(grid.locator('#clip-item-clip-9')).toHaveAttribute('data-active', 'true');
      await expect(preview.locator('[data-preview-image="clip-9"]')).toBeVisible();
      await expect(preview.locator('.qb-go')).toBeDisabled();
      await expect(preview.locator('.qb-go')).toHaveCSS('opacity', '1');
      await page.evaluate(() => (window as any).releaseFilter());
      await expect(grid).toHaveAttribute('aria-busy', 'false');
      await expect(grid).not.toHaveClass(/gallery/);
      await expect(grid.locator('#clip-item-clip-1')).toHaveAttribute('data-active', 'true');
      await expect(preview.locator('strong')).toHaveText('developer.apple.com');
      expect(await page.evaluate(() => (window as any).rowAnimations)).toBe(0);
    }
  );
}

test('image filter uses two columns with keyboard focus and numbered selection', async ({
  page,
}) => {
  await page.getByRole('combobox').focus();
  await page.locator('.qb-filters').getByText('Images').click();
  const grid = page.locator('#clipboard-results.gallery');
  const first = grid.locator('#clip-item-clip-2');
  const second = grid.locator('#clip-item-clip-9');
  await expect(first).toHaveAttribute('data-active', 'true');
  await expect(second).toBeVisible();
  const a = (await first.boundingBox())!;
  const b = (await second.boundingBox())!;
  expect(a.y).toBe(b.y);
  expect(b.x - a.x - a.width).toBeCloseTo(10);
  await page.keyboard.press('ArrowRight');
  await expect(second).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('ArrowLeft');
  await expect(first).toHaveAttribute('data-active', 'true');
  await first.hover();
  await first.locator('.clip-glyph').click();
  await expect(first.locator('.clip-check')).toHaveText('1');
  await second.locator('.clip-hit').click();
  await expect(second.locator('.clip-check')).toHaveText('2');
});

test('reduced motion skips image, result, menu and indicator animations', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const filters = page.locator('.qb-filters');
  await filters.getByText('Images').click();
  const frame = page.locator('aside .img-checkerboard');
  await expect(frame.locator('img:visible')).toBeVisible();
  await expect(frame).toHaveCSS('animation-name', 'none');
  expect(
    await filters.evaluate((el) => getComputedStyle(el, '::before').transitionProperty)
  ).not.toContain('transform');
  await page.keyboard.press('Control+k');
  await expect(page.locator('[role=menu]')).toHaveCSS('animation-name', 'none');
  await page.locator('#action-compress').click();
  await expect(page.locator('[data-result=compress]')).toHaveCSS('animation-name', 'none');
  await expect(page.locator('[role=menu]')).toHaveCount(1);
});

test('QuickBar actions keep 16px icons when labels collapse', async ({ page }) => {
  await page.keyboard.press('ArrowDown');
  const header = page.locator('aside header button svg');
  await expect(header).toHaveCount(2);
  for (const icon of await header.all()) await expect(icon).toHaveCSS('width', '16px');
  for (const icon of await page.locator('.qb-control svg').all())
    await expect(icon).toHaveCSS('width', '16px');
  const featured = page.locator('aside .featured button svg');
  await expect(featured).toHaveCount(2);
  await expect(featured.last()).toHaveCSS('width', '16px');
  await page.setViewportSize({ width: 620, height: 480 });
  await expect(featured.last()).toHaveCSS('width', '16px');
  await page.keyboard.press('Control+k');
  await expect(page.locator('#action-qr > svg')).toHaveCSS('width', '16px');
  await expect(page.locator('#action-qr')).toHaveAccessibleName('Show QR code');
});

test('10000 loaded results keep the DOM bounded', async ({ page }) => {
  await page.evaluate(async () => {
    const path = '/clipboard.js';
    const { clipboardStore } = await import(path);
    const item = clipboardStore.recentItems[0];
    clipboardStore.recentItems = Array.from({ length: 10000 }, (_, index) => ({
      ...item,
      id: `scale-${index}`,
      timestamp: item.timestamp - index * 14400,
    }));
    await new Promise<void>((resolve) =>
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
    );
  });
  expect(await page.getByRole('row').count()).toBeLessThan(20);
  const grid = page.locator('#clipboard-results');
  const height = await grid.evaluate((node) => {
    node.scrollTop = node.scrollHeight / 2;
    return node.scrollHeight;
  });
  await expect(grid.locator('#clip-item-scale-0')).toHaveCount(0);
  const day = grid.locator('.day').first();
  const top = (await grid.boundingBox())!.y;
  expect((await day.boundingBox())!.y).toBe(top);
  expect((await grid.locator('.day-backdrop').boundingBox())!.y).toBe(top);
  await expect(grid.locator('.day').last()).toHaveCSS('background', /none/);
  expect(await grid.evaluate((node) => node.scrollHeight)).toBe(height);
  expect(await grid.getByRole('row').count()).toBeLessThan(20);
});

test('screenshots cover QR content with the first visible image after recognition', async ({
  page,
}, info) => {
  await page.evaluate(
    ({ data, size }) => {
      const w = window as any;
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = size * 10;
      const context = canvas.getContext('2d')!;
      context.fillStyle = '#fff';
      context.fillRect(0, 0, canvas.width, canvas.height);
      context.fillStyle = '#000';
      data.forEach((row, y) =>
        row.forEach((dark, x) => {
          if (dark) context.fillRect(x * 10, y * 10, 10, 10);
        })
      );
      w.qrImage = canvas.toDataURL();
      w.qrPending = true;
    },
    encodeQrCode('https://clipleaf.app/', { ecc: 'M', border: 4 })
  );
  const input = page.getByRole('combobox');
  await input.press('ArrowDown');
  await input.press('ArrowDown');
  await expect
    .poll(
      async () => (await calls(page, 'get_clip')).filter((call) => call.args.id === 'clip-2').length
    )
    .toBe(1);
  const image = page.locator('aside .img-checkerboard');
  const img = image.locator('img:visible');
  await expect(image).toBeVisible();
  await expect(img).toHaveAttribute('src', /\/clip\/image\/clip-2\?v=original$/);
  expect(
    await img.evaluate((el: HTMLImageElement) => {
      const canvas = document.createElement('canvas');
      canvas.width = el.naturalWidth;
      canvas.height = el.naturalHeight;
      canvas.getContext('2d')!.drawImage(el, 0, 0);
      return canvas.toDataURL() === (window as any).qrImage;
    })
  ).toBe(true);
  const src = await img.getAttribute('src');
  await page.evaluate(() => {
    const w = window as any;
    w.qrPending = false;
    w.emitTestEvent('image-qr-ready', 'clip-2');
  });
  await expect(image).toBeVisible();
  const qr = page.locator('aside [role=group]').filter({ hasText: 'https://clipleaf.app/' });
  await expect(qr).toBeVisible();
  await expect(qr).toHaveCSS('animation-duration', '0.14s');
  expect(await img.getAttribute('src')).toBe(src);
  await page.screenshot({
    path: info.outputPath('quickbar-qr-preview.png'),
    animations: 'disabled',
  });
  await input.press('ArrowUp');
  await expect(image).toHaveCount(0);
  await input.press('ArrowDown');
  await expect(image).toBeVisible();
  await expect(image).toHaveCSS('animation-name', 'none');
  await expect(page.locator('aside')).toContainText('https://clipleaf.app/');
  expect(await calls(page, 'decode_qr_code')).toEqual([]);
});

test('image preview shows the thumbnail before the QR result and keeps the image', async ({
  page,
}) => {
  let release!: () => void;
  const pending = new Promise<void>((resolve) => (release = resolve));
  let requests = 0;
  await page.route('**/clip/image/clip-2?*', async (route) => {
    requests++;
    await pending;
    await route.fallback();
  });
  await page.evaluate(() => ((window as any).qrPending = true));
  const input = page.getByRole('combobox');
  await input.press('ArrowDown');
  await input.press('ArrowDown');
  const image = page.locator('aside .img-checkerboard');
  const img = image.locator('img:visible');
  await expect(image).toBeVisible();
  await expect(img).toHaveAttribute('src', /\/thumb\/clip-2\?v=original$/);
  await expect(image).toHaveCSS('animation-name', 'none');
  const bounds = await image.boundingBox();
  await expect
    .poll(
      async () => (await calls(page, 'get_clip')).filter((call) => call.args.id === 'clip-2').length
    )
    .toBe(1);
  const qr = page.locator('aside').getByRole('group', { name: 'QR code in this image' });
  await expect(qr).toHaveCount(0);
  await expect.poll(() => requests).toBe(1);
  await expect(img).toHaveAttribute('src', /\/thumb\/clip-2\?v=original$/);
  release();
  await expect(img).toHaveAttribute('src', /\/image\/clip-2\?v=original$/);
  expect(await image.boundingBox()).toEqual(bounds);
  const src = await img.getAttribute('src');
  await page.evaluate(() => {
    const w = window as any;
    w.qrPending = false;
    w.emitTestEvent('image-qr-ready', 'clip-2');
  });
  await expect(qr).toBeVisible();
  await expect(qr).toContainText('https://clipleaf.app/');
  expect(await image.boundingBox()).toEqual(bounds);
  expect(await img.getAttribute('src')).toBe(src);
  expect(requests).toBe(1);
});

test('image preview opens decoded QR links', async ({ page }) => {
  const preview = page.locator('aside');
  await page.getByRole('combobox').fill('');
  await page.getByRole('combobox').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  const decoded = preview.getByRole('group', { name: 'QR code in this image' });
  await expect(decoded).toContainText('https://clipleaf.app/');
  await decoded.getByRole('button', { name: 'Open link' }).click();
  await expect
    .poll(async () => (await calls(page, 'open_url')).at(-1)?.args.url)
    .toBe('https://clipleaf.app/');
});

test('tray clear opens the same cancellable confirmation as QuickBar', async ({ page }) => {
  const requestClear = () =>
    page.evaluate(() => (window as any).emitTestEvent('confirm-clear-history'));
  const dialog = page.getByRole('alertdialog');
  await requestClear();
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await expect(dialog).not.toContainText('Only this computer');
  await page.keyboard.press('ArrowDown');
  await page.evaluate(() => {
    (window as any).emitTestEvent('quickbar-key', { key: 'ArrowDown' });
    (window as any).emitTestEvent('quickbar-key', { key: 'Enter' });
  });
  await expect(page.locator('#clip-item-clip-0')).toHaveAttribute('data-active', 'true');
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  expect(await calls(page, 'clear_non_pinned_history')).toEqual([]);
  await requestClear();
  await dialog.getByRole('button', { name: 'Clear', exact: true }).click();
  await expect(page.locator('#clip-item-clip-0')).toHaveCount(0);
  expect(await calls(page, 'clear_non_pinned_history')).toEqual([
    { cmd: 'clear_non_pinned_history', args: {} },
  ]);
  await expect(page.locator('.qb-toast-pill')).toHaveCount(0);
});

test('Windows shortcut hints use the same key names in the footer and menu', async ({ page }) => {
  await page.addInitScript(() =>
    Object.defineProperty(navigator, 'userAgent', { value: 'Windows NT 10.0' })
  );
  await page.reload();
  await expect(page.getByRole('row').first()).toBeVisible();
  await page.keyboard.press('Control+Shift+i');
  const footer = page.locator('.qb-hints');
  await expect(footer).toContainText('Ctrl+Enter');
  await expect(footer).toContainText('Ctrl+K');
  await page.keyboard.press('Control+Shift+i');
  await expect(
    page
      .locator('aside footer')
      .getByRole('button', { name: 'Paste to PowerPoint Enter', exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await page.locator('nav').getByRole('button', { name: 'Shortcuts' }).click();
  const menu = page.locator('.settings-sheet');
  for (const shortcut of ['Ctrl+K', 'Ctrl+P', 'Alt+Enter', 'Ctrl+Shift+↑↓', 'Ctrl+Backspace']) {
    await expect(menu.getByText(shortcut, { exact: true })).toBeVisible();
  }
});

test('copy mode offers paste in the preview and plain-text copy in actions', async ({ page }) => {
  await page.evaluate(() => {
    (window as any).autoPaste = false;
    (window as any).emitTestEvent('settings-changed');
  });
  const preview = page.locator('aside footer');
  const input = page.getByRole('combobox');
  for (let i = 0; i < 3; i++) await input.press('ArrowDown');
  await expect(preview.getByRole('button', { name: /^Copy (Enter|↵)$/ })).toBeVisible();
  await expect(preview.getByRole('button', { name: 'Paste', exact: true })).toBeVisible();
  await input.press('Control+k');
  await page.getByPlaceholder('Search actions').fill('plain text');
  await page.locator('#action-format').click();
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).at(-1)?.args)
    .toEqual({
      id: 'clip-3',
      mode: 'copy',
      plain: true,
    });
  for (let i = 0; i < 3; i++) await input.press('ArrowDown');
  await preview.getByRole('button', { name: 'Paste', exact: true }).click();
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).at(-1)?.args)
    .toEqual({
      id: 'clip-3',
      mode: 'paste',
      plain: false,
    });
});

for (const [autoPaste, alternate] of [
  [true, 'Paste rich text'],
  [false, 'Copy with formatting'],
] as const) {
  test(`plain-text default offers ${alternate} only for a clip with formatting`, async ({
    page,
  }) => {
    await page.evaluate((autoPaste) => {
      const w = window as any;
      w.autoPaste = autoPaste;
      w.__setPasteFormat('takePlain');
      w.emitTestEvent('settings-changed');
    }, autoPaste);
    const preview = page.locator('aside footer');
    const button = page.locator('#action-format');
    await expect(preview.getByRole('button', { name: alternate })).toHaveCount(0);
    const input = page.getByRole('combobox');
    await input.press('Control+k');
    await page.getByPlaceholder('Search actions').fill(alternate);
    await expect(page.locator('#menu-entries [role=status]')).toBeVisible();
    await expect(button).toHaveCount(0);
    await page.keyboard.press('Escape');
    for (let i = 0; i < 3; i++) await input.press('ArrowDown');
    await input.press('Control+k');
    await page.getByPlaceholder('Search actions').fill(alternate);
    await expect(button).toHaveAccessibleName(alternate);
    await button.click();
    await expect
      .poll(async () => (await calls(page, 'paste_clip')).at(-1)?.args)
      .toEqual({
        id: 'clip-3',
        mode: autoPaste ? 'paste' : 'copy',
        plain: false,
      });
  });
}

test('image-only selections enable merging and mixed selections skip images', async ({ page }) => {
  await page.evaluate(() => {
    (window as any).autoPaste = false;
    (window as any).emitTestEvent('settings-changed');
  });
  for (const id of [2, 9]) {
    const row = page.locator('#clip-item-clip-' + id);
    await row.hover();
    await row.getByRole('button', { name: 'Select / deselect' }).click();
  }
  const merge = page.locator('[data-selection]').getByRole('button', { name: /Merge and copy/ });
  const stitch = page.locator('[data-selection]').getByRole('button', { name: /Stitch and copy/ });
  await expect(stitch).toBeEnabled();
  await expect(page.locator('[data-selection]')).toContainText('Stitch and copy');
  await expect(page.locator('[data-selection]')).not.toContainText(/Merge|newline/);
  const textRow = page.locator('#clip-item-clip-3');
  await textRow.hover();
  await textRow.getByRole('button', { name: 'Select / deselect' }).click();
  await expect(page.locator('[data-selection] .qb-go')).toContainText('Paste in order');
  await page.locator('#clip-item-clip-0 .clip-glyph').click();
  await expect(page.locator('[data-selection] small')).toHaveText([
    'Skipped in merge',
    'Skipped in merge',
  ]);
  await merge.click();
  await expect
    .poll(async () => (await calls(page, 'paste_clips')).at(-1)?.args)
    .toEqual({
      ids: ['clip-3', 'clip-0'],
      mode: 'copy',
    });
});

for (const key of ['Enter', 'Control+Enter']) {
  test('stitching keeps selection order and direction on ' + key, async ({ page }, testInfo) => {
    for (const id of [9, 2]) {
      const row = page.locator('#clip-item-clip-' + id);
      await row.hover();
      await row.getByRole('button', { name: 'Select / deselect' }).click();
    }
    const input = page.getByRole('combobox');
    await input.press('Control+k');
    await page.locator('#action-stitch').click();
    await expect(page.locator('[data-result] [data-stitch-size]')).toHaveText('800 × 920');
    await page.keyboard.press('ArrowRight');
    await expect(page.locator('[data-result] .qb-tabs [aria-pressed=true]')).toHaveText(
      'Horizontal'
    );
    await expect(page.locator('[data-result] [data-stitch-size]')).toHaveText('1840 × 520');
    await page.screenshot({ path: testInfo.outputPath('stitch.png') });
    await input.press('Escape');
    await expect(page.locator('[data-selection] .qb-tabs [aria-pressed=true]')).toHaveText(
      'Horizontal'
    );
    await input.press(key);
    await expect
      .poll(async () => (await calls(page, 'use_image_result')).at(-1)?.args.mode)
      .toBe(key === 'Enter' ? 'paste' : 'copy');
    expect((await calls(page, 'begin_image')).at(-1)?.args.ids).toEqual(['clip-9', 'clip-2']);
    expect((await calls(page, 'prepare_stitch')).at(-1)?.args).toMatchObject({
      horizontal: true,
      align: true,
    });
    expect(await calls(page, 'paste_clips')).toEqual([]);
  });
}

async function openCompression(page: Page) {
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  await page.locator('#action-compress').click();
  return page.locator('[data-result="compress"]');
}

async function selectImage(page: Page) {
  const input = page.getByRole('combobox');
  await input.press('ArrowDown');
  await input.press('ArrowDown');
}

for (const [locale, width] of [
  ['en', 820],
  ['zh-CN', 620],
  ['en', 400],
] as const) {
  test('compression sizes and header fit ' + locale + ' at ' + width, async ({ page }) => {
    await page.setViewportSize({ width, height: 450 });
    const zh = locale === 'zh-CN';
    await page.evaluate((locale) => {
      const w = window as any;
      w.locale = locale;
      w.transparentImage = true;
      w.deferImage = true;
      w.emitTestEvent('settings-changed');
    }, locale);
    await expect(page.locator('html')).toHaveAttribute('lang', locale);
    await selectImage(page);
    const result = await openCompression(page);
    const caption = result.locator('figcaption');
    await expect(caption).toHaveText(
      zh
        ? '750 KB → 318 KB，小了 58% · 透明部分已填成白色'
        : '750 KB → 318 KB, 58% smaller · Transparent areas filled with white'
    );
    const header = result.locator('header');
    const bounds = await header.boundingBox();
    await expect(result.locator('.qb-go')).toBeEnabled();
    await expect(header.locator('.qb-tabs')).toHaveCount(0);
    await page.evaluate(() => (window as any).finishImage());
    const group = header.locator('.qb-tabs');
    await expect(group.locator('button')).toHaveText(
      zh
        ? ['清晰 318 KB', '较小 198 KB', '最小 90 KB']
        : ['Clear 318 KB', 'Smaller 198 KB', 'Smallest 90 KB']
    );
    await expect(group.locator('[aria-pressed=true]')).toContainText('318 KB');
    expect(await header.boundingBox()).toEqual(bounds);
    expect(
      await header.evaluate((node) => {
        const box = node.getBoundingClientRect();
        return [...node.querySelectorAll('button, span')].every((element) => {
          const rect = element.getBoundingClientRect();
          return (
            element.scrollWidth <= element.clientWidth &&
            rect.left >= box.left &&
            rect.right <= box.right &&
            rect.bottom <= box.bottom
          );
        });
      })
    ).toBe(true);
    await group.locator('button').last().click();
    await expect(caption).toContainText(zh ? '尺寸改为 1600 × 1040' : 'Resized to 1600 × 1040');
    await expect(group).toHaveAttribute('data-sliding', '');
    await page.keyboard.press('ArrowLeft');
    await expect(caption).toContainText('198 KB');
    await page.keyboard.press('ArrowRight');
    await expect(caption).toContainText('90 KB');
    expect(await calls(page, 'prepare_image', 'finish_compression')).toHaveLength(2);
  });
}

test('compression keeps every frame during decode and Enter waits for the selected tier', async ({
  page,
}) => {
  await selectImage(page);
  const result = await openCompression(page);
  const caption = result.locator('figcaption');
  await expect(caption).toContainText('318 KB');
  const img = result.locator('img');
  await result.evaluate(async (node) => {
    await Promise.all(node.getAnimations({ subtree: true }).map((animation) => animation.finished));
  });
  const first = await img.getAttribute('src');
  await page.evaluate(() => {
    const w = window as any;
    const decode = HTMLImageElement.prototype.decode;
    HTMLImageElement.prototype.decode = async function () {
      await decode.call(this);
      await new Promise<void>((resolve) => (w.finishDecode = resolve));
    };
    const ctx = document.createElement('canvas').getContext('2d')!;
    w.framesChecked = 0;
    w.blankFrames = 0;
    function sample() {
      const root = document.querySelector('[data-result=compress]')!;
      const photo = root.querySelector('img');
      const button = root.querySelector<HTMLButtonElement>('.qb-go');
      w.framesChecked++;
      if (
        !photo?.complete ||
        !photo.naturalWidth ||
        !photo.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true }) ||
        !photo.clientHeight ||
        !photo.clientWidth ||
        !button ||
        button.disabled
      )
        w.blankFrames++;
      else {
        ctx.drawImage(photo, 0, 0);
        if (ctx.getImageData(2, 2, 1, 1).data[2] < 150) w.blankFrames++;
      }
      w.frame = requestAnimationFrame(sample);
    }
    sample();
  });
  const smaller = result.locator('.qb-tabs button').nth(1);
  await smaller.click();
  await page.waitForFunction(() => !!(window as any).finishDecode);
  await expect(img).toHaveAttribute('src', first!);
  await expect(result.locator('footer button:disabled')).toHaveCount(0);
  await page.evaluate(() => (window as any).finishDecode());
  await expect(caption).toContainText('198 KB');
  await expect(img).not.toHaveAttribute('src', first!);
  const sampled = await page.evaluate(async () => {
    const w = window as any;
    await new Promise(requestAnimationFrame);
    cancelAnimationFrame(w.frame);
    return { frames: w.framesChecked, blank: w.blankFrames };
  });
  expect(sampled.frames).toBeGreaterThan(1);
  expect(sampled.blank).toBe(0);
  test.info().annotations.push({ type: 'frames', description: String(sampled.frames) });
  await page.keyboard.press('ArrowLeft');
  await expect(img).toHaveAttribute('src', first!);
  await expect(caption).toContainText('318 KB');
  await page.evaluate(() => ((window as any).finishDecode = undefined));
  await result.locator('.qb-tabs button').last().click();
  await page.waitForFunction(() => !!(window as any).finishDecode);
  await page.keyboard.press('Enter');
  expect(await calls(page, 'use_image_result')).toEqual([]);
  await page.evaluate(() => (window as any).finishDecode());
  await expect
    .poll(async () => (await calls(page, 'use_image_result'))[0]?.args)
    .toMatchObject({
      token: 1,
      tier: 2,
      mode: 'paste',
      name: expect.stringMatching(/^Screenshot .*\.jpg$/),
    });
});

test('a failed compression preview cannot be taken and switching back restores the image', async ({
  page,
}) => {
  await selectImage(page);
  const result = await openCompression(page);
  await expect(result.locator('figcaption')).toContainText('318 KB');
  await page.evaluate(() => {
    HTMLImageElement.prototype.decode = () => Promise.reject(new Error('decode failed'));
  });
  await result.locator('.qb-tabs button').last().click();
  await expect(result.getByRole('status')).toBeVisible();
  await expect(result.locator('.qb-go')).toBeDisabled();
  await page.keyboard.press('Enter');
  expect(await calls(page, 'use_image_result')).toEqual([]);
  await result.locator('.qb-tabs button').first().click();
  await expect(result.locator('img')).toBeVisible();
  await expect(result.locator('.qb-go')).toBeEnabled();
});

test('compression reopens at Clear and ignores a cancelled background result', async ({ page }) => {
  await selectImage(page);
  const result = await openCompression(page);
  await result.locator('.qb-tabs button').last().click();
  await expect(result.locator('figcaption')).toContainText('90 KB');
  await page.keyboard.press('Escape');
  await page.evaluate(() => ((window as any).deferImage = true));
  await openCompression(page);
  await expect(result.locator('figcaption')).toHaveText('750 KB → 318 KB, 58% smaller');
  await page.keyboard.press('Escape');
  await expect.poll(() => calls(page, 'discard_image')).toHaveLength(2);
  await page.evaluate(() => {
    const w = window as any;
    w.finishImage();
    w.tiers = [2];
  });
  await openCompression(page);
  await expect(result.locator('figcaption')).toContainText('90 KB');
  await expect(result.locator('.qb-tabs')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.evaluate(() => ((window as any).tiers = []));
  await openCompression(page);
  await expect(result.getByRole('status')).toHaveText('This image is already small');
  await expect(result.locator('footer button')).toHaveCount(1);
  await page.keyboard.press('Enter');
  expect(await calls(page, 'use_image_result')).toEqual([]);
});

test('saving preserves the history search on cancel and error and copying uses the same filename', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await input.press('Control+k');
  await page.locator('#action-saveFile').click();
  await expect.poll(async () => (await calls(page, 'save_clip_file')).length).toBe(1);
  await expect(input).toHaveValue('');
  await expect(input).toBeFocused();
  await page.evaluate(() => {
    (window as any).saveFails = true;
  });
  await input.press('Control+k');
  await page.locator('#action-saveFile').click();
  await expect(page.getByText(/Could not save the file/)).toBeVisible();
  const filename = (await calls(page, 'save_clip_file'))[0].args.name;
  expect(filename).toMatch(/^Text .*\.txt$/);
  await input.press('Control+k');
  await page.locator('#action-copyFile').click();
  await expect
    .poll(async () => (await calls(page, 'use_clip_file'))[0]?.args)
    .toEqual({ id: 'clip-0', mode: 'copy', name: filename });
});

test('normal images auto-load original preview while huge images require manual expand', async ({
  page,
}) => {
  await page.getByRole('combobox').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect
    .poll(async () => (await calls(page, 'get_clip')).some((call) => call.args.id === 'clip-2'))
    .toBe(true);
  const image = page.locator('aside .img-checkerboard img:visible');
  await expect(image).toHaveAttribute('src', /\/image\/clip-2\?v=original$/);
  await page.getByRole('combobox').fill('review');
  await expect(image).toHaveAttribute('src', /\/thumb\/clip-9\?v=original$/);
  await page.getByRole('button', { name: 'Expand preview' }).click();
  await expect(image).toHaveAttribute('src', /\/image\/clip-9\?v=original$/);
});

test('multi-selection is distinct from keyboard focus and exposes image skipping', async ({
  page,
}) => {
  await page.getByRole('combobox').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page
    .locator('#clip-item-clip-0 [role=gridcell]')
    .first()
    .getByRole('button')
    .click({ modifiers: ['ControlOrMeta'] });
  await expect(page.locator('#clip-item-clip-2')).toHaveAttribute('aria-selected', 'false');
  await page
    .locator('#clip-item-clip-2')
    .getByRole('button', { name: 'Select / deselect' })
    .click();
  await expect(page.locator('[data-selection] .qb-go')).toContainText('Paste in order');
  await page
    .locator('#clip-item-clip-1')
    .getByRole('button', { name: 'Select / deselect' })
    .click();
  await expect(page.locator('#clip-item-clip-0 .clip-check')).toHaveText('1');
  await expect(page.locator('#clip-item-clip-2 .clip-check')).toHaveText('2');
  await expect(page.locator('#clip-item-clip-1 .clip-check')).toHaveText('3');
});

test('multi-selection works from the keyboard and Enter pastes it after mouse toggles', async ({
  page,
}) => {
  const pasted = async () => (await calls(page, 'paste_clips')).map((c) => c.args.ids);
  await page.getByRole('combobox').focus();
  await page.keyboard.press('Shift+ArrowDown');
  await expect(page.locator('[data-selection]')).toContainText('2 selected');
  await expect(page.locator('[data-selection] .qb-go')).toContainText('Merge paste');
  await page.keyboard.press('Enter');
  await expect.poll(pasted).toEqual([['clip-0', 'clip-1']]);

  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  for (const id of ['clip-3', 'clip-5']) {
    const row = page.locator(`#clip-item-${id}`);
    await row.hover();
    await row.getByRole('button', { name: 'Select / deselect' }).click();
  }
  await expect(page.getByRole('combobox')).toBeFocused();
  await expect(page.locator('[data-selection] .qb-go')).toContainText('Merge paste');
  await page.keyboard.press('Enter');
  await expect.poll(pasted).toEqual([
    ['clip-0', 'clip-1'],
    ['clip-3', 'clip-5'],
  ]);
});

test('shift-click selects a range and Enter uses a single checked row', async ({ page }) => {
  const footer = page.locator('[data-selection]');
  const body = (id: string) =>
    page.locator(`#clip-item-${id} [role=gridcell]`).nth(1).getByRole('button');
  await body('clip-1').click({ modifiers: ['Shift'] });
  await expect(footer).toContainText('1 selected');
  await body('clip-3').click({ modifiers: ['Shift'] });
  await expect(footer).toContainText('3 selected');
  await page.keyboard.press('Escape');
  await body('clip-3').click({ modifiers: ['ControlOrMeta'] });
  await page.locator('#clip-item-clip-5').hover();
  await expect(page.locator('#clip-item-clip-5')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('Enter');
  const used = await calls(page, 'paste_clip', 'paste_clips');
  expect(used.map((c) => c.args.id ?? c.args.ids)).toEqual(['clip-3']);
});

test('opening a link requests the stored record by id, including a partial preview', async ({
  page,
}) => {
  await page.evaluate(async () => {
    const path = '/clipboard.js';
    const { clipboardStore: store } = await import(path);
    store.recentItems = [
      {
        ...store.recentItems[0],
        id: 'partial',
        content: 'https://example.org/short',
        contentBytes: 300000,
        isLink: true,
      },
    ];
  });
  await page.getByRole('combobox').press('Control+k');
  await page.locator('#action-open').click();
  expect(await calls(page, 'open_url', 'open_clip_url')).toEqual([
    { cmd: 'open_clip_url', args: { id: 'partial' } },
  ]);
});

test('search editing never deletes a matching clip', async ({ page }) => {
  const input = page.getByRole('combobox');
  for (const shortcut of ['Meta+Backspace', 'Control+Backspace', 'Control+Delete']) {
    await input.fill('needle');
    await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-needle');
    await input.press(shortcut);
    expect(await calls(page, 'delete_clip', 'batch_delete_clips')).toEqual([]);
  }
});

test('switching panels searches within favorites before truncating results', async ({ page }) => {
  await page.evaluate(async () => {
    await (window as any).__TAURI_INTERNALS__.invoke('toggle_pin', {
      id: 'clip-1000',
      isPinned: true,
    });
  });
  await page.getByRole('combobox').fill('many');
  await expect(page.getByText('Showing the first 1000 results. Refine your search.')).toBeVisible();
  await page
    .getByRole('button', { name: /Favorites/ })
    .first()
    .click();
  await expect(page.locator('#clip-item-clip-1000')).toBeVisible();
  await expect(page.getByText('Showing the first 1000 results. Refine your search.')).toHaveCount(
    0
  );
});

test('deletion during page load permits a new page request', async ({ page }) => {
  const read = await hold(page, 'get_recent_clips');
  const pending = await page.evaluateHandle(async () => {
    const path = '/clipboard.js';
    const { clipboardStore: store } = await import(path);
    return { store, fetch: store.loadMoreRecent() };
  });
  await read.waiting();
  await pending.evaluate(({ store }) => store.deleteItem('clip-3'));
  await read.release();
  const result = await pending.evaluate(async ({ store, fetch }) => {
    await fetch;
    await store.loadMoreRecent();
    return [store.isLoadingMore, store.recentItems.length];
  });
  expect(result).toEqual([false, 199]);
});

test('one-time edits keep the original and sequence paste uses selection order', async ({
  page,
}) => {
  const aside = page.locator('aside');
  await aside.getByRole('button', { name: 'Edit content', exact: true }).click();
  await aside.locator('textarea').fill('temporary draft');
  await aside.getByRole('button', { name: 'Paste once' }).click();
  await expect(aside.locator('textarea')).toHaveCount(0);
  expect(await calls(page, 'use_draft', 'update_clip_content')).toEqual([
    { cmd: 'use_draft', args: { text: 'temporary draft', mode: 'paste' } },
  ]);
  await expect(aside.locator('pre')).toContainText('Keep common actions');
  const input = page.getByRole('combobox');
  await input.focus();
  await input.press('Shift+ArrowDown');
  await page.getByRole('button', { name: /Paste in order/ }).click();
  expect((await calls(page, 'start_paste_sequence'))[0].args.ids).toEqual(['clip-0', 'clip-1']);
});

test('deleting the cursor row keeps the cursor in place', async ({ page }) => {
  await page.getByRole('combobox').focus();
  for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowDown');
  await expect(page.locator('#clip-item-clip-3')).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('ControlOrMeta+Backspace');
  await expect(page.locator('#clip-item-clip-3')).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-active', 'true');
  await page.getByRole('button', { name: 'Undo', exact: true }).click();
  await expect
    .poll(async () => (await calls(page, 'undo_delete_clip')).at(-1)?.args)
    .toEqual({ id: 'clip-3' });
  await expect(page.locator('#clip-item-clip-3')).toBeVisible();
});

test('limited text preview explains that copy still uses complete content', async ({ page }) => {
  await page.getByRole('combobox').fill('large');
  const expand = page.getByRole('button', { name: 'Expand preview' });
  await expect(expand).toBeVisible();
  await expand.click();
  await expect(
    page.getByText('Preview limited to 1 MB. Copy and paste use the full content.')
  ).toBeVisible();
  await expect(expand).toHaveCount(0);
  await expect(page.locator('pre')).toHaveText('Detail for large');
  await expect(
    page.locator('aside').getByRole('button', { name: 'Edit content', exact: true })
  ).toBeDisabled();
});

test('row mouse actions show immediate pin badge, pinned count, and keep row height on edit', async ({
  page,
}) => {
  const row = page.locator('#clip-item-clip-1');
  await page.keyboard.press('Control+Shift+i');
  await row.hover();
  await row.getByRole('button', { name: 'Favorite', exact: true }).click();
  await expect(row.getByRole('button', { name: 'Unfavorite', exact: true })).toBeVisible();
  await expect(row.getByRole('button', { name: 'Unfavorite' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.locator('[data-pinned-count]')).toHaveText('1');
  await editRowLabel(page, row);
  const input = row.getByRole('textbox', { name: 'Edit label' });
  await input.fill('Mouse label');
  expect((await row.boundingBox())?.height).toBe(56);
  await page.locator('#clip-item-clip-3').hover();
  await input.press('Enter');
  await expect(row).toContainText('Mouse label');
  await row.hover();
  await row.getByRole('button', { name: 'Item actions' }).click();
  await page.getByRole('menuitem', { name: /^Delete/ }).click();
  await expect(row).toHaveCount(0);
  const recorded = await page.evaluate(() => (window as any).calls);
  expect(recorded.find((call: any) => call.cmd === 'set_clip_label').args).toEqual({
    id: 'clip-1',
    label: 'Mouse label',
  });
  expect(recorded.find((call: any) => call.cmd === 'delete_clip').args).toEqual({ id: 'clip-1' });
  expect(
    recorded.filter((call: any) => call.cmd === 'paste_clip' || call.cmd === 'paste_clips')
  ).toEqual([]);
});

test('category filters, creating pinned snippets, and editing preview content work end-to-end', async ({
  page,
}) => {
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(1);
  await expect(page.locator('#clip-item-clip-1')).toBeVisible();
  await page.getByRole('button', { name: 'All', exact: true }).click();

  await page.getByRole('button', { name: /^Favorites/ }).click();
  const create = page.getByRole('button', { name: 'New', exact: true });
  await expect(create).toHaveCount(1);
  await create.click();
  await expect(page.getByText('No favorites yet')).toHaveCount(0);
  await page.getByPlaceholder('Label (optional)').fill('Standup');
  await page.getByPlaceholder('Type reusable text, snippet, or prompt...').fill('Daily update');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.locator('#clip-item-created-pinned')).toContainText('Standup');

  await page.locator('aside').getByRole('button', { name: 'Edit content', exact: true }).click();
  await page.locator('aside textarea').fill('Updated daily note');
  await page.locator('#clip-item-created-pinned').hover();
  await page.evaluate(() => {
    (window as any).emitTestEvent('quickbar-hidden');
    (window as any).emitTestEvent('quickbar-opened', { panel: 'pinned' });
  });
  await expect(page.locator('aside textarea')).toHaveValue('Updated daily note');
  await page.locator('aside').getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.locator('aside pre')).toHaveText('Updated daily note');
});

test('Escape cancels row editing without closing QuickBar or saving', async ({ page }) => {
  const row = page.locator('#clip-item-clip-0');
  await row.hover();
  await editRowLabel(page, row);
  await row.getByRole('textbox').fill('discard this');
  await row.getByRole('textbox').press('Escape');
  await expect(row.getByRole('textbox')).toHaveCount(0);
  await expect(page.getByRole('combobox')).toBeVisible();
  expect(await calls(page, 'hide_quickbar', 'set_clip_label', 'paste_clip')).toEqual([]);
});

test('row content preserves full width before and during hover', async ({ page }) => {
  const row = page.locator('#clip-item-clip-1');
  const content = row.locator('[role=gridcell]').nth(1);
  const rowWidth = await row.evaluate((node) => node.clientWidth);
  const before = await content.evaluate((node) => node.clientWidth);
  expect(before).toBe(rowWidth - 9 - 36 - 11 - 11);
  await row.hover();
  expect(await content.evaluate((node) => node.clientWidth)).toBe(before);
  await expect(row.locator('.row-actions')).toHaveCount(0);
});

test('row times line up with the first line of the title', async ({ page }) => {
  for (const [id, title] of [
    ['clip-0', '.two'],
    ['clip-1', '.line'],
    ['clip-7', '.truncate'],
  ]) {
    const row = page.locator('#clip-item-' + id);
    const top = (await row.locator(title).first().boundingBox())!.y;
    const time = (await row.locator('.at').boundingBox())!.y;
    expect(Math.abs(time - top)).toBeLessThanOrEqual(1);
  }
});

test('file rows show basenames with +N badge and Windows paths split correctly', async ({
  page,
}) => {
  const multi = page.locator('#clip-item-clip-7');
  await expect(multi).toContainText('report.pdf');
  await expect(multi).toContainText('budget.xlsx');
  await expect(multi.getByText('+1')).toBeVisible();
  await expect(multi).not.toContainText('/tmp/');
  expect(await multi.locator('.clip-hit').getAttribute('aria-description')).not.toMatch(/\s{2}/);

  const windows = page.locator('#clip-item-clip-8');
  await expect(windows).toContainText('report.docx');
  await expect(windows).toContainText('C:\\Users\\me');
});

test('duplicate file preview paths render both entries and keep the total count', async ({
  page,
}) => {
  await page.evaluate(() => {
    (window as any).capture({
      id: 'duplicate-files',
      contentType: 'files',
      content: JSON.stringify(['/qa/report.pdf', '/qa/report.pdf']),
      timestamp: Date.now() / 1000,
      isPinned: false,
      pinOrder: null,
      label: null,
      sourceApp: 'Editor',
      hasHtml: false,
      contentBytes: 60,
      fileCount: 3,
      isLink: false,
    });
  });
  const row = page.locator('#clip-item-duplicate-files');
  const filenames = row.getByText('report.pdf', { exact: true });
  await expect(filenames).toHaveCount(2);
  await expect(row.getByText('+1', { exact: true })).toBeVisible();
  await filenames.first().click();
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([{ cmd: 'paste_clip', args: { id: 'duplicate-files', mode: 'paste', plain: false } }]);
});

test('screenshots cover normalized multi-word hits across the text preview', async ({
  page,
}, info) => {
  await page.getByRole('combobox').fill('abc "设计"');
  await expect(page.locator('#clip-item-mixed-search mark')).toHaveText(['ＡＢＣ', '设计']);
  const marks = page.locator('aside pre mark');
  await expect(marks).toHaveText(['ＡＢＣ', '设计', 'ABC']);
  await expect(marks.first()).toBeInViewport();
  await page.screenshot({ path: info.outputPath('quickbar-search-preview.png') });
});

test('preview keeps excerpt offsets while loading and ignores late highlights', async ({
  page,
}) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      const result = await invoke(cmd, args);
      if (cmd === 'get_preview_highlights' && args.id === 'needle')
        await new Promise<void>((resolve) => (w.releaseHighlights = resolve));
      return result;
    };
  });
  const input = page.getByRole('combobox');
  const preview = page.locator('aside pre');
  const marks = preview.locator('mark');
  await input.fill('needle');
  await page.waitForFunction(() => !!(window as any).releaseHighlights);
  await expect(preview).toHaveText('needle');
  await expect(marks).toHaveText('needle');
  await input.fill('abc "设计"');
  await expect(marks).toHaveText(['ＡＢＣ', '设计', 'ABC']);
  await page.evaluate(() => (window as any).releaseHighlights());
  await expect(marks).toHaveText(['ＡＢＣ', '设计', 'ABC']);
});

test('wheel scrolling stays inside the list and preview without moving QuickBar', async ({
  page,
}) => {
  await expectFixedWindow(page);
  const panel = page.locator('div.quickbar-panel');
  await expectInternalScroll(panel, page.locator('#clipboard-results'));
  await page.getByRole('combobox').fill('needle');
  await expect(page.locator('aside pre')).toContainText('needle at the end');
  await expectInternalScroll(panel, page.locator('aside [aria-busy]'));
});

test('preview scrolls to a late match and previews joined lines before pasting', async ({
  page,
}) => {
  await page.getByRole('combobox').fill('needle');
  const preview = page.locator('aside');
  const body = preview.locator('[aria-busy]');
  await expect(preview.locator('pre')).toContainText('needle at the end');
  await expect(preview.locator('mark')).toHaveText('needle');
  await expect.poll(() => body.evaluate((el) => el.scrollTop)).toBeGreaterThan(100);
  await expect(preview.locator('mark')).toBeInViewport();
  const join = preview.getByRole('button', { name: 'Join wrapped lines' });
  await expect(preview.locator('footer button')).toHaveCount(5);
  await expect(
    preview.locator('footer').getByRole('button', { name: 'Edit content' })
  ).toBeVisible();
  await expect(
    preview.locator('footer').getByRole('button', { name: 'Copy', exact: true })
  ).toHaveCount(1);
  await join.click();
  const joined = 'A wrapped line '.repeat(120) + 'needle at the end';
  await expect(preview.locator('pre').first()).toHaveText(joined);
  await expect(preview.locator('pre').last()).toContainText('A wrapped line\nA wrapped line', {
    useInnerText: false,
  });
  await page.keyboard.press('Escape');
  await expect(join).toBeVisible();
  expect(await calls(page, 'use_draft')).toEqual([]);
  await join.click();
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toEqual([{ cmd: 'use_draft', args: { text: joined, mode: 'paste' } }]);
});

test('source and category filters combine and each file copies its own path', async ({ page }) => {
  await page.getByRole('button', { name: 'Show clips from Editor', exact: true }).click();
  const clear = page.getByRole('button', { name: 'Clear source filter (Editor)' });
  await expect(clear).toBeVisible();
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(0);
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  await page
    .locator('aside li')
    .filter({ hasText: 'budget.xlsx' })
    .getByRole('button', { name: 'Copy path' })
    .click();
  await expect
    .poll(() => calls(page, 'copy_plain_text'))
    .toEqual([{ cmd: 'copy_plain_text', args: { text: '/tmp/budget.xlsx' } }]);
  await clear.click();
  await expect(clear).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Files', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test('labeled rows keep a one-line preview next to the label', async ({ page }) => {
  const labeled = page.locator('#clip-item-clip-6');
  await expect(labeled).toContainText('Build gate');
  await expect(labeled).toContainText('bun run check');
});

test('moving the highlight across a scrolled list keeps rows in place', async ({ page }) => {
  const grid = page.locator('#clipboard-results');
  const indicator = grid.locator('.row-indicator');
  expect(
    await indicator.evaluate((el) => {
      const row = el.parentElement!.querySelector('[data-active=true]')!;
      const box = el.getBoundingClientRect();
      return [
        Math.round(box.top - el.parentElement!.getBoundingClientRect().top),
        box.top - row.getBoundingClientRect().top,
      ];
    })
  ).toEqual([4, 0]);
  await page.locator('#clip-item-clip-6').hover();
  await expect(page.locator('[data-active=true]')).toHaveId('clip-item-clip-6');
  const scroll = await grid.evaluate((el) => {
    el.scrollTop = 234;
    return el.scrollTop;
  });
  expect(scroll).toBeGreaterThan(0);
  for (const index of [7, 8, 9, 10, 9, 8, 7, 6]) {
    const row = page.locator(`#clip-item-clip-${index}`);
    const box = (await row.boundingBox())!;
    await page.mouse.move(150, box.y + box.height / 2);
    await expect(row).toHaveAttribute('data-active', 'true');
    await indicator.evaluate(async (el) => {
      await Promise.all(el.getAnimations().map((animation) => animation.finished));
    });
    expect(await grid.evaluate((el) => el.scrollTop)).toBe(scroll);
  }
});

test('opening under a stationary pointer keeps the first row selected until the mouse moves', async ({
  page,
}) => {
  await page.clock.install();
  const row = page.locator('#clip-item-clip-3');
  const bounds = (await row.boundingBox())!;
  const x = Math.round(bounds.x + bounds.width / 2);
  const y = Math.round(bounds.y + bounds.height / 2);
  await page.locator('.quickbar-panel').dispatchEvent('pointerenter', {
    pointerType: 'mouse',
    clientX: x,
    clientY: y,
  });
  await page.mouse.move(x, y);
  await page.clock.runFor(180);
  const active = page.locator('[data-active=true]');
  await expect(active).toHaveId('clip-item-clip-0');
  await page.keyboard.press('ArrowDown');
  await expect(active).toHaveId('clip-item-clip-1');
  await page.mouse.move(x - 12, y);
  await expect(active).toHaveId('clip-item-clip-3');
});

test('keyboard selection survives stationary pointer events until the mouse moves', async ({
  page,
}) => {
  const row = page.locator('#clip-item-clip-1');
  const box = (await row.boundingBox())!;
  const x = Math.floor(box.x + 100);
  const y = Math.floor(box.y + box.height / 2);
  await page.mouse.move(x, y);
  await expect(row).toHaveAttribute('data-active', 'true');
  await page.keyboard.press('ArrowDown');
  const next = page.locator('#clip-item-clip-2');
  await expect(next).toHaveAttribute('data-active', 'true');
  for (const clientX of [x, x - 2]) {
    await row.dispatchEvent('pointermove', { pointerType: 'mouse', clientX, clientY: y });
    await expect(next).toHaveAttribute('data-active', 'true');
  }
  await page.mouse.move(x - 10, y);
  await expect(row).toHaveAttribute('data-active', 'true');
});

for (const [dwell, expected] of [
  [120, 'clip-1'],
  [160, 'clip-3'],
] as const) {
  test(`diagonal pointer travel into the preview with a ${dwell} ms stop`, async ({ page }) => {
    const start = page.locator('#clip-item-clip-1 .clip-hit');
    await page.locator('#clip-item-clip-0 .clip-hit').hover();
    await start.hover();
    const active = page.locator('[data-active=true]');
    await expect(active).toHaveId('clip-item-clip-1');
    const from = await start.boundingBox();
    const to = await page.locator('aside footer button').last().boundingBox();
    if (!from || !to) throw new Error('Missing clip or paste button');
    const endX = to.x + to.width / 2;
    const endY = to.y + to.height / 2;
    const now = Date.now();
    await page.clock.install({ time: now });
    await page.clock.pauseAt(now + 1000);
    const stop = (await page.locator('#clip-item-clip-3').boundingBox())!;
    await page.mouse.move(stop.x + stop.width - 18, stop.y + stop.height / 2, { steps: 9 });
    await expect(page.locator('.clip-row:hover')).toHaveId('clip-item-clip-3');
    await page.clock.runFor(dwell);
    await expect(active).toHaveId(`clip-item-${expected}`);
    await page.mouse.move(endX, endY, { steps: 17 });
    await page.clock.runFor(200);
    await expect(active).toHaveId(`clip-item-${expected}`);
    await page.mouse.down();
    await page.mouse.up();
    await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe(expected);
  });
}

test('hover follows a downward stroke that drifts toward the preview', async ({ page }) => {
  const first = (await page.locator('#clip-item-clip-0').boundingBox())!;
  await page.mouse.move(first.x + 80, first.y + 10);
  await page.mouse.move(first.x + 80, first.y + 20);
  await page.mouse.move(first.x + 160, first.y + 220, { steps: 40 });
  const row = page.locator('.clip-row:hover');
  await expect(row).not.toHaveId('clip-item-clip-0');
  await expect(row).toHaveAttribute('data-active', 'true', { timeout: 100 });
});

test('Escape hides at once and later keys leave the list alone', async ({ page }) => {
  const animated = await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      const result = invoke(cmd, args);
      if (cmd === 'hide_quickbar') await new Promise<void>((resolve) => (w.hidden = resolve));
      return result;
    };
    const press = (key: string, ctrlKey = false) =>
      document
        .querySelector('#quickbar-search')!
        .dispatchEvent(
          new KeyboardEvent('keydown', { key, ctrlKey, bubbles: true, cancelable: true })
        );
    press('Escape');
    press('Backspace', true);
    press('Enter');
    return document.querySelector('.quickbar-panel')!.getAnimations().length;
  });
  expect(animated).toBe(0);
  await expect.poll(() => calls(page, 'hide_quickbar')).toHaveLength(1);
  expect(await calls(page, 'delete_clip', 'paste_clip')).toEqual([]);
  await page.evaluate(() => (window as any).hidden());
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('#clip-item-clip-1')).toHaveAttribute('data-active', 'true');
});

for (const from of [60, 176, 330]) {
  test(`moving from ${from} px to any preview button keeps the clip`, async ({ page }) => {
    const active = page.locator('.clip-row[data-active=true]');
    const row = (await page.locator('#clip-item-clip-0').boundingBox())!;
    const y = row.y + row.height / 2;
    const buttons = page.locator('.qb-body > aside').locator('.qb-takebar button:visible');
    for (const button of await buttons.all()) {
      const box = (await button.boundingBox())!;
      for (const steps of [12, 50]) {
        await page.mouse.move(from, y - 8);
        await page.mouse.move(from, y);
        await expect(active).toHaveId('clip-item-clip-0');
        await page.waitForTimeout(100);
        await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps });
        await expect(active).toHaveId('clip-item-clip-0');
      }
    }
  });
}

test('multi-select body toggles and preview submits the entire selection', async ({ page }) => {
  await page.locator('#clip-item-clip-1 .clip-glyph').click();
  await page.locator('#clip-item-clip-2 .clip-hit').click();
  await page.locator('#clip-item-clip-3 .clip-hit').click();
  await expect(page.locator('[data-selection] .card')).toHaveCount(3);
  await expect(page.locator('[data-selection] small')).toHaveText('Skipped in merge');
  await page.locator('aside footer .qb-go').click();
  await expect
    .poll(async () => (await calls(page, 'paste_clip', 'paste_clips')).map((c) => c.args.ids))
    .toEqual([['clip-1', 'clip-3']]);
});

test('pending search blocks stale preview actions and clearing it retains checked items until explicitly cancelled', async ({
  page,
}) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'search_clips') await new Promise<void>((resolve) => (w.release = resolve));
      return invoke(cmd, args);
    };
  });
  const input = page.getByRole('combobox');
  await input.fill('many');
  await page.waitForFunction(() => !!(window as any).release);
  await expect(page.locator('aside footer button').last()).toBeDisabled();
  await expect(page.locator('aside').getByRole('button', { name: 'Delete' })).toBeDisabled();
  await page.evaluate(() => (window as any).release());
  const grid = page.getByRole('grid');
  await expect(grid).toHaveAttribute('aria-rowcount', '1000');
  await grid.evaluate((el) => (el.scrollTop = 601 * 56));
  await page.locator('#clip-item-clip-602 .clip-glyph').click();
  const lastGlyph = page.locator('#clip-item-clip-603 .clip-glyph');
  await lastGlyph.click();
  const point = await lastGlyph.boundingBox();
  if (!point) throw new Error('Missing selection button');
  await input.fill('');
  await expect(page.locator('.qb-filter-bar')).not.toContainText('selected');
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
  await page.mouse.move(point.x + point.width / 2, point.y + point.height / 2);
  await expect(page.locator('[data-selection] .card')).toHaveCount(2);
  await input.press('Escape');
  await input.press('Enter');
  expect(
    (await calls(page, 'paste_clip', 'paste_clips', 'delete_clip')).map((c) => c.args.id)
  ).toEqual(['clip-0']);
});

test('label draft survives virtualization until cancelled', async ({ page }) => {
  const row = page.locator('#clip-item-clip-0');
  await row.hover();
  await editRowLabel(page, row);
  await row.getByRole('textbox').fill('Draft');
  const grid = page.getByRole('grid');
  await grid.evaluate((el) => (el.scrollTop = 2500));
  await expect(row).toHaveCount(0);
  await grid.evaluate((el) => (el.scrollTop = 0));
  await expect(row.getByRole('textbox')).toHaveValue('Draft');
  await row.getByRole('textbox').press('Escape');
  await expect(page.getByRole('combobox')).toBeFocused();
  expect(await calls(page, 'set_clip_label')).toEqual([]);
});

test('context menu opens the selected link in a narrow preview and restores the list', async ({
  page,
}) => {
  await page.setViewportSize({ width: 560, height: 480 });
  await page.locator('#clip-item-clip-1 .clip-hit').click({ button: 'right' });
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem', { name: 'Open link' })).toBeVisible();
  await page.locator('#action-qr').click();
  await expect(page.locator('aside svg[role=img]')).toBeVisible();
  await page.locator('aside').getByRole('button', { name: 'Back to list' }).click();
  await expect(page.locator('aside')).toHaveCount(0);
  await expect(page.locator('.clip-row[data-active=true]')).toHaveId('clip-item-clip-1');
  await page.keyboard.press('Shift+F10');
  await expect(menu).toBeVisible();
  await page.keyboard.press('End');
  await expect(menu).toHaveAttribute('aria-activedescendant', 'action-delete');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('combobox')).toBeFocused();
  expect(await calls(page, 'paste_clip', 'hide_quickbar')).toEqual([]);
});

test('beta invitations respect rollout and stay dismissed across restarts', async ({ page }) => {
  const invite = (id: string, rollout: number) =>
    page.evaluate(
      ({ id, rollout }) => {
        const announcement = {
          id,
          rollout,
          action: 'viewBeta',
          title: { en: 'Try the beta', 'zh-CN': '试用测试版' },
        };
        (window as any).emitTestEvent('update-status', {
          config: {
            announcements: [announcement],
            features: { phoneLink: true, deviceSync: true },
          },
        });
      },
      { id, rollout }
    );

  const button = page.getByRole('button', { name: 'Try the beta' });
  await page.evaluate(() => localStorage.setItem('announcement-group', '20'));
  await invite('first', 20);
  await expect(button).toHaveCount(0);
  const events = async () =>
    (await calls(page, 'record_usage'))
      .filter(({ args }) => args.id === 'first')
      .map(({ args }) => args.event);
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
  await invite('first', 21);
  await expect(button).toHaveCount(0);
  expect(await events()).toEqual([]);
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  await expect.poll(events).toEqual(['noticeShown']);
  await button.click();
  expect(await calls(page, 'open_url', 'install_update')).toEqual([
    { cmd: 'open_url', args: { url: 'https://github.com/RustyPiano/ClipLeaf/releases' } },
  ]);
  await button.locator('..').getByRole('button', { name: 'Close' }).click();
  await expect(button).toHaveCount(0);
  expect(await events()).toEqual(['noticeShown', 'noticeClicked', 'noticeDismissed']);
  await page.reload();
  await expect(page.getByRole('grid')).toBeVisible();
  await invite('first', 100);
  await expect(button).toHaveCount(0);
  await invite('next', 100);
  await expect(button).toBeVisible();
});

test('release highlights can be dismissed and restart supersedes the available badge', async ({
  page,
}) => {
  await page.evaluate(() => localStorage.setItem('last-run-version', '2.9.0'));
  await page.reload();
  const news = page.getByRole('button', { name: 'What’s new' });
  await news.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Split paste');
  await expect(dialog).not.toContainText('ClipLeaf 2.9.0');
  await expect(dialog).not.toContainText('Set retention period');
  await page.keyboard.press('Escape');
  await expect(news).toHaveCount(0);
  await page.reload();
  await expect(page.getByRole('grid')).toBeVisible();
  await expect(news).toHaveCount(0);
  await page.evaluate(() =>
    (window as any).emitTestEvent('update-status', { latestVersion: '3.0.0', readyToRestart: true })
  );
  await page.getByRole('button', { name: 'Restart to finish update' }).click();
  await expect(page.locator('.settings-sheet h2')).toHaveText('About');
});

async function openNews(page: Page) {
  await page.evaluate(() => localStorage.setItem('last-run-version', '2.8.0'));
  await page.reload();
  await page.getByRole('button', { name: 'What’s new' }).click();
  return page.getByRole('dialog', { name: 'What’s new in ClipLeaf' });
}

test('What’s new opens each feature from the dialog and from About', async ({ page }) => {
  const dialog = await openNews(page);
  const linux = await page.evaluate(() => /linux/i.test(navigator.userAgent));
  const titles = [
    ...(linux ? [] : ['Pocket']),
    'Connect phone',
    'Sync computers',
    linux ? 'Image annotations' : 'Image text and annotations',
    'Split paste',
    'Paste previous item',
  ];
  await expect(dialog.getByRole('heading', { level: 3 })).toHaveText(titles);
  await expect(dialog.locator('li').getByRole('button')).toHaveCount(4);
  await expect(dialog).not.toContainText('history items');
  await dialog.getByRole('button', { name: 'Show QR code' }).click();
  const phone = page.getByRole('dialog', { name: 'Connect phone' });
  await expect(phone.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
  await expect(phone).toContainText('send text, images, and files both ways');
  await page.evaluate(() => (window as any).connectPhone());
  await expect(phone).toHaveCount(0);
  expect(await calls(page, 'send_to_phone')).toEqual([]);
  await expect(page.getByRole('combobox')).toBeFocused();
  await expect(page.getByRole('button', { name: 'What’s new' })).toHaveCount(0);

  const title = page.locator('.settings-sheet h2');
  const about = async () => {
    await page.evaluate(() => (window as any).emitTestEvent('settings-open-tab', 'about'));
    const toggle = page.locator('.settings-sheet').getByRole('button', { name: 'What’s new' });
    await toggle.click();
    const panel = page.locator('#' + (await toggle.getAttribute('aria-controls')));
    await panel.evaluate((node) =>
      Promise.all(node.getAnimations().map((animation) => animation.finished))
    );
    await expect(panel.locator('li h3').first()).toBeVisible();
  };
  await about();
  await expect(page.locator('.settings-sheet li h3')).toHaveText(titles);
  await page.getByRole('button', { name: 'Set up sync' }).click();
  await expect(title).toHaveText('Devices');
  await about();
  await page.getByRole('button', { name: 'Set shortcut' }).click();
  await expect(title).toHaveText('Shortcuts');
  await expect(page.locator('#previousShortcut-record')).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Escape');
  await about();
  await page.getByRole('button', { name: 'View images' }).click();
  await expect(title).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Images', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.locator('#clipboard-results')).toHaveAttribute('aria-rowcount', '2');
});

test('What’s new raises a low history limit and reports a failed save', async ({ page }) => {
  const dialog = await openNews(page);
  await page.evaluate(() =>
    (window as any).__TAURI_INTERNALS__.invoke('update_settings', {
      settings: { maxHistoryItems: 500 },
    })
  );
  await expect(dialog).toContainText('ClipLeaf keeps up to 500 history items');
  await page.evaluate(() => ((window as any).failSettings = true));
  const raise = dialog.getByRole('button', { name: 'Change to 5000' });
  await raise.click();
  await expect(dialog.getByRole('alert')).toHaveText('Failed to save');
  await expect(dialog).toContainText('ClipLeaf keeps up to 500 history items');
  await expect(dialog.getByRole('status')).toHaveCount(0);
  await page.evaluate(() => ((window as any).failSettings = false));
  await raise.click();
  await expect(dialog.getByRole('status')).toHaveText('Changed to 5000');
  await expect(dialog).toContainText('ClipLeaf keeps up to 5000 history items');
  await expect(dialog.getByRole('alert')).toHaveCount(0);
  await expect(raise).toHaveCount(0);
  expect((await calls(page, 'update_settings')).slice(1).map((call) => call.args)).toEqual([
    { settings: { maxHistoryItems: 5000 } },
    { settings: { maxHistoryItems: 5000 } },
  ]);
});

test('tips count only sustained views and stop after three views', async ({ page }) => {
  const now = Date.now();
  await page.clock.install({ time: now });
  await page.clock.pauseAt(now + 1000);
  const show = async () => {
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await page.getByRole('combobox').press('Shift+ArrowDown');
    await page.clock.runFor(750);
  };
  const hide = () => page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
  const tip = page.locator('.qb-hints').getByRole('button', { name: 'Got it' });
  await hide();
  await show();
  await expect(tip).toBeVisible();
  await hide();
  await page.clock.runFor(2500);
  expect(await page.evaluate(() => localStorage.getItem('learned-sequence'))).toBeNull();
  for (let i = 0; i < 3; i++) {
    await show();
    await expect(tip).toBeVisible();
    await page.clock.runFor(2200);
    await hide();
  }
  await show();
  await expect(tip).toHaveCount(0);
});

test('recording can resume in place and preview privacy follows the shortcut', async ({ page }) => {
  const before = await calls(page, 'get_settings');
  await page.keyboard.press('Control+Shift+P');
  await page.getByRole('button', { name: 'Resume recording' }).click();
  await expect(page.getByText('Recording paused')).toHaveCount(0);
  expect((await calls(page, 'set_capture_paused')).map((c) => c.args.paused)).toEqual([
    true,
    false,
  ]);
  expect(await calls(page, 'get_settings')).toHaveLength(before.length + 2);
  await page.keyboard.press('Control+Shift+I');
  await expect(page.locator('aside')).toHaveCount(0);
  await page.keyboard.press('Control+Shift+I');
  await expect(page.locator('aside')).toBeVisible();
});

test('unavailable files cannot be pasted but their individual paths remain copyable', async ({
  page,
}) => {
  await page.evaluate(() => {
    (window as any).missingFiles = [0];
  });
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  const preview = page.locator('aside');
  await expect(preview.getByText('File unavailable')).toBeVisible();
  await expect(preview.locator('footer button').last()).toBeDisabled();
  await page.getByRole('combobox').press('Enter');
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await preview.getByRole('button', { name: 'Copy path' }).first().click();
  expect((await calls(page, 'copy_plain_text'))[0].args.text).toMatch(/report\.pdf$/);
});

test('filter waits for Enter, and Escape clears a filter with a single history load', async ({
  page,
}) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'get_recent_clips' && args?.filter === 'files')
        await new Promise<void>((resolve) => (w.release = resolve));
      return invoke(cmd, args);
    };
  });
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  await page.waitForFunction(() => !!(window as any).release);
  await page.getByRole('combobox').press('Enter');
  expect(await calls(page, 'paste_clip')).toHaveLength(0);
  await page.evaluate(() => (window as any).release());
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe('clip-4');
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(1);
  const before = await calls(page, 'get_recent_clips', 'get_pinned_clips');
  await page.keyboard.press('Escape');
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
  const after = await calls(page, 'get_recent_clips', 'get_pinned_clips');
  expect(after.slice(before.length).map((call) => call.cmd)).toEqual(['get_recent_clips']);
});

test('clearing a search waits for history under the current filter before pasting', async ({
  page,
}) => {
  const input = page.getByRole('combobox');
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(1);
  await input.fill('many');
  await expect.poll(async () => (await calls(page, 'search_clips')).length).toBe(1);
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'get_recent_clips') await new Promise<void>((resolve) => (w.release = resolve));
      return invoke(cmd, args);
    };
  });
  await input.fill('');
  await page.waitForFunction(() => !!(window as any).release);
  await input.press('Enter');
  expect(await calls(page, 'paste_clip')).toHaveLength(0);
  await page.evaluate(() => (window as any).release());
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).map((c) => c.args.id))
    .toEqual(['clip-0']);
});

test('label save stays pending across a virtual row remount without stealing focus', async ({
  page,
}) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      if (cmd === 'set_clip_label') await new Promise<void>((resolve) => (w.release = resolve));
      return invoke(cmd, args);
    };
  });
  const row = page.locator('#clip-item-clip-0');
  await row.hover();
  await editRowLabel(page, row);
  await row.getByRole('textbox').fill('Label A');
  await row.getByRole('textbox').press('Enter');
  await page.waitForFunction(() => !!(window as any).release);
  const grid = page.getByRole('grid');
  await grid.evaluate((el) => (el.scrollTop = 2500));
  await expect(row).toHaveCount(0);
  await grid.evaluate((el) => (el.scrollTop = 0));
  await expect(row.getByRole('textbox')).toBeDisabled();
  const history = page.getByRole('button', { name: 'All', exact: true });
  await history.focus();
  await page.evaluate(() => (window as any).release());
  await expect(row).toContainText('Label A');
  await expect(history).toBeFocused();
});

test('narrow context menu reveals and focuses the label editor', async ({ page }) => {
  await page.setViewportSize({ width: 560, height: 480 });
  await page.getByRole('button', { name: 'Toggle preview' }).click();
  await page.keyboard.press('Shift+F10');
  await page.getByRole('menuitem', { name: 'Edit label' }).click();
  await expect(page.locator('aside')).toHaveCount(0);
  await expect(page.getByRole('textbox', { name: 'Edit label' })).toBeFocused();
});

test('preview and menu share a file check and reflect a restored file', async ({ page }) => {
  await page.evaluate(() => {
    (window as any).missingFiles = [0];
  });
  await page.locator('#clip-item-clip-4 .clip-hit').click({ button: 'right' });
  await expect(page.getByText('File unavailable')).toBeVisible();
  await expect(page.getByRole('menuitem').first()).toBeDisabled();
  expect(await calls(page, 'file_info')).toHaveLength(1);
  await page.keyboard.press('Escape');
  await page.evaluate(() => {
    (window as any).missingFiles = [];
  });
  await page.keyboard.press('Shift+F10');
  await expect(page.getByRole('menuitem').first()).toBeEnabled();
  await expect(page.getByText('File unavailable')).toHaveCount(0);
  await expect(page.locator('aside footer button').last()).toBeEnabled();
});

test('closing the preview does not dismiss a newly opened context menu', async ({ page }) => {
  await page.getByRole('button', { name: 'Toggle preview' }).click();
  await page.locator('#clip-item-clip-3 .clip-hit').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Edit content' }).click();
  await expect(page.locator('aside textarea')).toBeFocused();
});

test('backend key events move selection, take the item and close QuickBar', async ({ page }) => {
  const input = page.getByRole('combobox');
  await expect(page.locator('#clip-item-clip-0')).toHaveAttribute('data-active', 'true');
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-key', { key: 'ArrowDown' }));
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-1');
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-key', { key: 'ArrowUp' }));
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-0');
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-key', { key: 'ArrowDown' }));
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-key', { key: 'Enter' }));
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([{ cmd: 'paste_clip', args: { id: 'clip-1', mode: 'paste', plain: false } }]);
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  await expect(page.getByRole('row').first()).toBeVisible();
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-key', { key: 'Escape' }));
  await expect.poll(() => calls(page, 'hide_quickbar')).toHaveLength(1);
});

test('holding the shortcut cycles without taking the initial item and releases exactly once', async ({
  page,
}) => {
  const signal = (phase: string, id: number) =>
    page.evaluate(
      ([phase, id]) => (window as any).emitTestEvent('quickbar-hold', [phase, id]),
      [phase, id]
    );
  await signal('start', 1);
  await signal('release', 1);
  expect(await calls(page, 'paste_clip')).toEqual([]);
  await signal('start', 2);
  await signal('next', 2);
  await expect(page.locator('aside .qb-go')).toContainText('Release to paste');
  await signal('release', 1);
  await signal('release', 2);
  await signal('release', 2);
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).map((c) => c.args.id))
    .toEqual(['clip-1']);
});

test('manual input cancels taking an item on modifier release', async ({ page }) => {
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-hold', ['start', 42]));
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('aside .qb-go')).toContainText('Release to paste');
  await page.keyboard.press('a');
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-hold', ['release', 42]));
  await expect(page.getByRole('combobox')).toHaveValue('a');
  expect(await calls(page, 'paste_clip')).toHaveLength(0);
});

test('holding a dragged card at the edge scrolls through the whole selection', async ({ page }) => {
  for (let i = 0; i < 9; i++) await page.keyboard.press('Shift+ArrowDown');
  const cards = page.locator('[data-selection] .cards');
  const box = (await cards.boundingBox())!;
  await page.mouse.move(box.x + 32, box.y + 15);
  await page.mouse.down();
  await page.mouse.move(box.x + 32, box.y + box.height - 2, { steps: 5 });
  await expect(cards.locator('.card').last()).toContainText('Keep common actions');
  await expect
    .poll(() => cards.evaluate((el) => el.scrollHeight - el.clientHeight - el.scrollTop))
    .toBeLessThan(1);
  await expect(cards.locator('.card').last()).toContainText('Keep common actions');
  await page.mouse.up();
  await expect(cards.locator('.lift')).toHaveCount(0);
  await expect(cards.locator('.card').last()).toBeInViewport();
});

test('selection cards set the order and separator for the preview and the paste', async ({
  page,
}) => {
  await page.keyboard.press('Shift+ArrowDown');
  await page.keyboard.press('Shift+ArrowDown');
  await page.keyboard.press('Shift+ArrowDown');
  const panel = page.locator('[data-selection]');
  const cards = panel.locator('.card');
  await expect(cards).toHaveCount(4);
  const start = await cards.first().locator('.grip').boundingBox();
  const end = await cards.last().boundingBox();
  await page.mouse.move(start!.x + 15, start!.y + 14);
  await page.mouse.down();
  await page.mouse.move(start!.x + 15, end!.y + 14, { steps: 12 });
  await page.mouse.up();
  await expect(cards.last()).toContainText('Keep common actions');
  await panel.getByRole('button', { name: 'Comma', exact: true }).click();
  await expect(panel.locator('[aria-busy]')).toContainText('guidelines/, { "theme"');
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clips')).map((c) => c.args))
    .toEqual([{ ids: ['clip-1', 'clip-3', 'clip-0'], mode: 'paste', separator: ', ' }]);
});

test('arrow keys stop at the boundary, page keys move eight and space adds to the selection', async ({
  page,
}) => {
  const input = page.locator('#quickbar-search');
  await input.press('ArrowUp');
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-0');
  await input.press('PageDown');
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-8');
  await input.press('ArrowUp');
  await input.press('ArrowUp');
  await input.press('Shift+ArrowUp');
  await input.press('ArrowUp');
  await input.press('Space');
  await expect(input).toHaveValue('');
  await expect(page.locator('[data-selection] .card')).toHaveCount(3);
  await input.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clips'))[0]?.args.ids)
    .toEqual(['clip-6', 'clip-5']);
});

test('the current row takes only highlighted text', async ({ page }) => {
  await page.locator('aside [data-part="0"]').click();
  await page.locator('#clip-item-clip-0 .clip-hit').click();
  await expect
    .poll(() => calls(page, 'paste_clip', 'use_draft'))
    .toEqual([
      {
        cmd: 'use_draft',
        args: { text: 'Keep common actions close to the content.', mode: 'paste' },
      },
    ]);
});

test('keyboard undo restores the deleted item once', async ({ page }) => {
  await page.clock.install();
  await page.keyboard.press('Control+Backspace');
  await expect(page.locator('#clip-item-clip-0')).toHaveCount(0);
  await page.clock.fastForward(7000);
  await page.keyboard.press('Meta+z');
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
  await page.keyboard.press('Control+z');
  expect(await calls(page, 'undo_delete_clip')).toHaveLength(1);
});

test('holding Ctrl while pressing Enter uses the normal paste action exactly once', async ({
  page,
}) => {
  const signal = (phase: string) =>
    page.evaluate((value) => (window as any).emitTestEvent('quickbar-hold', [value, 82]), phase);
  await signal('start');
  await page.keyboard.press('Control+ArrowDown');
  await page.keyboard.press('Control+Enter');
  await signal('release');
  await expect
    .poll(() => calls(page, 'paste_clip'))
    .toEqual([{ cmd: 'paste_clip', args: { id: 'clip-1', mode: 'paste', plain: false } }]);
});

test('hidden preview pastes file bundles as files with a single Enter', async ({ page }) => {
  for (const id of [4, 7]) await page.locator('#clip-item-clip-' + id + ' .clip-glyph').click();
  await page.keyboard.press('Control+Shift+i');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => calls(page, 'paste_clips', 'preview_clip_text'))
    .toEqual([
      {
        cmd: 'paste_clips',
        args: { ids: ['clip-4', 'clip-7'], mode: 'paste', bundleFiles: true },
      },
    ]);
});

test('blank areas keep the search focused so input methods receive the first key', async ({
  page,
}) => {
  const search = page.locator('#quickbar-search');
  for (const area of ['.qb-header', '.qb-filter-bar', '.preview-body']) {
    await search.focus();
    const box = (await page.locator(area).first().boundingBox())!;
    await page.mouse.click(
      box.x + box.width / 2,
      box.y + (area === '.preview-body' ? box.height - 4 : 2)
    );
    await expect(search).toBeFocused();
  }
});

test('selection buttons, busy rows and removed editors leave the search focused', async ({
  page,
}) => {
  const search = page.locator('#quickbar-search');
  const selection = page.locator('[data-selection]');
  await search.press('Shift+ArrowDown');
  await expect(selection).toContainText('2 selected');
  await selection.getByRole('button', { name: 'Remove', exact: true }).first().click();
  await expect(selection).toContainText('1 selected');
  await expect(search).toBeFocused();
  await selection.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(selection).toHaveCount(0);
  await expect(search).toBeFocused();

  const row = page.locator('#clip-item-clip-3');
  await row.locator('.clip-hit').evaluate((button: HTMLButtonElement) => (button.disabled = true));
  await row.locator('.clip-hit').click({ force: true });
  await expect(search).toBeFocused();

  await search.press('ControlOrMeta+e');
  const editor = page.getByRole('textbox', { name: 'Edit content' });
  await expect(editor).toBeFocused();
  const edited = await page.locator('.clip-row[data-active=true]').getAttribute('id');
  await page.evaluate((id) => (window as any).trim(id), edited!.replace('clip-item-', ''));
  await expect(editor).toHaveCount(0);
  await expect(search).toBeFocused();

  await page.setViewportSize({ width: 510, height: 480 });
  await page.keyboard.type('entry 800');
  await expect(page.locator('#clip-item-clip-800')).toBeVisible();
  await page.getByRole('button', { name: 'Toggle preview' }).click();
  await expect(search).not.toBeFocused();
  await page.evaluate(() => (window as any).trim('clip-800'));
  await expect(page.locator('aside')).toHaveCount(0);
  await expect(search).toBeFocused();
});

test('merged text starts at the first character', async ({ page }) => {
  await page.locator('#quickbar-search').press('Shift+ArrowDown');
  const text = page.locator('[data-selection] .select-text');
  await expect(text).toContainText('Keep common actions');
  expect(await text.evaluate((element) => element.textContent)).toMatch(/^Keep common actions/);
});

test('moving through a menu while it opens or closes keeps the window in place', async ({
  page,
}) => {
  await page.clock.install();
  await page.setViewportSize({ width: 510, height: 480 });
  const panel = page.locator('.quickbar-panel');
  await page.evaluate(() => {
    const element = document.querySelector('.quickbar-panel')!;
    (window as any).shift = 0;
    element.addEventListener('scroll', () => {
      (window as any).shift = Math.max((window as any).shift, element.scrollLeft);
    });
  });
  await page.keyboard.press('ControlOrMeta+k');
  for (let i = 0; i < 6; i++) await page.keyboard.press('ArrowDown');
  await expect(page.locator('[data-actions-menu] [data-active=true]')).toBeInViewport();
  expect(await page.evaluate(() => (window as any).shift)).toBe(0);
  expect(await panel.evaluate((element) => element.scrollLeft)).toBe(0);

  const entry = (await page.locator('#action-copy').boundingBox())!;
  await page.mouse.move(entry.x + 40, entry.y + 10);
  await page.mouse.move(entry.x + 60, entry.y + 12);
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
  await expect(page.locator('[data-actions-menu]')).toHaveCount(0);
  await page.clock.runFor(200);
  expect(await page.evaluate(() => (window as any).shift)).toBe(0);
  expect(await panel.evaluate((element) => element.scrollLeft)).toBe(0);
});

test('arrow keys pressed before results arrive move the item that Enter takes', async ({
  page,
}) => {
  const search = page.locator('#quickbar-search');
  const pasted = async () => (await calls(page, 'paste_clip')).map((call) => call.args.id);
  const first = await hold(page, 'search_clips');
  await search.fill('many');
  await first.waiting();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  expect(await pasted()).toEqual([]);
  await first.release();
  await expect.poll(pasted).toEqual(['clip-2']);

  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  await expect(search).toBeFocused();
  await expect(page.locator('#clipboard-results')).toHaveAttribute('aria-busy', 'false');
  await search.fill('');
  const second = await hold(page, 'search_clips');
  await search.fill('many');
  await second.waiting();
  await page.keyboard.press('Enter');
  await page.keyboard.press('ArrowDown');
  expect(await pasted()).toEqual(['clip-2']);
  await second.release();
  await expect.poll(pasted).toEqual(['clip-2', 'clip-0']);
});

test('a single selection names the item that Enter takes after it leaves the list', async ({
  page,
}) => {
  await page.setViewportSize({ width: 510, height: 480 });
  const summary = page.locator('[data-selected-summary]');
  await page.locator('#clip-item-clip-5 .clip-glyph').click();
  await expect(summary).toHaveText('周会纪要：确认搜索体验、鼠标操作与发布验收。');
  await page.keyboard.type('entry 800');
  await expect(page.locator('#clip-item-clip-800')).toBeVisible();
  await expect(page.locator('#clip-item-clip-5')).toHaveCount(0);
  await expect(summary).toHaveText('周会纪要：确认搜索体验、鼠标操作与发布验收。');
  await page.keyboard.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).map((call) => call.args.id))
    .toEqual(['clip-5']);
});
