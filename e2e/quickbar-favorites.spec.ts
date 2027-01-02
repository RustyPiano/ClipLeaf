import { test, expect } from '@playwright/test';
import { calls } from './tauri-mock';
import {
  useQuickbarMock,
  hideWithoutAnimation,
  expectListOnReopen,
  pressCenter,
  openFavorites,
  waitForRows,
  dragFavorite,
} from './quickbar-fixture';

useQuickbarMock();

test('switching to history puts the new favorite draft away until returning', async ({ page }) => {
  await openFavorites(page);
  await page.getByRole('button', { name: 'New', exact: true }).click();
  const draft = page.getByPlaceholder('Type reusable text, snippet, or prompt...');
  await draft.fill('Unfinished draft');
  const favorites = page.getByRole('button', { name: /^Favorites/ }).first();
  await favorites.click();
  await expect(draft).toHaveCount(0);
  await favorites.click();
  await expect(draft).toHaveValue('Unfinished draft');
  await expect(draft).toBeFocused();
  expect(await calls(page, 'create_pinned_clip')).toEqual([]);
});

test('undo restores a discarded favorite and focuses its text', async ({ page }) => {
  await openFavorites(page);
  const create = page.getByRole('button', { name: 'New', exact: true });
  const label = page.getByPlaceholder('Label (optional)');
  const draft = page.getByPlaceholder('Type reusable text, snippet, or prompt...');
  const undo = page
    .locator('.qb-toast-pill')
    .filter({ hasText: 'Favorite draft discarded' })
    .getByRole('button', { name: 'Undo', exact: true });
  await create.click();
  await draft.press('Escape');
  await expect(draft).toHaveCount(0);
  await expect(undo).toHaveCount(0);
  await create.click();
  await label.fill('Meeting');
  await draft.fill('First line\nSecond line');
  const cancel = page.locator('form').getByRole('button', { name: 'Cancel' });
  for (const close of [
    () => draft.press('Escape'),
    () => cancel.last().click(),
    () => cancel.first().click(),
    () => page.getByRole('combobox').press('Escape'),
  ]) {
    await close();
    await expect(draft).toHaveCount(0);
    await undo.click();
    await expect(label).toHaveValue('Meeting');
    await expect(draft).toHaveValue('First line\nSecond line');
    await expect(draft).toBeFocused();
  }
  expect(await calls(page, 'create_pinned_clip')).toEqual([]);
});

test('hiding QuickBar cancels a reorder without animation frames', async ({ page }) => {
  await openFavorites(page);
  await dragFavorite(page, 1, 3);
  await hideWithoutAnimation(page);
  await page.mouse.up();
  await expectListOnReopen(page);
  expect(await calls(page, 'move_pinned')).toHaveLength(0);
});

for (const method of ['keyboard', 'drag']) {
  test('tied favorites keep backend order after ' + method + ' and reload', async ({ page }) => {
    await page.evaluate(() => (window as any).tieFavorites());
    await openFavorites(page, ['clip-1', 'clip-2']);
    const rows = page.getByRole('row');
    await expect(rows.first()).toHaveId('clip-item-clip-1');
    if (method === 'keyboard') {
      await rows.last().hover();
      await expect(rows.last()).toHaveAttribute('aria-selected', 'true');
      await page.keyboard.press('Meta+Shift+ArrowUp');
    } else {
      await dragFavorite(page, 2, 1);
      await page.mouse.up();
    }
    await expect(rows.first()).toHaveId('clip-item-clip-2');
    await page.evaluate(async () => {
      const path = '/clipboard.js';
      const { clipboardStore } = await import(path);
      await clipboardStore.loadHistory();
    });
    await expect(rows.first()).toHaveId('clip-item-clip-2');
  });
}

