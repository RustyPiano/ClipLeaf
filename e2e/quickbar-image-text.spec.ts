import { test, expect, type Page } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock } from './quickbar-fixture';

useQuickbarMock();

test.describe('image text', () => {
  test.use({ deviceScaleFactor: 2 });

  async function agenda(page: Page) {
    const input = page.getByRole('combobox');
    for (let i = 0; i < 9; i++) await input.press('ArrowDown');
    await expect(input).toHaveAttribute('aria-activedescendant', 'clip-item-clip-9');
    return page.locator('aside .img-checkerboard');
  }

  test('drag copies text, then Escape restores image copy before hiding', async ({
    page,
  }, testInfo) => {
    const preview = await agenda(page);
    const words = preview.locator('span');
    await expect(words).toHaveCount(8);
    await expect(words.first()).toHaveCSS('cursor', 'text');
    await expect(preview.getByRole('img')).toHaveAccessibleName(
      'Team meeting Review design notes Review launch dates'
    );
    await words.nth(6).hover();
    await page.mouse.down();
    await words.nth(2).hover({ force: true });
    await page.mouse.up();
    await expect(preview.locator('.selected')).toHaveCount(2);
    await page.screenshot({ path: testInfo.outputPath('image-selected.png') });
    await page.keyboard.press('Meta+c');
    await expect(page.locator('aside footer')).toContainText('Copied');
    expect((await calls(page, 'copy_plain_text'))[0].args.text).toBe(
      'Review  design notes\nReview launch'
    );
    await page.keyboard.press('Escape');
    await expect(preview.locator('.selected')).toHaveCount(0);
    expect(await calls(page, 'hide_quickbar')).toEqual([]);
    await page.keyboard.press('Control+c');
    await expect
      .poll(() => calls(page, 'copy_to_system_clipboard'))
      .toEqual([{ cmd: 'copy_to_system_clipboard', args: { clipId: 'clip-9', action: 'copy' } }]);
    await page.keyboard.press('Escape');
    await expect.poll(() => calls(page, 'hide_quickbar')).toHaveLength(1);
  });

  test('search marks both lines and stays aligned in narrow detail', async ({ page }, testInfo) => {
    const input = page.getByRole('combobox');
    await input.fill('review');
    const preview = page.locator('aside .img-checkerboard');
    const matches = preview.locator('.matched');
    await expect(matches).toHaveCount(2);
    expect((await calls(page, 'get_clip')).some((c) => c.args.id === 'clip-9')).toBe(false);
    expect((await calls(page, 'get_image_text')).some((c) => c.args.id === 'clip-9')).toBe(true);
    await expect(page.locator('#clip-item-clip-9 mark')).toHaveText('Review');
    await page.screenshot({ path: testInfo.outputPath('image-matches.png') });
    await page.setViewportSize({ width: 550, height: 440 });
    await expect(preview).toHaveCount(0);
    await input.press('Control+Shift+I');
    await expect(matches).toHaveCount(2);
    const img = (await preview.locator('img').boundingBox())!;
    const match = (await matches.first().boundingBox())!;
    expect(Math.abs(match.x - img.x - (img.width * 68) / 800)).toBeLessThan(1);
    expect(Math.abs(img.height - (img.width * 520) / 800)).toBeLessThan(1);
    await preview.locator('span').nth(2).dblclick();
    await expect(preview.locator('.selected')).toHaveCount(1);
    for (const theme of ['dark', 'light-pink']) {
      await page.evaluate((newValue) => {
        window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue }));
      }, theme);
      await expect(page.locator('html')).toHaveClass(new RegExp(theme));
      const colors = await preview
        .locator('.matched, .selected')
        .evaluateAll((nodes) => nodes.map((node) => getComputedStyle(node).backgroundColor));
      expect(new Set(colors).size).toBe(2);
    }
    await page.keyboard.press('Control+c');
    await expect
      .poll(() => calls(page, 'copy_plain_text'))
      .toEqual([{ cmd: 'copy_plain_text', args: { text: 'Review' } }]);
    await page.keyboard.press('Escape');
    await expect(preview.locator('.selected')).toHaveCount(0);
    await expect(matches).toHaveCount(2);
    await page.keyboard.press('Escape');
    await expect(preview).toHaveCount(0);
    await expect(input).toHaveValue('review');
  });

  test('recognition updates the existing preview and exposes the complete action result', async ({
    page,
  }) => {
    await page.evaluate(() => ((window as any).recognizing = true));
    const preview = await agenda(page);
    await expect
      .poll(async () => (await calls(page, 'get_clip')).some((c) => c.args.id === 'clip-9'))
      .toBe(true);
    const full = preview.locator('img[src*="/image/clip-9"]');
    await expect(full).toBeVisible();
    const image = await full.elementHandle();
    await expect(preview.locator('span')).toHaveCount(0);
    await page.evaluate(() => {
      const w = window as any;
      w.recognizing = false;
      w.emitTestEvent('image-text-ready', 'clip-9');
    });
    await expect(preview.locator('span')).toHaveCount(8);
    await expect(page.locator('aside footer .featured button')).toHaveText([
      'Annotate',
      'Extract text',
    ]);
    expect(await image.evaluate((el) => el.isConnected)).toBe(true);
    await preview.locator('span').first().dblclick();
    await expect(preview.locator('.selected')).toHaveCount(1);
    await preview.hover({ position: { x: 6, y: 6 } });
    await page.mouse.down();
    await preview.locator('span').last().hover();
    await page.mouse.up();
    await expect(preview.locator('.selected')).toHaveCount(0);
    await page.keyboard.press('Control+k');
    await expect(page.locator('#action-imageText + #action-scan')).toHaveCount(1);
    await page.locator('#action-imageText').click();
    const text = 'Team meeting\nReview  design notes\nReview launch dates';
    await expect(page.locator('aside pre').first()).toHaveText(text);
    await page.keyboard.press('Enter');
    await expect
      .poll(() => calls(page, 'use_draft'))
      .toEqual([{ cmd: 'use_draft', args: { mode: 'default', text } }]);
  });
});
