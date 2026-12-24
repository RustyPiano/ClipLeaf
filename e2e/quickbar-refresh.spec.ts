import { test, expect, type Page } from '@playwright/test';
import { calls } from './tauri-mock';
import {
  useQuickbarMock,
  editRowLabel,
  showTemplate,
  showInHistory,
  keepQuickBarOpen,
  openFavorites,
} from './quickbar-fixture';

useQuickbarMock();
test.use({ userAgent: 'Macintosh' });

test('label undo works outside the loaded page and respects later edits', async ({ page }) => {
  const search = page.locator('#quickbar-search');
  const row = page.locator('#clip-item-clip-800');
  const undo = page.getByRole('button', { name: 'Undo', exact: true });
  for (const changed of [false, true]) {
    await search.fill('entry 800');
    await editRowLabel(page, row);
    await row.locator('input').fill('Special');
    await row.locator('input').press('Enter');
    await expect(row).toContainText('Special');
    await search.fill('');
    await expect(row).toHaveCount(0);
    if (changed)
      await page.evaluate(() =>
        (window as any).__TAURI_INTERNALS__.invoke('set_clip_label', {
          id: 'clip-800',
          label: 'Later',
        })
      );
    await undo.click();
    if (changed) await expect(page.getByText(/Label changed/)).toBeVisible();
    await search.fill('entry 800');
    await expect(row).toBeVisible();
    await expect(row).not.toContainText('Special');
    if (changed) await expect(row).toContainText('Later');
  }
});

for (const switchRow of [false, true]) {
  test(
    'pending path copy ' + (switchRow ? 'stops on selection change' : 'uses the displayed path'),
    async ({ page }) => {
      const gate = await hold(page, 'get_clip');
      await page.locator('#clip-item-clip-4 .clip-hit').hover();
      await gate.waiting();
      await page.locator('aside button[aria-label="Copy path"]').first().click();
      if (switchRow) {
        await page.locator('#clip-item-clip-1 .clip-hit').hover();
        await expect(page.locator('#clip-item-clip-1')).toHaveAttribute('data-active', 'true');
      }
      await gate.release();
      await expect
        .poll(() => calls(page, 'copy_plain_text'))
        .toEqual(switchRow ? [] : [{ cmd: 'copy_plain_text', args: { text: '/tmp/report.pdf' } }]);
    }
  );
}

test('recopy undo removes the merged row from copy history', async ({ page }) => {
  await keepQuickBarOpen(page);
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await expect(page.getByRole('row')).toHaveCount(1);
  await showInHistory(page);
  await page.keyboard.press('Home');
  await page.keyboard.press('Meta+Backspace');
  await expect(page.locator('#clip-item-clip-0')).toHaveCount(0);
  await page.evaluate(() => (window as any).recopyDeleted());
  await expect(page.locator('#clip-item-recopy')).toBeVisible();
  await page.keyboard.press('Meta+z');
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
  await expect(page.locator('#clip-item-recopy')).toHaveCount(0);
});

test('rapid favorite moves undo one step at a time and ignore both edges', async ({ page }) => {
  await openFavorites(page);
  const row = page.locator('#clip-item-clip-1');
  const gate = await hold(page, 'get_recent_clips');
  await page.keyboard.press('Meta+Shift+ArrowDown');
  await gate.waiting();
  await page.keyboard.press('Meta+Shift+ArrowDown');
  await gate.release();
  await expect(row).toHaveAttribute('aria-rowindex', '3');
  await page.keyboard.press('Meta+Shift+ArrowDown');
  await page.keyboard.press('Meta+z');
  await expect(row).toHaveAttribute('aria-rowindex', '2');
  await page.keyboard.press('Meta+z');
  await expect(row).toHaveAttribute('aria-rowindex', '1');
  await page.keyboard.press('Meta+Shift+ArrowUp');
  expect(await calls(page, 'reorder_pinned')).toHaveLength(2);
  await expect(page.getByText('Favorites reordered')).toHaveCount(0);
});

