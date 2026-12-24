import { expect, test, type Page } from '@playwright/test';
import { calls, useTauriMock } from './tauri-mock';

useTauriMock('accessibility', () => (cmd: string) => {
  if (cmd === 'accessibility_guide_info')
    return [location.search.includes('en') ? 'en' : 'zh-CN', !location.search.includes('dev')];
  return null;
});

test.use({ viewport: { width: 176, height: 216 }, deviceScaleFactor: 2 });

async function dragIcon(page: Page) {
  await page.getByRole('img', { name: 'ClipLeaf' }).hover();
  await page.mouse.down();
  await page.mouse.move(165, 100, { steps: 4 });
  await page.mouse.up();
}

for (const locale of ['zh-CN', 'en']) {
  test(
    'bundled guide in ' + locale + ' offers a native drag and closes',
    async ({ page }, info) => {
      const zh = locale === 'zh-CN';
      await page.goto('/?' + locale);
      await expect(
        page.getByText(zh ? '在列表里打开 ClipLeaf' : 'Turn on ClipLeaf in the list')
      ).toBeVisible();
      await expect(page.getByText(zh ? /把这个图标拖进列表/ : /Drag this icon/)).toBeVisible();
      await expect(page.getByText(zh ? /先移除 ClipLeaf/ : /Remove ClipLeaf/)).toBeVisible();
      const panel = page.getByRole('status');
      expect(
        await panel.evaluate(
          (el) => el.scrollHeight <= el.clientHeight && el.scrollWidth <= el.clientWidth
        )
      ).toBe(true);
      for (const theme of ['light', 'dark'] as const) {
        await page.emulateMedia({ colorScheme: theme });
        await expect(page.locator('html')).toHaveClass(theme === 'dark' ? /dark/ : /^(?!.*dark)/);
        await panel.screenshot({
          path: info.outputPath('guide-' + locale + '-' + theme + '.png'),
          omitBackground: true,
        });
      }
      await page.getByRole('img').click();
      expect(await calls(page, 'drag_application')).toHaveLength(0);
      await dragIcon(page);
      expect(await calls(page, 'drag_application')).toEqual([
        { cmd: 'drag_application', args: {} },
      ]);
      await page.getByRole('button', { name: zh ? '关闭' : 'Close' }).click();
      expect(await calls(page, 'plugin:window|close')).toHaveLength(1);
    }
  );
}

test('unbundled guide omits the application drag', async ({ page }, info) => {
  await page.goto('/?dev');
  await expect(page.getByText('在列表里打开 ClipLeaf')).toBeVisible();
  await expect(page.getByText(/拖进列表/)).toHaveCount(0);
  await page
    .getByRole('status')
    .screenshot({ path: info.outputPath('guide-dev.png'), omitBackground: true });
  await dragIcon(page);
  expect(await calls(page, 'drag_application')).toHaveLength(0);
  expect(await calls(page, 'plugin:window|start_dragging')).toHaveLength(1);
});