test('favorites move to first and last without pasting and screenshots cover dragging', async ({
  page,
}, info) => {
  await openFavorites(page);
  const rows = page.getByRole('row');
  await dragFavorite(page, 3, 1);
  await page.screenshot({
    animations: 'disabled',
    path: info.outputPath('quickbar-favorites-drag.png'),
  });
  await page.mouse.up();
  await expect(rows.first()).toHaveId('clip-item-clip-3');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  await expect(rows.first()).toHaveAttribute('data-pinned', 'true');
  await expect(rows.first().locator('[data-pin-badge]')).toHaveCount(0);
  await page.evaluate(() =>
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }))
  );
  await expect(page.locator('html')).toHaveClass(/dark/);
  await dragFavorite(page, 3, 2);
  const dragged = page.locator('.clip-row.reordering');
  await expect(dragged).toHaveCSS('border-top-width', '0px');
  await expect(dragged).not.toHaveCSS('box-shadow', 'none');
  await expect(dragged.locator('.clip-hit')).toHaveCSS('outline-style', 'none');
  await page.screenshot({
    animations: 'disabled',
    path: info.outputPath('quickbar-favorites-drag-dark.png'),
  });
  await page.mouse.up();
  await expect(rows.last()).toHaveId('clip-item-clip-3');
  await expect(rows.last()).toHaveAttribute('aria-selected', 'true');
  expect(await calls(page, 'move_pinned')).toEqual([
    { cmd: 'move_pinned', args: { id: 'clip-3', after: null } },
    { cmd: 'move_pinned', args: { id: 'clip-3', after: 'clip-2' } },
  ]);
  expect(await calls(page, 'paste_clip', 'drag_clips')).toEqual([]);
  await page.keyboard.press('Control+Shift+i');
  await expect(rows.last().locator('.row-actions')).toBeVisible();
  await expect(rows.last().getByRole('button', { name: /^(Unf|F)avorite$/ })).toHaveCount(0);
});

test('Escape cancels favorite dragging and a rejected move restores the order', async ({
  page,
}) => {
  await openFavorites(page);
  await dragFavorite(page, 1, 3);
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await expect(page.locator('.reordering')).toHaveCount(0);
  await expect(page.getByRole('row').first()).toHaveId('clip-item-clip-1');
  expect(await calls(page, 'move_pinned', 'hide_quickbar', 'paste_clip')).toEqual([]);
  await page.evaluate(() => ((window as any).failMove = true));
  await dragFavorite(page, 1, 2);
  await page.mouse.up();
  await expect(page.getByText('Operation failed')).toBeVisible();
  await expect(page.getByRole('row').first()).toHaveId('clip-item-clip-1');
});

test('dragging near the bottom scrolls past virtual rows and leaving the window starts a file drag', async ({
  page,
}) => {
  await openFavorites(
    page,
    Array.from({ length: 40 }, (_, i) => 'clip-' + i)
  );
  const list = page.locator('#clipboard-results');
  const bounds = (await list.boundingBox())!;
  await page.clock.install();
  const { x } = await pressCenter(page, page.locator('#clip-item-clip-0 .clip-hit'));
  await page.mouse.move(x, bounds.y + bounds.height - 2, { steps: 4 });
  await page.clock.runFor(1200);
  expect(await list.evaluate((node) => node.scrollTop)).toBeGreaterThan(600);
  await expect(page.locator('#clip-item-clip-0.reordering')).toBeInViewport();
  await page.mouse.move(-10, bounds.y + 20);
  await expect.poll(async () => (await calls(page, 'drag_clips'))[0]?.args.sourceId).toBe('clip-0');
  await page.mouse.up();
  expect(await calls(page, 'move_pinned', 'paste_clip')).toEqual([]);
});