test('undo pressed during a favorite move applies to the last queued step', async ({ page }) => {
  await openFavorites(page);
  const gate = await hold(page, 'get_recent_clips');
  await page.keyboard.press('Meta+Shift+ArrowDown');
  await gate.waiting();
  await page.keyboard.press('Meta+Shift+ArrowDown');
  await page.keyboard.press('Meta+z');
  await gate.release();
  await expect.poll(async () => (await calls(page, 'move_pinned'))[0]?.args.after).toBe('clip-2');
  await expect(page.locator('#clip-item-clip-1')).toHaveAttribute('aria-rowindex', '2');
});

test('last loaded row returns on undo at the bottom', async ({ page }) => {
  for (let limit = 200; limit <= 1100; limit += 100) {
    await page.keyboard.press('End');
    await expect(page.getByRole('grid')).toHaveAttribute(
      'aria-rowcount',
      String(Math.min(limit, 1001))
    );
  }
  await page.keyboard.press('End');
  const row = page.locator('#clip-item-clip-1000');
  await expect(row).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Meta+Backspace');
  await expect(row).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-999')).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Meta+z');
  await expect(page.locator('.qb-count')).toHaveText('1001 items');
  expect(
    (await calls(page, 'get_recent_clips')).filter((call) => !call.args.beforeId).at(-1)?.args.limit
  ).toBe(1001);
  await expect(page.getByRole('grid')).toHaveAttribute('aria-rowcount', '1001');
  await page.keyboard.press('End');
  await expect(row).toHaveAttribute('aria-selected', 'true');
});

test('capped search refills the last match after deletion', async ({ page }) => {
  await page.getByRole('combobox').fill('many');
  await expect(page.locator('.qb-count')).toHaveText('1000+ items');
  const gate = await hold(page, 'search_clips');
  await page.locator('aside button[aria-label="Delete"]').click();
  await gate.waiting();
  await expect(page.locator('.qb-count')).toHaveText('1000+ items');
  await expect(page.locator('#clip-item-clip-0')).toBeVisible();
  await gate.release();
  await expect(page.locator('.qb-count')).toHaveText('1000 items');
  await page.getByRole('grid').evaluate((node) => (node.scrollTop = node.scrollHeight));
  await expect(page.locator('#clip-item-clip-1000')).toBeVisible();
});

test('relevance search omits day headings but keeps row times', async ({ page }) => {
  await page.evaluate(async () => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    (window as any).capture({
      ...clipboardStore.recentItems[0],
      id: 'old',
      timestamp: Date.now() / 1000 - 86400,
    });
  });
  await expect(page.locator('.qb-count')).toHaveText('1002 items');
  await page.getByRole('combobox').fill('many');
  await expect(page.getByRole('grid')).toHaveAttribute('aria-rowcount', '1000');
  await expect(page.locator('#clip-item-old')).toBeVisible();
  await expect(page.locator('.day')).toHaveCount(0);
  await expect(page.locator('#clip-item-clip-0')).toContainText(/Just now/i);
});

async function hold(page: Page, command: string) {
  await page.evaluate((command) => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      const result = await invoke(cmd, args);
      if (cmd === command && !w.resumeRead)
        await new Promise<void>((resolve) => (w.resumeRead = resolve));
      return result;
    };
  }, command);
  return {
    waiting: () => page.waitForFunction(() => !!(window as any).resumeRead),
    release: () => page.evaluate(() => (window as any).resumeRead()),
  };
}

async function sync(page: Page) {
  await page.evaluate(() =>
    (window as any).emitTestEvent('clips-used', { changed: 1, removed: [] })
  );
}

async function capture(page: Page) {
  await page.evaluate(async () => {
    const w = window as any;
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    w.capture({
      ...clipboardStore.recentItems[0],
      id: 'fresh',
      timestamp: Date.now() / 1000 + 1,
      content: 'New',
    });
  });
  await expect(page.locator('.qb-count')).toHaveText('1002 items');
}

