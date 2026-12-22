import { test, expect, type Page } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock } from './quickbar-fixture';

useQuickbarMock();

test.describe('phone', () => {
  async function openPhoneLink(page: Page) {
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await page.getByRole('menuitem', { name: 'Connect phone' }).click();
    const dialog = page.getByRole('dialog', { name: 'Connect phone' });
    await expect(dialog.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    return dialog;
  }

  function footerPhone(page: Page, name = 'iPhone') {
    return page
      .locator('.qb-footer')
      .getByRole('button', { name: `Connected to ${name}`, exact: true });
  }

  function toast(page: Page, text: string) {
    return page.locator('.qb-toast-pill').filter({ hasText: text });
  }

  test('the gear menu shows a QR code and closing it cancels the code', async ({ page }) => {
    const dialog = await openPhoneLink(page);
    await expect(dialog).toContainText('Scan with your phone camera');
    await expect(dialog.getByRole('status')).toHaveText('Waiting for your phone');
    expect(await calls(page, 'start_phone_link')).toHaveLength(1);
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(1);
    await expect(page.getByRole('combobox')).toBeFocused();
    await openPhoneLink(page);
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    await expect(dialog).toHaveCount(0);
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(2);
    expect(await calls(page, 'start_phone_link')).toHaveLength(2);
  });

  test('hiding QuickBar closes the QR code and cancels it, also while it is created', async ({
    page,
  }) => {
    const dialog = await openPhoneLink(page);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(dialog).toHaveCount(0);
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(1);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(page.getByRole('row').first()).toBeVisible();
    await expect(dialog).toHaveCount(0);
    await page.evaluate(() => ((window as any).holdPhoneLink = true));
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await page.getByRole('menuitem', { name: 'Connect phone' }).click();
    await expect(dialog.getByRole('status')).toHaveText('Creating QR code…');
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    expect(await calls(page, 'cancel_phone_link')).toHaveLength(1);
    await page.evaluate(() => (window as any).releasePhoneLink());
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(2);
  });

  test('a failed QR code shows the reason and can be retried', async ({ page }) => {
    await page.evaluate(() => ((window as any).phoneLinkError = 'Relay unavailable'));
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await page.getByRole('menuitem', { name: 'Connect phone' }).click();
    const dialog = page.getByRole('dialog', { name: 'Connect phone' });
    await expect(dialog.getByRole('alert')).toHaveText('Couldn’t create the QR code. Try again.');
    await expect(dialog.getByRole('img')).toHaveCount(0);
    await expect(dialog.getByRole('button', { name: 'Close' })).toBeVisible();
    await page.evaluate(() => ((window as any).phoneLinkError = null));
    await dialog.getByRole('button', { name: 'Try again' }).click();
    await expect(dialog.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    await expect(dialog.getByRole('alert')).toHaveCount(0);
    await page.evaluate(() => (window as any).endPhoneLink());
    await expect(dialog.getByRole('status')).toHaveText('QR code expired');
    await expect(dialog.getByRole('img')).toHaveCount(0);
    await dialog.getByRole('button', { name: 'New QR code' }).click();
    await expect(dialog.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    expect(await calls(page, 'start_phone_link')).toHaveLength(3);
  });

  test('the footer phone disconnects only when its menu item is chosen', async ({ page }) => {
    const dialog = await openPhoneLink(page);
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(dialog).toHaveCount(0);
    await expect(toast(page, 'Connected to iPhone')).toBeVisible();
    await expect(page.getByRole('combobox')).toBeFocused();
    const phone = footerPhone(page);
    await expect(phone).toHaveAttribute('title', 'Connected to iPhone');
    await expect(phone).toHaveAttribute('aria-haspopup', 'menu');
    await expect(phone).toHaveAttribute('aria-expanded', 'false');
    expect(await calls(page, 'cancel_phone_link')).toEqual([]);
    await phone.click();
    await expect(phone).toHaveAttribute('aria-expanded', 'true');
    const menu = page.getByRole('menu', { name: 'Phone' });
    await expect(menu).toBeFocused();
    await expect(menu.getByRole('menuitem')).toHaveText(['Disconnect iPhone']);
    await expect(menu.locator('#action-disconnectPhone svg')).toBeVisible();
    await page.setViewportSize({ width: 420, height: 480 });
    await expect(menu).toBeInViewport({ ratio: 1 });
    const icon = (await phone.boundingBox())!;
    const panel = (await menu.boundingBox())!;
    expect(panel.y + panel.height).toBeLessThanOrEqual(icon.y);
    expect(panel.x + panel.width).toBeCloseTo(icon.x + icon.width, 0);
    expect(await calls(page, 'disconnect_phone')).toEqual([]);
    await menu.getByRole('menuitem').click();
    await expect(menu).toHaveCount(0);
    await expect(phone).toHaveCount(0);
    await expect(page.getByRole('combobox')).toBeFocused();
    await expect(page.getByRole('alertdialog')).toHaveCount(0);
    expect(await calls(page, 'disconnect_phone')).toHaveLength(1);
    await page.getByRole('button', { name: 'Settings and more' }).click();
    await expect(page.getByRole('menuitem', { name: 'Connect phone' })).toBeVisible();
  });

  test('the phone menu closes on Escape, a second click, an outside click or hiding QuickBar', async ({
    page,
  }) => {
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    const phone = footerPhone(page);
    const menu = page.getByRole('menu');
    await phone.press('Enter');
    await expect(menu).toHaveAttribute('aria-activedescendant', 'action-disconnectPhone');
    await page.keyboard.press('Escape');
    await expect(menu).toHaveCount(0);
    await expect(phone).toHaveAttribute('aria-expanded', 'false');
    await expect(page.getByRole('combobox')).toBeFocused();
    await phone.click();
    await expect(menu).toBeFocused();
    await phone.click();
    await expect(menu).toHaveCount(0);
    await expect(page.getByRole('combobox')).toBeFocused();
    await phone.click();
    await expect(menu).toBeFocused();
    await page.mouse.click(30, 30);
    await expect(menu).toHaveCount(0);
    await expect(page.getByRole('combobox')).toBeFocused();
    await phone.click();
    await expect(menu).toBeFocused();
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(page.locator('[role=menu]')).toHaveCount(0);
    await expect(phone).toHaveAttribute('aria-expanded', 'false');
    expect(await calls(page, 'disconnect_phone')).toEqual([]);
  });

  test('the phone and gear buttons switch menus without disconnecting', async ({ page }) => {
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    const phone = footerPhone(page);
    const gear = page.getByRole('button', { name: 'Settings and more' });
    const menu = page.getByRole('menu');
    await phone.click();
    await expect(menu).toHaveAccessibleName('Phone');
    await gear.click();
    await expect(menu).toHaveAccessibleName('Settings and more');
    await expect(phone).toHaveAttribute('aria-expanded', 'false');
    await expect(gear).toHaveAttribute('aria-expanded', 'true');
    await expect(menu.getByRole('menuitem', { name: 'Disconnect iPhone' })).toBeVisible();
    await expect(menu.getByRole('menuitem', { name: 'Connect phone' })).toHaveCount(0);
    await phone.click();
    await expect(menu).toHaveAccessibleName('Phone');
    await expect(menu).toBeFocused();
    await expect(gear).toHaveAttribute('aria-expanded', 'false');
    await expect(phone).toHaveAttribute('aria-expanded', 'true');
    expect(await calls(page, 'disconnect_phone')).toEqual([]);
  });

  test('a phone connected elsewhere appears without a QR code or a message', async ({ page }) => {
    await page.evaluate(() => (window as any).connectPhone('Android'));
    await expect(footerPhone(page, 'Android')).toBeVisible();
    await expect(page.locator('.qb-toast-pill')).toHaveCount(0);
    await footerPhone(page, 'Android').click();
    await expect(page.getByRole('menuitem', { name: 'Disconnect Android' })).toBeVisible();
    await page.evaluate(() => (window as any).endPhoneLink());
    await expect(footerPhone(page, 'Android')).toHaveCount(0);
    await expect(page.getByRole('menu')).toHaveCount(0);
    await expect(page.getByRole('combobox')).toBeFocused();
    expect(await calls(page, 'disconnect_phone')).toEqual([]);
  });

  test('sending without a phone shows the QR code and sends after connecting', async ({ page }) => {
    await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Send to phone' }).click();
    const dialog = page.getByRole('dialog', { name: 'Connect phone' });
    await expect(dialog).toContainText('This item is sent once it connects.');
    await expect(dialog.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    expect(await calls(page, 'send_to_phone')).toEqual([]);
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(dialog).toHaveCount(0);
    await expect
      .poll(() => calls(page, 'send_to_phone'))
      .toEqual([{ cmd: 'send_to_phone', args: { id: 'clip-0' } }]);
    await expect(toast(page, 'Sent to iPhone')).toBeVisible();
    expect(await calls(page, 'paste_clip', 'cancel_phone_link')).toEqual([]);
  });

  test('closing the QR code drops the item waiting to be sent', async ({ page }) => {
    await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Send to phone' }).click();
    const dialog = page.getByRole('dialog', { name: 'Connect phone' });
    await expect(dialog.getByRole('img')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(footerPhone(page)).toBeVisible();
    expect(await calls(page, 'send_to_phone')).toEqual([]);
  });

  test('a connected phone gets items directly, from the preview too, and failures explain why', async ({
    page,
  }) => {
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(footerPhone(page)).toBeVisible();
    const send = page.locator('aside footer').getByRole('button', { name: 'Send to phone' });
    await expect(page.locator('aside footer .featured button')).toHaveCount(2);
    await expect(send).toBeVisible();
    await page.evaluate(() => ((window as any).holdSend = true));
    await send.click();
    await expect(footerPhone(page)).toHaveCount(0);
    const sending = page
      .locator('.qb-footer')
      .getByRole('button', { name: 'Sending to iPhone', exact: true });
    await expect(sending).toHaveAttribute('title', 'Sending to iPhone');
    await expect(sending.locator('.qb-phone-dot')).toHaveClass(/qb-pulse/);
    await page.evaluate(() => (window as any).finishSend());
    await expect(toast(page, 'Sent to iPhone')).toBeVisible();
    await expect(footerPhone(page).locator('.qb-phone-dot')).not.toHaveClass(/qb-pulse/);
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await page.evaluate(() => ((window as any).holdSend = false));
    for (const [error, message] of [
      ['Phone disconnected', 'Your phone is disconnected. Connect it again.'],
      ['Too large', 'This item is too large to send to your phone.'],
      ['No files', 'This item can’t be sent to your phone.'],
      ['Phone transfer failed', 'Couldn’t send to your phone. Try again.'],
    ]) {
      await page.evaluate((value) => ((window as any).sendError = value), error);
      await page.locator('#clip-item-clip-2 .clip-hit').click({ button: 'right' });
      await page.getByRole('menuitem', { name: 'Send to phone' }).click();
      await expect(toast(page, message)).toBeVisible();
    }
    expect((await calls(page, 'send_to_phone')).map((call) => call.args.id)).toEqual([
      'clip-0',
      'clip-2',
      'clip-2',
      'clip-2',
      'clip-2',
    ]);
    await expect(page.getByRole('dialog')).toHaveCount(0);
  });

  test('records with only folders cannot be sent but single files can', async ({ page }) => {
    await page.evaluate(() => (window as any).loadFolder());
    await expect(page.locator('#clip-item-folder')).toBeVisible();
    await page.locator('#clip-item-folder .clip-hit').click({ button: 'right' });
    await expect(page.locator('#action-paths')).toBeVisible();
    await expect(page.locator('#action-sendToPhone')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await page.locator('#clip-item-clip-8 .clip-hit').click({ button: 'right' });
    await expect(page.locator('#action-paths')).toBeVisible();
    await expect(page.locator('#action-sendToPhone')).toBeVisible();
    await page.keyboard.press('Escape');
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await page.locator('#clip-item-folder').hover();
    await expect(page.locator('aside footer .featured button')).toHaveCount(1);
    await expect(
      page.locator('aside footer').getByRole('button', { name: 'Send to phone' })
    ).toHaveCount(0);
  });

  test('screenshots cover the QR code in light, dark and Chinese, and the footer phone', async ({
    page,
  }, info) => {
    const dialog = await openPhoneLink(page);
    await page.screenshot({ path: info.outputPath('phone-qr-light.png'), animations: 'disabled' });
    await page.evaluate(() => {
      localStorage.setItem('theme', 'dark');
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }));
    });
    await expect(page.locator('html')).toHaveClass(/dark/);
    await page.screenshot({ path: info.outputPath('phone-qr-dark.png'), animations: 'disabled' });
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await page.evaluate(() => {
      localStorage.setItem('theme', 'light');
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'light' }));
      const w = window as any;
      w.locale = 'zh-CN';
      w.emitTestEvent('settings-changed');
    });
    await expect(page.locator('html')).not.toHaveClass(/dark/);
    await page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' });
    await page.getByRole('menuitem', { name: '发到手机' }).click();
    const zh = page.getByRole('dialog', { name: '连接手机' });
    await expect(zh).toContainText('用手机相机扫码，连上后自动发送这条内容');
    await expect(zh.getByRole('img')).toBeVisible();
    await page.setViewportSize({ width: 420, height: 480 });
    await page.screenshot({ path: info.outputPath('phone-qr-zh.png'), animations: 'disabled' });
    await page.setViewportSize({ width: 820, height: 600 });
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(zh).toHaveCount(0);
    const phone = page
      .locator('.qb-footer')
      .getByRole('button', { name: '已连接 iPhone', exact: true });
    await expect(phone).toBeVisible();
    await expect(page.locator('.qb-toast-pill').filter({ hasText: '已发到 iPhone' })).toBeVisible();
    await page.locator('#clip-item-clip-2').hover();
    await expect(
      page.locator('aside footer').getByRole('button', { name: '发到手机' })
    ).toBeVisible();
    await page.screenshot({ path: info.outputPath('phone-footer.png'), animations: 'disabled' });
    await phone.hover();
    await expect(phone).toHaveAttribute('title', '已连接 iPhone');
    await page.locator('.qb-footer').screenshot({
      path: info.outputPath('phone-footer-hover.png'),
      animations: 'disabled',
    });
    await phone.click();
    await expect(page.getByRole('menuitem', { name: '断开 iPhone' })).toBeVisible();
    await page.screenshot({ path: info.outputPath('phone-menu.png'), animations: 'disabled' });
    await page.keyboard.press('Escape');
    await page.evaluate(() => {
      localStorage.setItem('theme', 'dark');
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }));
    });
    await expect(page.locator('html')).toHaveClass(/dark/);
    await page.mouse.move(10, 10);
    await page.screenshot({
      path: info.outputPath('phone-footer-dark.png'),
      animations: 'disabled',
    });
  });
});
