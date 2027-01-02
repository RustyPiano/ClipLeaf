import { expect, test } from '@playwright/test';

function relay() {
  return async (hash: string, _phone: string, credential?: string) => {
    const log = (event: string) => sessionStorage.setItem(event, hash);
    if (credential) {
      const attempt = Number(sessionStorage.getItem('attempts')) + 1;
      sessionStorage.setItem('attempts', String(attempt));
      if (attempt === 1 || sessionStorage.getItem('offline')) throw new Error('offline');
    }
    let drop!: () => void;
    const closed = new Promise<void>((resolve) => (drop = resolve));
    window.addEventListener('drop-link', drop, { once: true });
    return {
      computer: hash,
      credential: 'token',
      closed: () => closed,
      close(end: boolean) {
        if (end) log('ended');
        drop();
      },
      async open(signal: boolean) {
        if (credential) log('resumed');
        let writes = 0;
        return {
          async read(length: number) {
            if (signal) return new Promise(() => {});
            return length === 4 ? new Uint8Array(4) : Uint8Array.of(1);
          },
          async write(bytes: Uint8Array) {
            if (++writes === 2)
              log('upload:' + JSON.parse(new TextDecoder().decode(bytes)).header.name);
          },
          free() {},
        };
      },
    };
  };
}

test.beforeEach(async ({ page }) => {
  await page.route('**/lib/mock-session.ts*', (route) =>
    route.fulfill({
      contentType: 'application/javascript',
      body: 'export { open } from "/src/lib/session.ts"',
    })
  );
  await page.route('**/link/relay.ts*', (route) =>
    route.fulfill({
      contentType: 'application/javascript',
      body: `export const loadRelay = ${relay.toString()}`,
    })
  );
  await page.goto('/#Office');
  await expect(page.getByRole('status')).toHaveText('已连接');
});

test('changing the fragment discards the old draft and queue', async ({ page }) => {
  await page.evaluate(() => window.dispatchEvent(new Event('drop-link')));
  await expect(page.getByRole('status')).toHaveText('正在重新连接');
  const input = page.locator('textarea');
  await input.fill('Queued');
  await input.press('Control+Enter');
  await input.fill('Draft');
  await page.goto('/#Home');
  await expect(page.locator('header')).toContainText('Home');
  await expect(input).toHaveValue('');
  await expect(page.locator('li')).toHaveCount(0);
  expect(await page.evaluate(() => sessionStorage.getItem('upload:'))).toBeNull();
  await input.fill('For Home');
  await input.press('Control+Enter');
  await expect(page.locator('li')).toContainText('已存到电脑');
  expect(await page.evaluate(() => sessionStorage.getItem('upload:'))).toBe('Home');
});

test('disconnect during reconnect only retries the end notification', async ({ page }) => {
  await page.evaluate(() => window.dispatchEvent(new Event('drop-link')));
  await expect(page.getByRole('status')).toHaveText('正在重新连接');
  await page.getByText('断开', { exact: true }).click();
  await expect(page.getByText('已与 Office 断开')).toBeVisible();
  await expect.poll(() => page.evaluate(() => sessionStorage.getItem('ended'))).toBe('Office');
  expect(await page.evaluate(() => sessionStorage.getItem('resumed'))).toBeNull();
  expect(await page.evaluate(() => sessionStorage.getItem('clipleaf.phone.Office'))).toBeNull();
});

test('keeps reconnecting after five failures and resumes the session', async ({ page }) => {
  await page.clock.install();
  await page.evaluate(() => {
    sessionStorage.setItem('offline', 'true');
    window.dispatchEvent(new Event('drop-link'));
  });
  await page.clock.runFor(31000);
  await expect(page.getByRole('status')).toHaveText('正在重新连接');
  expect(Number(await page.evaluate(() => sessionStorage.getItem('attempts')))).toBeGreaterThan(5);
  await page.evaluate(() => sessionStorage.removeItem('offline'));
  await page.clock.runFor(5000);
  await expect(page.getByRole('status')).toHaveText('已连接');
  expect(await page.evaluate(() => sessionStorage.getItem('resumed'))).toBe('Office');
});

test('end notifications stop after three attempts while offline', async ({ page }) => {
  await page.clock.install();
  await page.evaluate(() => {
    sessionStorage.setItem('offline', 'true');
    window.dispatchEvent(new Event('drop-link'));
  });
  await expect(page.getByRole('status')).toHaveText('正在重新连接');
  await page.getByText('断开', { exact: true }).click();
  await page.clock.runFor(15000);
  expect(await page.evaluate(() => sessionStorage.getItem('attempts'))).toBe('3');
  await expect(page.getByText('已与 Office 断开')).toBeVisible();
});

test('oversized text stays editable and oversized files do not block other files', async ({
  page,
}) => {
  const input = page.locator('textarea');
  await input.evaluate((field: HTMLTextAreaElement) => {
    field.value = '文'.repeat(349526);
    field.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await page.getByRole('button', { name: '发送', exact: true }).click();
  expect((await input.inputValue()).length).toBe(349526);
  await expect(page.getByRole('alert')).toContainText('1 MB');
  await page.locator('input[type=file]').evaluate((picker: HTMLInputElement) => {
    const large = new File([], 'large');
    Object.defineProperty(large, 'size', { value: 1024 ** 3 + 1 });
    const longName = new File([], 'x'.repeat(4097));
    Object.defineProperty(picker, 'files', { value: [large, longName, new File(['ok'], 'small')] });
    picker.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await expect(page.getByText(/1 GB/)).toBeVisible();
  await expect(page.locator('article').getByText('发送失败')).toBeVisible();
  await expect(page.locator('li').filter({ hasText: 'small' })).toContainText('已存到电脑');
  await expect(page.getByRole('button', { name: '重试' })).toHaveCount(0);
  expect(
    await page.evaluate(() => Object.keys(sessionStorage).filter((k) => k.startsWith('upload:')))
  ).toEqual(['upload:small']);
});