test('capture preserves picked lines, format and scroll position', async ({ page }) => {
  await page.evaluate(() =>
    (window as any).splitExample('Private\nPublic\n' + 'More\n'.repeat(80), '<p>Private</p>')
  );
  await expect(page.locator('#clip-item-split-example')).toBeVisible();
  await page.locator('#quickbar-search').press('ArrowDown');
  await keepQuickBarOpen(page);
  await page.getByRole('button', { name: 'Paste as plain text' }).click();
  await page.locator('aside pre [data-part="1"]').click();
  const body = page.locator('aside .preview-body');
  await body.evaluate((el) => (el.scrollTop = 100));
  await capture(page);
  await expect(page.locator('aside pre .picked')).toHaveText('Public');
  expect(await body.evaluate((el) => el.scrollTop)).toBe(100);
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await calls(page, 'use_draft'))[0]?.args.text).toBe('Public');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: 'Paste as plain text' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

for (const [kind, text, expected] of [
  ['cell', 'A\tB\nC\tD', 'B'],
  ['sentence', '第一句。第二句！第三句。', '第二句！'],
]) {
  test('sync preserves a picked ' + kind, async ({ page }) => {
    await page.evaluate((text) => (window as any).splitExample(text, null), text);
    await page.locator('#clip-item-split-example').hover();
    await page.locator('aside [data-part="1"]').click();
    const read = await hold(page, 'get_clip');
    await sync(page);
    await read.waiting();
    await page.keyboard.press('Enter');
    expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
    await read.release();
    await expect
      .poll(async () => (await calls(page, 'use_draft', 'paste_clip'))[0]?.args.text)
      .toBe(expected);
  });
}

test('file selection waits for a synced detail without taking all files', async ({ page }) => {
  await page.locator('#clip-item-clip-4').hover();
  const file = page.locator('aside li').nth(1).locator('[data-part]');
  await file.click();
  const read = await hold(page, 'get_clip');
  await sync(page);
  await read.waiting();
  await expect(file).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Enter');
  expect(await calls(page, 'paste_clip', 'use_file_selection')).toEqual([]);
  await sync(page);
  await expect(page.locator('aside .preview-body')).toHaveAttribute('aria-busy', 'false');
  await expect
    .poll(async () => (await calls(page, 'use_file_selection', 'paste_clip'))[0]?.args.indices)
    .toEqual([1]);
  await read.release();
  expect(await calls(page, 'paste_clip', 'use_file_selection')).toHaveLength(1);
});

test('plain copy uses the full text before search highlights arrive', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any) => {
      const result = await invoke(cmd, args);
      if (cmd === 'search_clips') result[0].hasHtml = true;
      return result;
    };
  });
  const read = await hold(page, 'get_preview_highlights');
  await page.getByRole('combobox').fill('needle');
  await read.waiting();
  await page.getByRole('button', { name: 'Paste as plain text' }).click();
  await page.getByRole('button', { name: 'Copy', exact: true }).first().click();
  await read.release();
  await expect
    .poll(async () => (await calls(page, 'copy_plain_text'))[0]?.args.text)
    .toBe('A wrapped line\n'.repeat(120) + 'needle at the end');
});

test('sync keeps the active submenu and waits for its transformation', async ({ page }) => {
  await page.locator('#quickbar-search').press('ControlOrMeta+k');
  await page.locator('#action-transform').click();
  await page.locator('#action-upper').click();
  const result = page.locator('[data-result=upper] pre').first();
  await expect(result).toContainText('KEEP COMMON');
  const read = await hold(page, 'get_clip');
  await sync(page);
  await read.waiting();
  await expect(page.locator('#action-upper')).toHaveAttribute('data-active', 'true');
  await expect(result).toContainText('KEEP COMMON');
  await page.keyboard.press('Enter');
  expect(await calls(page, 'paste_clip', 'use_draft')).toEqual([]);
  await read.release();
  await expect
    .poll(async () => (await calls(page, 'use_draft', 'paste_clip'))[0]?.args.text)
    .toContain('KEEP COMMON');
});

