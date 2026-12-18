import { expect, test } from '@playwright/test';

const scenarios = [
  'connected',
  'empty',
  'connecting',
  'reconnecting',
  'long',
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
          const shoot = (name: string) =>
            page.screenshot({
              path: `${folder}/${locale}-${colorScheme}-${name}.png`,
              animations: 'disabled',
            });
          await page.goto(`/#mock=${scenario}`);
          await expect(
            page.locator(scenario.startsWith('closed-') ? 'h1' : 'textarea')
          ).toBeVisible();
          await page.waitForFunction(() => [...document.images].every((image) => image.complete));
          await shoot(scenario);
          if (scenario === 'connected' || scenario === 'long') {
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
          if (scenario === 'empty') {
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
