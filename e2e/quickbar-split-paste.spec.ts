import { test, expect, type Page } from '@playwright/test';
import { checkHtmlTables } from '../tests/frontend/split-html';
import { clipboardTables } from '../tests/frontend/split-cases';
import { calls } from './tauri-mock';
import {
  useQuickbarMock,
  hideWithoutAnimation,
  expectListOnReopen,
  expectMenu,
  take,
  save,
  organize,
} from './quickbar-fixture';

useQuickbarMock();

test.describe('split paste', () => {
  const editor = (page: Page) => page.getByRole('region', { name: 'Split paste' });

  async function selectExample(page: Page, text: string, html: string | null = null) {
    await page.evaluate(({ text, html }) => (window as any).splitExample(text, html), {
      text,
      html,
    });
    await expect(page.locator('#clip-item-split-example')).toBeVisible();
    await page.getByRole('combobox').press('ArrowDown');
    await expect(page.getByRole('combobox')).toHaveAttribute(
      'aria-activedescendant',
      'clip-item-split-example'
    );
  }

  async function open(page: Page) {
    await expect(page.locator('section.quickbar-panel')).toHaveCount(0);
    const input = page.getByRole('combobox');
    await input.press('Control+k');
    await page.getByPlaceholder('Search actions').fill('cfzt');
    await expect(page.locator('#action-split')).toHaveAttribute('data-active', 'true');
    await page.keyboard.press('Enter');
    await expect(editor(page).getByRole('button', { name: 'Select', exact: true })).toBeVisible();
  }

  test('HTML table sources and cell boundaries', async ({ page }) => {
    let requests = 0;
    await page.route('**/never-fetch', (route) => {
      requests++;
      return route.abort();
    });
    await checkHtmlTables(page);
    expect(requests).toBe(0);
  });

  test('hiding QuickBar removes the split editor without animation frames', async ({ page }) => {
    await selectExample(page, 'A\nB');
    await open(page);
    await hideWithoutAnimation(page);
    await expectListOnReopen(page);
  });

  test('reduced motion skips editor transitions and returns focus to search', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await selectExample(page, 'A\nB');
    await open(page);
    const closed = await editor(page).evaluate((panel) => {
      const animations = panel.getAnimations().length;
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }));
      return new Promise((resolve) =>
        requestAnimationFrame(() => resolve({ animations, removed: !panel.isConnected }))
      );
    });
    expect(closed).toEqual({ animations: 0, removed: true });
    await expect(page.getByRole('combobox')).toBeFocused();
  });

  test('Excel single column opens from the contextual button', async ({ page }) => {
    const sample = clipboardTables.find((sample) => sample.columns === 1)!;
    await selectExample(page, sample.text, sample.html);
    const footer = page.locator('aside footer');
    await expect(footer.getByRole('button', { name: 'Split paste' })).toBeVisible();
    await expect(footer.getByRole('button')).toHaveCount(5);
    await expect(footer.getByRole('button', { name: 'Paste as plain text' })).toBeVisible();
    await expect(footer).not.toContainText('Join wrapped lines');
    await page.keyboard.press('Shift+F10');
    await expectMenu(page, [
      [...take, 'format'],
      ['split', 'transform'],
      save,
      organize,
      ['delete'],
    ]);
    await expect(page.locator('#action-joinLines')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await footer.getByRole('button', { name: 'Split paste', exact: true }).click();
    await expect(editor(page).getByRole('button', { name: 'Cells' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(editor(page).getByRole('gridcell')).toHaveText(sample.values);
  });

  test('renumbers after excluding headers, preserves blanks and sends ordered fragments', async ({
    page,
  }) => {
    await selectExample(page, 'ID\tName\n0001\t\n0001\tA\n');
    await open(page);
    const cells = editor(page).getByRole('gridcell');
    await expect(cells.nth(3)).toHaveAttribute('data-number', '4');
    await cells.nth(0).click();
    await cells.nth(1).click();
    await expect(cells.nth(3)).toHaveAttribute('data-number', '2');
    await page.keyboard.press('Control+z');
    await expect(cells.nth(1)).toHaveAttribute('data-number', '1');
    await cells.nth(1).click();
    await editor(page).getByRole('button', { name: 'Cells', exact: true }).focus();
    await page.keyboard.press('ArrowRight');
    await expect(editor(page).getByRole('button', { name: 'Lines' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await page.keyboard.press('ArrowLeft');
    await expect(cells.nth(2)).toHaveAttribute('data-number', '1');
    await editor(page).getByRole('grid').press('Enter');
    await expect
      .poll(() => calls(page, 'start_fragment_sequence'))
      .toEqual([
        { cmd: 'start_fragment_sequence', args: { fragments: ['0001', '', '0001', 'A'] } },
      ]);
    await expect(editor(page)).toHaveCount(0);
  });

  test('drag across cells keeps the separator and grid', async ({ page }) => {
    await selectExample(page, 'Alpha\tBravo\nCharlie\tDelta');
    await open(page);
    const region = editor(page);
    const cells = region.getByRole('gridcell');
    const points = await cells.evaluateAll((nodes) =>
      nodes.slice(0, 2).map((node) => {
        const range = document.createRange();
        range.selectNodeContents(node);
        const box = range.getBoundingClientRect();
        return { x: box.x + 1, right: box.right - 1, y: box.y + box.height / 2 };
      })
    );
    await page.mouse.move(points[0].x, points[0].y);
    await page.mouse.down();
    await page.mouse.move(points[1].right, points[1].y, { steps: 10 });
    await page.mouse.up();
    await expect(region.getByRole('button', { name: 'Select', exact: true })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(region.locator('.cell')).toHaveCount(4);
    await page.keyboard.press('Enter');
    await expect
      .poll(() => calls(page, 'use_draft'))
      .toEqual([{ cmd: 'use_draft', args: { text: 'Alpha\tBravo', mode: 'default' } }]);
  });

  test('a single empty cell has nothing to paste', async ({ page }) => {
    await selectExample(page, 'Alpha\t');
    await open(page);
    await editor(page).getByRole('gridcell').first().click();
    await expect(
      editor(page).getByRole('button', { name: 'Drag to select text to paste' })
    ).toBeDisabled();
  });

  test('drag from lines, double click, cancel, undo, and return to selected row', async ({
    page,
  }) => {
    await selectExample(page, 'Alpha Bravo\nCharlie Delta');
    await open(page);
    const region = editor(page);
    await expect(region.getByRole('button', { name: 'Lines' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    const first = region.locator('[data-piece="0"]');
    const box = (await first.boundingBox())!;
    const y = box.y + box.height / 2;
    await page.mouse.move(box.x + 1, y);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width - 1, y, { steps: 8 });
    await page.mouse.up();
    await expect(region.getByRole('button', { name: 'Select', exact: true })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(first).toHaveText('Alpha Bravo');
    await expect(first.locator('[data-number]')).toHaveAttribute('data-number', '1');
    const line = region.locator('.prose').getByText('Charlie Delta', { exact: false }).last();
    const second = await line.evaluate((el) => {
      const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) {
        const node = walker.currentNode;
        const start = node.textContent!.indexOf('Charlie');
        if (start < 0) continue;
        const range = document.createRange();
        range.setStart(node, start);
        range.setEnd(node, start + 7);
        const box = range.getBoundingClientRect();
        return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
      }
      throw Error('Missing word');
    });
    await page.mouse.dblclick(second.x, second.y);
    const word = region.locator('[data-piece="1"]');
    await expect(word).toHaveText('Charlie');
    await word.click();
    await expect(word).toHaveCount(0);
    await page.keyboard.press('Meta+z');
    await expect(word).toHaveText('Charlie');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('combobox')).toHaveAttribute(
      'aria-activedescendant',
      'clip-item-split-example'
    );
    await open(page);
    await expect(region.getByRole('button', { name: 'Lines' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
  });

  for (const opposite of [false, true]) {
    test('single piece uses draft ' + (opposite ? 'opposite' : 'default'), async ({ page }) => {
      await selectExample(page, ' A \n B ');
      await open(page);
      await editor(page).locator('[data-piece="0"]').click();
      await expect(editor(page).getByRole('button', { name: 'Paste', exact: true })).toBeEnabled();
      await page.keyboard.press(opposite ? 'Control+Enter' : 'Enter');
      await expect
        .poll(() => calls(page, 'use_draft'))
        .toEqual([
          { cmd: 'use_draft', args: { text: 'B', mode: opposite ? 'opposite' : 'default' } },
        ]);
    });
  }

  test('screenshots cover split keyboard focus and skip in a grid', async ({
    page,
    browserName,
  }, info) => {
    await selectExample(page, 'First\tSecond\nThird\tFourth');
    await open(page);
    const region = editor(page);
    const grid = region.getByRole('grid');
    const cells = grid.getByRole('gridcell');
    const mode = region.getByRole('button', { name: 'Cells', exact: true });
    await expect(region.getByRole('button', { name: 'Save' })).toHaveCount(0);
    await mode.press(browserName === 'webkit' ? 'Alt+Shift+Tab' : 'Shift+Tab');
    await expect(grid).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowRight');
    await expect(grid).toHaveAttribute(
      'aria-activedescendant',
      (await cells.nth(3).getAttribute('id')) as string
    );
    await expect(cells.nth(3)).toHaveCSS('outline-style', 'solid');
    await page.keyboard.press('Space');
    await expect(cells.nth(3)).toHaveAttribute('aria-selected', 'false');
    await page.screenshot({ path: info.outputPath('split-grid-focus.png') });
    await page.keyboard.press('Control+z');
    await expect(cells.nth(3)).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('Space');
    await expect(cells.first()).toHaveAttribute('aria-selected', 'false');
    await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
    await expect(mode).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await expect(region.getByRole('button', { name: 'Lines' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
  });

  test('screenshots cover keyboard selection in a text list', async ({
    page,
    browserName,
  }, info) => {
    await selectExample(page, 'First line\nSecond line\nThird line');
    await open(page);
    const region = editor(page);
    const list = region.getByRole('listbox');
    const lines = list.getByRole('option');
    const mode = region.getByRole('button', { name: 'Lines' });
    await mode.press(browserName === 'webkit' ? 'Alt+Shift+Tab' : 'Shift+Tab');
    await expect(list).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('Space');
    await expect(lines.nth(1)).toHaveAttribute('aria-selected', 'false');
    await expect(lines.nth(1)).toHaveCSS('outline-style', 'solid');
    await page.screenshot({ path: info.outputPath('split-text-focus.png') });
    await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
    await expect(mode).toBeFocused();
    await page.keyboard.press(browserName === 'webkit' ? 'Alt+Shift+Tab' : 'Shift+Tab');
    await page.keyboard.press('Enter');
    await expect
      .poll(async () => (await calls(page, 'start_fragment_sequence'))[0]?.args.fragments)
      .toEqual(['First line', 'Third line']);
  });

  test('screenshots cover split grid, narrow toolbar and manual selection', async ({
    page,
  }, info) => {
    await selectExample(page, 'First, last\tNotes; more\n0001\tA,B;C\n0002\t');
    await open(page);
    await page.setViewportSize({ width: 520, height: 420 });
    const region = editor(page);
    for (const theme of ['dark', 'light-pink']) {
      await page.evaluate(
        (value) =>
          window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: value })),
        theme
      );
      await expect(region.getByRole('gridcell')).toHaveCount(6);
      expect(
        await region.locator('.reader').evaluate((el) => el.scrollWidth - el.clientWidth)
      ).toBe(0);
      expect(
        await region.locator('footer').evaluate((el) => el.scrollWidth <= el.clientWidth)
      ).toBe(true);
      await page.screenshot({ path: info.outputPath('split-' + theme + '.png') });
    }
    await region.getByRole('button', { name: 'Select', exact: true }).click();
    await expect(
      region.getByRole('button', { name: 'Drag to select text to paste' })
    ).toBeDisabled();
    expect(await region.locator('footer').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(
      true
    );
    await region
      .locator('.cell')
      .nth(2)
      .dblclick({ position: { x: 25, y: 24 } });
    await expect(region.locator('[data-number="1"]')).toHaveCount(1);
    await page.screenshot({ path: info.outputPath('split-selected.png') });
  });

  test('single-column Chinese roster is compact and cancels with the mouse', async ({
    page,
  }, info) => {
    const names = [
      '王小明',
      '李思雨',
      '陈致远',
      '周嘉宁',
      '赵子轩',
      '孙若溪',
      '吴浩然',
      '郑语桐',
      '冯景行',
      '林知夏',
      '欧阳修文',
      '黄书瑶',
      '徐明哲',
    ];
    const html = '<table>' + names.map((name) => `<tr><td>${name}</td></tr>`).join('') + '</table>';
    await page.evaluate(() => {
      const w = window as any;
      w.locale = 'zh-CN';
      w.emitTestEvent('settings-changed');
    });
    await selectExample(page, names.join('\n'), html);
    await page.getByRole('button', { name: '拆分粘贴', exact: true }).click();
    const region = page.getByRole('region', { name: '拆分粘贴' });
    const table = region.locator('.cells');
    const cells = table.getByRole('gridcell');
    await expect(cells).toHaveCount(13);
    await region.evaluate((el) =>
      Promise.all(el.getAnimations({ subtree: true }).map((animation) => animation.finished))
    );
    await expect(region).toHaveCSS('transform', 'none');
    const metrics = await table.evaluate((el) => {
      const box = el.getBoundingClientRect();
      const scroller = el.closest('.reader')!;
      const rows = [...el.querySelectorAll('[role="row"]')].map((r) => r.getBoundingClientRect());
      return {
        tableWidth: box.width,
        scrollerWidth: scroller.clientWidth,
        scrollerHeight: scroller.clientHeight,
        allVisible: rows.every((r) => r.bottom <= scroller.getBoundingClientRect().bottom + 1),
        rowHeights: rows.map((r) => Math.round(r.height)),
      };
    });
    expect(metrics.tableWidth).toBeLessThan(metrics.scrollerWidth * 0.45);
    expect(metrics.allVisible).toBe(true);
    expect(new Set(metrics.rowHeights)).toEqual(new Set([32]));
    await expect(region.getByRole('button', { name: '撤销' })).toHaveCount(0);
    await page.screenshot({ path: info.outputPath('split-single-column-zh-light.png') });

    await region.getByRole('button', { name: '取消', exact: true }).click();
    await expect(region).toHaveCount(0);
  });

  test('skipping a header row, undo, and the narrow split footer', async ({ page }, info) => {
    await page.evaluate(() => {
      const w = window as any;
      w.locale = 'zh-CN';
      w.emitTestEvent('settings-changed');
    });
    const region = page.getByRole('region', { name: '拆分粘贴' });
    const multiTable = [
      '学号\t姓名\t学院\t备注',
      '20260001\t王小明\t计算机学院\t"已提交登记表\n周五前到前台领取"',
      '20260002\t李思雨\t设计学院\t待确认材料',
      '20260003\t陈致远\t电子工程系\t',
      '20260004\t欧阳修文\t数学科学学院\t已核验',
      '20260005\t林知夏\t人文学院\t"需补充照片\n两寸白底"',
    ].join('\n');
    await selectExample(page, multiTable);
    await expect(page.locator('aside')).toContainText('20260001');
    await page.getByRole('button', { name: '拆分粘贴', exact: true }).click();
    await page.evaluate(() =>
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }))
    );
    await expect(page.locator('html')).toHaveClass(/dark/);
    const headerCells = region.getByRole('gridcell');
    await expect(headerCells.nth(7)).toHaveAttribute('title', '已提交登记表\n周五前到前台领取');
    for (let i = 0; i < 4; i++) await headerCells.nth(i).click();
    await expect(headerCells.nth(4)).toHaveAttribute('data-number', '1');
    const undoBtn = region.getByRole('button', { name: '撤销' });
    await expect(undoBtn).toBeVisible();
    await page.screenshot({ path: info.outputPath('split-table-skipped-header-dark.png') });

    await undoBtn.click();
    await expect(headerCells.nth(3)).toHaveAttribute('data-number', '1');
    await headerCells.nth(3).click();

    await page.setViewportSize({ width: 390, height: 480 });
    await page.evaluate(() =>
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'light' }))
    );
    await expect(page.locator('html')).not.toHaveClass(/dark/);
    expect(await region.locator('footer').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(
      true
    );
    await page.screenshot({ path: info.outputPath('split-narrow-390.png') });
    const reader = region.locator('.reader');
    await reader.hover();
    await page.mouse.wheel(160, 0);
    await expect.poll(() => reader.evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
  });

  test('10000 cells virtualize with constant scroll height and working skip/undo', async ({
    page,
    browserName,
  }) => {
    const rows = Array.from({ length: 5000 }, (_, i) => `R${i + 1}\tV${i + 1}`).join('\n');
    await selectExample(page, rows, null);
    await open(page);
    const region = editor(page);
    const reader = region.locator('.reader');
    const initialHeight = await reader.evaluate((el) => el.scrollHeight);
    expect(await region.getByRole('row').count()).toBeLessThan(80);
    await reader.evaluate((el) => (el.scrollTop = el.scrollHeight / 2));
    await expect(region.getByRole('gridcell', { name: 'R2505' })).toBeVisible();
    expect(await reader.evaluate((el) => el.scrollHeight)).toBe(initialHeight);
    await region.getByRole('gridcell', { name: 'R2505' }).click();
    await expect(region.getByRole('gridcell', { name: 'R2505' })).toHaveClass(/excluded/);
    await region.getByRole('button', { name: 'Undo' }).click();
    await expect(region.getByRole('gridcell', { name: 'R2505' })).not.toHaveClass(/excluded/);
    await reader.evaluate((el) => (el.scrollTop = el.scrollHeight));
    await expect(region.getByRole('gridcell', { name: 'V5000' })).toHaveAttribute(
      'data-number',
      '10000'
    );
    expect(await reader.evaluate((el) => el.scrollHeight)).toBe(initialHeight);
    await region
      .getByRole('button', { name: 'Cells', exact: true })
      .press(browserName === 'webkit' ? 'Alt+Shift+Tab' : 'Shift+Tab');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Space');
    const next = region.getByRole('gridcell', { name: 'R2506' });
    await expect(next).toBeInViewport();
    await expect(next).toHaveAttribute('aria-selected', 'false');
  });
});

for (const layout of ['row', 'column']) {
  test('paste as a ' + layout + ' previews a grid and supports opposite mode', async ({ page }) => {
    const input = page.getByRole('combobox');
    await input.press('Shift+ArrowDown');
    await input.press('Control+k');
    await page.getByPlaceholder('Search actions').fill('Paste as a ' + layout);
    await page.locator('#action-column').click();
    const table = page.getByRole('table');
    await expect(table.getByRole('row')).toHaveCount(layout === 'row' ? 1 : 2);
    await expect(table.getByRole('cell')).toHaveText([/Keep common/, /developer.apple.com/]);
    if (layout === 'column') {
      const overflow = await table.evaluate((el) => {
        const parent = el.parentElement!;
        const style = getComputedStyle(parent);
        const padding = parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
        return Math.round(el.getBoundingClientRect().width) + padding - parent.clientWidth;
      });
      expect(overflow).toBeLessThanOrEqual(0);
    }
    await page.keyboard.press('Control+Enter');
    await expect
      .poll(() => calls(page, 'paste_clips'))
      .toEqual([
        { cmd: 'paste_clips', args: { ids: ['clip-0', 'clip-1'], mode: 'opposite', layout } },
      ]);
  });
}