test('Enter during refresh never substitutes another case option', async ({ page }) => {
  await page.keyboard.press('Meta+k');
  await page.locator('#action-transform').click();
  await page.locator('#action-upper').click();
  const result = page.locator('[data-result=upper] pre').first();
  await expect(result).toContainText('KEEP COMMON');
  await page.evaluate(() =>
    (window as any).__TAURI_INTERNALS__.invoke('update_clip_content', {
      id: 'clip-0',
      content: 'ABC',
    })
  );
  const read = await hold(page, 'get_clip');
  await sync(page);
  await read.waiting();
  await page.keyboard.press('Enter');
  await expect(result).toContainText('KEEP COMMON');
  await read.release();
  await expect(result).toHaveText('abc');
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await calls(page, 'use_draft'))[0]?.args.text).toBe('abc');
});

test('a removed transformation cannot redirect Enter to another command', async ({ page }) => {
  await page.locator('#quickbar-search').press('ControlOrMeta+k');
  await page.locator('#action-transform').click();
  await page.locator('#action-upper').click();
  await page.evaluate(() =>
    (window as any).__TAURI_INTERNALS__.invoke('update_clip_content', {
      id: 'clip-0',
      content: '123',
    })
  );
  const read = await hold(page, 'get_clip');
  await sync(page);
  await read.waiting();
  await page.keyboard.press('Enter');
  await read.release();
  await expect(page.locator('#menu-entries [role=status]')).toContainText('Action unavailable');
  await page.keyboard.press('Enter');
  await expect(page.locator('#menu-entries')).toBeVisible();
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
});

test('editing a field cancels a pending copy without losing its mode', async ({ page }) => {
  await page.evaluate(() => (window as any).loadTemplate('Order {{Ref}}', ''));
  for (const id of ['template', 'clip-5'])
    await page.locator('#clip-item-' + id + ' .clip-glyph').click();
  await page.getByRole('combobox').press('Meta+c');
  const field = page.locator('[data-selection] textarea');
  await expect(field).toBeFocused();
  await field.fill('Alpha');
  const read = await hold(page, 'preview_table_cells');
  await sync(page);
  await read.waiting();
  await field.press('Enter');
  await field.fill('Bet');
  await read.release();
  await expect(page.locator('[data-selection] [aria-busy=true]')).toHaveCount(0);
  expect(await calls(page, 'use_draft')).toEqual([]);
  await field.fill('Beta');
  await field.press('Enter');
  await expect
    .poll(() => calls(page, 'use_draft'))
    .toMatchObject([{ args: { mode: 'copy', text: expect.stringMatching(/^Order Beta\n/) } }]);
});

test('merge keeps the focused field and caret through a sync read', async ({ page }) => {
  await page.evaluate(() => (window as any).loadTemplate('Dear {{Name}}', ''));
  for (const id of ['template', 'clip-0'])
    await page.locator('#clip-item-' + id + ' .clip-glyph').click();
  const field = page.locator('[data-selection] textarea').first();
  await field.fill('Jy');
  await field.evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(1, 1));
  const read = await hold(page, 'preview_table_cells');
  await sync(page);
  await read.waiting();
  await expect(field).toBeFocused();
  await field.dispatchEvent('compositionstart');
  await field.dispatchEvent('keydown', { key: 'Enter', isComposing: true });
  await field.dispatchEvent('compositionend');
  await page.keyboard.type('a');
  await page.keyboard.press('Enter');
  expect(await calls(page, 'use_draft')).toEqual([]);
  await read.release();
  await expect
    .poll(async () => (await calls(page, 'use_draft'))[0]?.args.text)
    .toContain('Dear Jay');
});

test('extending a merge keeps the output and waits for the new text', async ({ page }) => {
  const input = page.locator('#quickbar-search');
  await input.press('Shift+ArrowDown');
  const output = page.locator('[data-selection] [aria-busy]');
  await expect(output).toContainText('Keep common');
  const read = await hold(page, 'preview_table_cells');
  await input.press('Shift+ArrowDown');
  await input.press('Shift+ArrowDown');
  await read.waiting();
  await expect(output).toContainText('Keep common');
  await input.press('Enter');
  expect(await calls(page, 'paste_clips')).toEqual([]);
  await read.release();
  await expect
    .poll(async () => (await calls(page, 'paste_clips'))[0]?.args.ids)
    .toEqual(['clip-0', 'clip-1', 'clip-3']);
});

