import { expect, test } from '@playwright/test';

const scenarios = [
  'connected',
  'empty',
  'connecting',
  'reconnecting',
  'long',
  'long-text',
  'photos',
  'closed-invalid',
  'closed-used',
  'closed-expired',
  'closed-ended',
  'closed-unreachable',
  'closed-update-computer',
  'closed-reload',
];

for (const locale of ['zh-CN', 'en-US']) {
  for (const colorScheme of ['light', 'dark'] as const) {
    test.describe(`${locale} ${colorScheme}`, () => {
      test.use({ locale, colorScheme });

      for (const scenario of scenarios) {
        test(`screenshots cover ${scenario}`, async ({ page, context }, info) => {
          if (info.project.name.startsWith('chromium')) {
            await context.grantPermissions(['clipboard-read', 'clipboard-write']);
          }
          const folder = `${info.project.outputDir}/screens/${info.project.name}`;
          const shoot = async (name: string) => {
            await page.waitForFunction(() =>
              document
                .getAnimations()
                .every(
                  ({ playState, effect }) =>
                    playState !== 'running' || effect!.getTiming().iterations === Infinity
                )
            );
            await page.screenshot({
              path: `${folder}/${locale}-${colorScheme}-${name}.png`,
              animations: 'disabled',
            });
          };
          await page.goto(`/#mock=${scenario}`);
          await expect(
            page.locator(scenario.startsWith('closed-') ? 'h1' : 'textarea')
          ).toBeVisible();
          await expect(page.locator('[data-photo]:not(:has(img))')).toHaveCount(
            scenario === 'photos' ? 1 : 0
          );
          await page.waitForFunction(() => [...document.images].every((image) => image.complete));
          await shoot(scenario);
          if (['connected', 'long', 'photos'].includes(scenario)) {
            await page.locator('ol').evaluate((list) => list.parentElement!.scrollTo(0, 0));
            await shoot(`${scenario}-top`);
          }
          if (scenario === 'connected') {
            await page
              .locator('li')
              .first()
              .getByRole('button', { name: locale === 'zh-CN' ? '复制' : 'Copy' })
              .click();
            await shoot('connected-copied');
          }
          if (scenario === 'photos') {
            await page.getByRole('button', { name: 'IMG_4002.jpg' }).click();
            await expect(page.getByRole('dialog')).toBeVisible();
            await shoot('photos-viewer');
          }
          if (scenario === 'connected') {
            await page.evaluate(() =>
              window.dispatchEvent(new CustomEvent('mock:link', { detail: 'ended' }))
            );
            await expect(page.getByRole('link', { name: /ClipLeaf/ })).toBeVisible();
            await expect(page.locator('a[rel~="license"]')).toHaveAttribute('href', './license.txt');
            await expect(page.locator('header').getByRole('status')).toHaveCount(0);
            await shoot('connected-ended');
          }
          if (scenario === 'empty') {
            const size = page.viewportSize()!;
            await page.setViewportSize({ width: size.width, height: 380 });
            await expect(page.locator('footer')).toBeInViewport({ ratio: 1 });
            await shoot('empty-short');
            await page.setViewportSize(size);
            await page
              .locator('textarea')
              .fill(
                locale === 'zh-CN'
                  ? '会议改到周四下午三点\n地点：402 会议室\n记得带上签好的报名表'
                  : 'Meeting moved to Thursday 3 PM\nRoom 402\nBring the signed form'
              );
            await shoot('empty-typing');
          }
        });
      }
    });
  }
}