test('filtered favorites drag out and only unfiltered favorites support keyboard reordering', async ({
  page,
}) => {
  await openFavorites(page);
  await page.getByRole('button', { name: 'Text', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(2);
  await waitForRows(page);
  const row = page.locator('#clip-item-clip-3');
  const { x, y } = await pressCenter(page, row.locator('.clip-hit'));
  await page.mouse.move(x, y - 60);
  await page.mouse.up();
  await expect.poll(() => calls(page, 'drag_clips')).toHaveLength(1);
  await page.getByRole('combobox').press('Control+Shift+ArrowUp');
  expect(await calls(page, 'reorder_pinned', 'move_pinned')).toHaveLength(0);
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(3);
  await waitForRows(page);
  await row.hover();
  await expect(row).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Meta+Shift+ArrowUp');
  await expect(row).toHaveAttribute('aria-rowindex', '2');
  await page.keyboard.press('Meta+Shift+ArrowDown');
  await expect(row).toHaveAttribute('aria-rowindex', '3');
  expect(await calls(page, 'reorder_pinned')).toEqual([
    { cmd: 'reorder_pinned', args: { id: 'clip-3', direction: 'up' } },
    { cmd: 'reorder_pinned', args: { id: 'clip-3', direction: 'down' } },
  ]);
});

test('reorder discovery requires two favorites and stops after dismissal', async ({ page }) => {
  await page.evaluate(() => {
    for (const key of ['favorite', 'menu', 'drag']) localStorage.setItem('learned-' + key, '3');
  });
  await openFavorites(page, ['clip-1']);
  const hint = page.locator('.qb-hints');
  const text = 'Drag favorites up or down to reorder them';
  await page.clock.install();
  await page.clock.fastForward(1000);
  await expect(hint).toHaveCount(0);
  await page.evaluate(async () => {
    const path = '/clipboard.js';
    const { clipboardStore } = await import(path);
    await clipboardStore.togglePin('clip-3');
  });
  await expect(page.getByRole('row')).toHaveCount(2);
  await page.clock.fastForward(1000);
  await expect(hint).toContainText(text);
  await expect(async () => {
    const toast = (await page.locator('.qb-toast-pill').last().boundingBox())!;
    expect(toast.y + toast.height).toBeLessThanOrEqual((await hint.boundingBox())!.y);
  }).toPass();
  await hint.getByRole('button', { name: 'Got it' }).click();
  expect(await page.evaluate(() => localStorage.getItem('learned-reorder'))).toBe('3');
});

test('a nonmatching capture removes an evicted link from the filtered view', async ({ page }) => {
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(1);
  await page.evaluate(async () => {
    const path = '/clipboard.js';
    const { clipboardStore } = await import(path);
    const link = clipboardStore.recentItems[0];
    const w = window as any;
    w.emitTestEvent('history-trimmed', [link.id]);
    w.emitTestEvent('clipboard-changed', {
      ...link,
      id: 'new',
      content: 'text',
      isLink: false,
    });
  });
  await expect(page.getByRole('row')).toHaveCount(0);
});

test('keyboard reordering animates changed rows for 200 ms and honors reduced motion', async ({
  page,
}) => {
  await openFavorites(page);
  await page.evaluate(() => {
    const w = window as any;
    w.moves = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (...args) {
      const result = animate.apply(this, args);
      if (this.matches('.clip-row')) w.moves.push(result.effect?.getTiming().duration);
      return result;
    };
  });
  const input = page.getByRole('combobox');
  await input.press('Control+Shift+ArrowDown');
  await expect.poll(() => page.evaluate(() => (window as any).moves)).toContain(200);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.evaluate(() => ((window as any).moves = []));
  await input.press('Control+Shift+ArrowUp');
  await expect(page.getByRole('row').first()).toHaveAttribute('id', 'clip-item-clip-1');
  expect(await page.evaluate(() => (window as any).moves)).toEqual([]);
});

test('All returns from favorites to history', async ({ page }) => {
  await openFavorites(page);
  const favorites = page.getByRole('button', { name: /^Favorites/ }).first();
  await page.getByRole('button', { name: 'Images', exact: true }).click();
  await expect(favorites).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await expect(favorites).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await expect(favorites).toHaveAttribute('aria-pressed', 'false');
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
});