test('a changed body cancels a pending local take even at the same length', async ({ page }) => {
  await page.evaluate(() => (window as any).splitExample('First\nSecond', null));
  await page.locator('#clip-item-split-example').hover();
  await page.locator('aside pre [data-part="1"]').click();
  await page.evaluate(() =>
    (window as any).__TAURI_INTERNALS__.invoke('update_clip_content', {
      id: 'split-example',
      content: 'First\nHidden',
    })
  );
  const read = await hold(page, 'get_clip');
  await sync(page);
  await read.waiting();
  await page.keyboard.press('Enter');
  await read.release();
  await expect(page.locator('aside pre')).toContainText('Hidden');
  await expect(page.locator('aside .picked')).toHaveCount(0);
  expect(await calls(page, 'use_draft', 'paste_clip')).toEqual([]);
});

test('capture keeps the last selected row during paging', async ({ page }) => {
  const input = page.locator('#quickbar-search');
  const read = await hold(page, 'get_recent_clips');
  await input.press('End');
  await read.waiting();
  await capture(page);
  await read.release();
  await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-99');
  await input.press('Enter');
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe('clip-99');
});

test('an insertion during paging keeps the selected last row and checked IDs', async ({ page }) => {
  const input = page.locator('#quickbar-search');
  const read = await hold(page, 'get_recent_clips');
  await input.press('End');
  await read.waiting();
  await input.press('Shift+ArrowUp');
  await page.evaluate(() => {
    const w = window as any;
    const emit = w.emitTestEvent;
    w.emitTestEvent = (name: string, payload: unknown) =>
      name === 'clipboard-changed'
        ? emit('clips-used', { changed: 1, removed: [] })
        : emit(name, payload);
  });
  await capture(page);
  expect(await page.locator('[data-selection] .card').count()).toBe(2);
  await read.release();
  await input.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clips'))[0]?.args.ids)
    .toEqual(['clip-99', 'clip-98']);
});

test('late favorite completion leaves the next selection intact', async ({ page }) => {
  const input = page.locator('#quickbar-search');
  await input.press('Shift+ArrowDown');
  const read = await hold(page, 'batch_toggle_pin');
  await input.press('ControlOrMeta+p');
  await read.waiting();
  await input.press('Escape');
  await input.press('PageDown');
  await input.press('Shift+ArrowDown');
  await expect(page.locator('[data-selection] .card')).toHaveCount(2);
  await read.release();
  await expect.poll(async () => (await calls(page, 'get_pinned_clips')).length).toBeGreaterThan(1);
  await input.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'start_paste_sequence'))[0]?.args.ids)
    .toEqual(['clip-9', 'clip-10']);
});

test('copy history refreshes the favorite state and keeps file details', async ({ page }) => {
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  await showInHistory(page);
  const path = page.locator('aside li').nth(1).locator('[data-part]');
  await expect(path).toBeVisible();
  await page.evaluate(() =>
    (window as any).__TAURI_INTERNALS__.invoke('toggle_pin', { id: 'clip-4', isPinned: true })
  );
  await page.evaluate(() =>
    (window as any).__TAURI_INTERNALS__.invoke('set_clip_label', {
      id: 'clip-4',
      label: 'Synced label',
    })
  );
  await sync(page);
  await expect(page.locator('#clip-item-clip-4')).toContainText('Synced label');
  await expect(page.locator('aside button[aria-label="Unfavorite"]')).toBeVisible();
  await expect(path).toBeVisible();
  await page.locator('#quickbar-search').press('ControlOrMeta+p');
  await expect.poll(async () => (await calls(page, 'toggle_pin'))[1]?.args.isPinned).toBe(false);
});

