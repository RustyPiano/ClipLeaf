import { expect, test, type Page, type TestInfo } from '@playwright/test';
import { calls, useTauriMock } from './tauri-mock';

useTauriMock('accessibility', () => (cmd: string) => {
  if (cmd === 'accessibility_guide_info') {
    const query = new URLSearchParams(location.search);
    const pane = query.get('pane') ?? 'accessibility';
    return [
      query.get('locale') ?? 'zh-CN',
      !query.has('dev') && pane === 'accessibility',
      { pane, level: query.get('level') ?? 'missing' },
    ];
  }
  return null;
});

test.use({ viewport: { width: 176, height: 216 }, deviceScaleFactor: 2 });

async function dragIcon(page: Page) {
  await page.getByRole('img', { name: 'ClipLeaf' }).hover();
  await page.mouse.down();
  await page.mouse.move(165, 100, { steps: 4 });
  await page.mouse.up();
}

async function capture(page: Page, info: TestInfo, name: string) {
  const panel = page.getByRole('status');
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page.locator('html')).toHaveClass(theme === 'dark' ? /dark/ : /^(?!.*dark)/);
    expect(
      await panel.evaluate((el) => {
        const rect = el.getBoundingClientRect();
        return [...el.querySelectorAll('p, li, img, strong')].flatMap((node) => {
          const box = node.getBoundingClientRect();
          if (
            box.top < rect.top ||
            box.bottom > rect.bottom ||
            box.left < rect.left ||
            box.right > rect.right ||
            parseFloat(getComputedStyle(node).fontSize) < 12
          )
            return [node.outerHTML];
          return [];
        });
      })
    ).toEqual([]);
    await panel.screenshot({
      path: info.outputPath('guide-' + name + '-' + theme + '.png'),
      omitBackground: true,
    });
  }
}

for (const locale of ['zh-CN', 'en']) {
  const zh = locale === 'zh-CN';
  for (const pane of ['accessibility', 'deviceControl', 'protectionOverride']) {
    test(pane + ' guide in ' + locale, async ({ page }, info) => {
      const legacy = pane === 'accessibility';
      if (pane === 'deviceControl') await page.setViewportSize({ width: 196, height: 206 });
      if (pane === 'protectionOverride')
        await page.setViewportSize({ width: 312, height: zh ? 224 : 264 });
      await page.goto('/?locale=' + locale + '&pane=' + pane);
      await expect(page.getByRole('img')).toBeVisible();
      const enable = page.getByText(zh ? '在列表里打开 ClipLeaf' : 'Turn on ClipLeaf in the list');
      await expect(page.getByText(zh ? /拖进列表/ : /Drag this icon/)).toHaveCount(legacy ? 1 : 0);
      if (pane === 'protectionOverride') {
        await expect(enable).toHaveCount(0);
        await expect(page.getByRole('listitem')).toHaveCount(3);
        await expect(page.locator('li strong')).toHaveText(
          zh
            ? ['+', '选取App…', '覆盖系统保护', '选取App', '好', '允许系统与App保护覆盖']
            : [
                '+',
                'Choose App…',
                'Override System Protections',
                'Choose Apps',
                'OK',
                'Allow System & App Protection Override',
              ]
        );
        await expect(page.getByText(zh ? /红色警告/ : /red warning/)).toBeVisible();
      } else {
        await expect(enable).toBeVisible();
        await expect(page.getByText(zh ? /先移除 ClipLeaf/ : /Remove ClipLeaf/)).toBeVisible();
        if (!legacy)
          await expect(
            page.getByText(zh ? '列表里没有？点 + 添加。' : 'Not listed? Click + to add it.')
          ).toBeVisible();
      }
      await capture(page, info, pane + '-' + locale);
      if (pane === 'protectionOverride') {
        await page.evaluate(() => (window as any).emitTestEvent('accessibility-level', 'partial'));
        await expect(page.getByRole('listitem')).toHaveCount(0);
        await expect(page.getByRole('status')).toContainText(
          zh
            ? '现在只能粘贴到你选中的 App。要粘贴到所有 App，请选中 ClipLeaf，点 − 移除，再重新添加并选“覆盖系统保护”。'
            : 'ClipLeaf can only paste into the apps you chose. To paste anywhere, select ClipLeaf, click − to remove it, then add it again and choose Override System Protections.'
        );
        await capture(page, info, 'partial-' + locale);
        await page.evaluate(() => (window as any).emitTestEvent('accessibility-level', 'missing'));
        await expect(page.getByRole('listitem')).toHaveCount(3);
      }
      await page.getByRole('img').click();
      expect(await calls(page, 'drag_application')).toHaveLength(0);
      await dragIcon(page);
      expect(await calls(page, 'drag_application')).toHaveLength(legacy ? 1 : 0);
      await page.getByRole('button', { name: zh ? '关闭' : 'Close' }).click();
      expect(await calls(page, 'plugin:window|close')).toHaveLength(1);
    });
  }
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

test('opening the guide with partial access shows removal instructions immediately', async ({
  page,
}) => {
  await page.setViewportSize({ width: 312, height: 224 });
  await page.goto('/?pane=protectionOverride&level=partial');
  await expect(page.getByText(/现在只能粘贴到你选中的 App/)).toBeVisible();
  await expect(page.getByRole('listitem')).toHaveCount(0);
  await expect(page.getByText(/打开 ClipLeaf/)).toHaveCount(0);
});