test('reopening a failed merge retries the missing text', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    let failures = 2;
    w.__TAURI_INTERNALS__.invoke = (cmd: string, args: any) => {
      if (cmd === 'preview_table_cells' && failures-- > 0) {
        return Promise.reject('read failed');
      }
      return invoke(cmd, args);
    };
  });
  const input = page.locator('#quickbar-search');
  await input.press('Shift+ArrowDown');
  await expect(page.locator('[data-selection] [role=alert]')).toBeVisible();
  await input.press('ControlOrMeta+Shift+i');
  await expect(page.locator('[data-selection]')).toHaveCount(0);
  await input.press('ControlOrMeta+Shift+i');
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.locator('[data-selection] [aria-busy]')).toContainText('Keep common');
});

for (const [filter, expected] of [
  ['Favorites', 'clip-1000'],
  ['Files', 'clip-4'],
]) {
  test(
    'search keeps the rows and preview until ' + filter + ' is ready for Enter',
    async ({ page }) => {
      if (filter === 'Favorites')
        await page.evaluate(() =>
          (window as any).__TAURI_INTERNALS__.invoke('toggle_pin', {
            id: 'clip-1000',
            isPinned: true,
          })
        );
      const input = page.getByRole('combobox');
      await input.fill('many');
      const grid = page.getByRole('grid');
      await expect(grid).toHaveAttribute('aria-rowcount', '1000');
      await input.press('ArrowDown');
      await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-1');
      const read = await hold(page, 'search_clips');
      await page
        .getByRole('button', { name: filter === 'Favorites' ? /^Favorites/ : 'Files' })
        .first()
        .click();
      await read.waiting();
      await expect(grid).toHaveAttribute('aria-rowcount', '1000');
      await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-1');
      await expect(page.locator('aside')).toContainText('developer.apple.com');
      await input.press('Enter');
      expect(await calls(page, 'paste_clip')).toEqual([]);
      await read.release();
      await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.id).toBe(expected);
    }
  );
}

async function reopen(page: Page) {
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
}

test('Copy follows the visible button while the saved setting is already Paste', async ({
  page,
}) => {
  const settings = page.getByRole('button', { name: 'Settings', exact: true });
  const copy = page.locator('aside footer .qb-go');
  const radio = (name: string) => page.getByRole('radio', { name, exact: true });
  await settings.click();
  await radio('Copy').click();
  await page.keyboard.press('Escape');
  await expect(copy).toContainText('Copy');
  await settings.click();
  await expect(radio('Copy')).toBeChecked();
  const gate = await hold(page, 'get_settings');
  await radio('Paste').click();
  await gate.waiting();
  expect(await page.evaluate(() => (window as any).autoPaste)).toBe(true);
  await page.keyboard.press('Escape');
  await expect(copy).toContainText('Copy');
  await copy.click();
  await gate.release();
  await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.mode).toBe('copy');
});

test('only the latest history choices survive a new selection or a reopened window', async ({
  page,
}) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: any, options: unknown) => {
      if (cmd === 'count_expired_clips') {
        if (args.days === 1) await new Promise<void>((resolve) => (w.expiry = resolve));
        return 0;
      }
      if (cmd === 'get_storage_usage') {
        if (!w.limit) await new Promise<void>((resolve) => (w.limit = resolve));
        return { total: 80, pinned: 0 };
      }
      return invoke(cmd, args, options);
    };
  });
  const open = () =>
    page.evaluate(() => (window as any).emitTestEvent('settings-open-tab', 'clipboard'));
  const retention = page.locator('#history-retention');
  await open();
  await retention.getByText('24 hours').click();
  await page.waitForFunction(() => (window as any).expiry);
  await reopen(page);
  await open();
  await retention.getByText('7 days').click();
  await page.getByRole('button', { name: 'Size limits' }).click();
  await page.getByRole('button', { name: '100', exact: true }).click();
  await page.getByRole('button', { name: '500', exact: true }).click();
  await expect(page.locator('#max-items')).toHaveValue('500');
  await page.evaluate(() => {
    (window as any).expiry();
    (window as any).limit();
  });
  await expect(retention.getByText('7 days')).toBeChecked();
  expect((await calls(page, 'update_settings')).map((call) => call.args.settings)).toEqual([
    { historyRetentionDays: 7 },
    { maxHistoryItems: 500 },
  ]);
});

test('Escape during a failed save preserves the draft across reopening', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = (cmd: string, ...args: unknown[]) =>
      cmd === 'update_clip_content'
        ? new Promise((_, reject) => (w.failSave = () => reject('Disk full')))
        : invoke(cmd, ...args);
  });
  await page.keyboard.press('Meta+e');
  const editor = page.locator('aside textarea');
  await editor.fill('unsaved draft');
  await editor.press('Meta+s');
  await page.waitForFunction(() => !!(window as any).failSave);
  await editor.press('Escape');
  await page.evaluate(() => (window as any).failSave());
  await expect(page.getByText('Operation failed')).toBeVisible();
  await expect(page.getByText('Changes discarded')).toHaveCount(0);
  await reopen(page);
  await expect(editor).toHaveValue('unsaved draft');
});

for (const [index, command] of [
  [10, 'update_clip_content'],
  [3, 'save_plain_copy'],
] as const) {
  test(command + ' preserves later input and focus', async ({ page }) => {
    const gate = await hold(page, command);
    const editor = page.locator('aside textarea');
    for (let i = 0; i < index; i++) await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Control+e');
    await editor.fill('first edit');
    await editor.press('Control+s');
    await gate.waiting();
    await editor.press('Escape');
    await expect(editor).toBeFocused();
    if (index === 10) await reopen(page);
    await editor.fill('second draft');
    await gate.release();
    await expect(page.locator('.qb-toast-pill').first()).toBeVisible();
    await expect(editor).toHaveValue('second draft');
    await expect(editor).toBeFocused();
  });
}

test('a template receipt keeps fields edited during use', async ({ page }) => {
  await showTemplate(page, 'Hi {{Name}}');
  await keepQuickBarOpen(page);
  const gate = await hold(page, 'paste_clip');
  await page.keyboard.press('Enter');
  const field = page.getByRole('textbox', { name: 'Name' });
  await field.fill('Lee');
  await field.press('Enter');
  await gate.waiting();
  await field.fill('Jay');
  await gate.release();
  await expect(field).toHaveValue('Jay');
  await expect(field).toBeFocused();
  await field.press('Enter');
  await expect
    .poll(async () => (await calls(page, 'paste_clip')).map((c) => c.args.templateText))
    .toEqual(['Hi Lee', 'Hi Jay']);
});

test('queued deletes hide rows immediately and undo restores the last success', async ({
  page,
}) => {
  const gate = await hold(page, 'delete_clip');
  const search = page.getByRole('combobox');
  for (let i = 0; i < 2; i++) {
    await search.press('Control+Backspace');
    await expect(page.locator('#clip-item-clip-' + i)).toHaveCount(0);
  }
  await expect(search).toHaveAttribute('aria-activedescendant', 'clip-item-clip-2');
  expect(await calls(page, 'delete_clip')).toHaveLength(1);
  await gate.waiting();
  await search.press('Control+z');
  await gate.release();
  await expect(page.locator('#clip-item-clip-1')).toBeVisible();
  expect((await calls(page, 'delete_clip', 'undo_delete_clip')).map((c) => c.args.id)).toEqual([
    'clip-0',
    'clip-1',
    'clip-1',
  ]);
  await expect(page.locator('#clip-item-clip-0')).toHaveCount(0);
});

test('leaving Clipboard cancels the pending deletion confirmation', async ({ page }) => {
  const open = (tab: string) =>
    page.evaluate((tab) => (window as any).emitTestEvent('settings-open-tab', tab), tab);
  await page.evaluate(() => {
    const w = window as any;
    const invoke = w.__TAURI_INTERNALS__.invoke;
    w.__TAURI_INTERNALS__.invoke = (cmd: string, ...args: unknown[]) =>
      cmd === 'count_expired_clips' ? Promise.resolve(1) : invoke(cmd, ...args);
  });
  await open('clipboard');
  await page.locator('#history-retention').getByText('24 hours').click();
  await expect(page.getByRole('alertdialog')).toBeVisible();
  await open('general');
  await expect(page.locator('#history-retention')).toHaveCount(0);
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  expect(await calls(page, 'update_settings')).toEqual([]);
});
