import { test, expect, type Page } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock } from './quickbar-fixture';

useQuickbarMock();

test.describe('phone', () => {
  async function openPhoneSettings(page: Page) {
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.locator('#settings-tabs').getByRole('button', { name: 'Connect phone' }).click();
    return page.locator('.settings-sheet');
  }

  async function openPhoneLink(page: Page) {
    const sheet = await openPhoneSettings(page);
    await expect(sheet.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    return sheet;
  }

  function headerPhone(page: Page, name = 'iPhone') {
    return page
      .locator('.qb-header')
      .getByRole('button', { name: `Connected to ${name}`, exact: true });
  }

  function toast(page: Page, text: string) {
    return page.locator('.qb-toast-pill').filter({ hasText: text });
  }

  test('opening phone settings issues a QR code and leaving cancels it', async ({ page }) => {
    const sheet = await openPhoneLink(page);
    await expect(sheet).toContainText('Scan with your phone camera');
    await expect(sheet.getByRole('status')).toHaveText('Waiting for your phone');
    expect(await calls(page, 'start_phone_link')).toHaveLength(1);
    await page.keyboard.press('Escape');
    await expect(sheet).toHaveCount(0);
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(1);
    await expect(page.getByRole('combobox')).toBeFocused();
    await openPhoneLink(page);
    await page.getByRole('button', { name: 'Back', exact: true }).click();
    await expect(sheet).toHaveCount(0);
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(2);
    expect(await calls(page, 'start_phone_link')).toHaveLength(2);
  });

  test('hiding QuickBar closes the QR code and cancels it, also while it is created', async ({
    page,
  }) => {
    const sheet = await openPhoneLink(page);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(sheet).toHaveCount(0);
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(1);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(page.getByRole('row').first()).toBeVisible();
    await expect(sheet).toHaveCount(0);
    await page.evaluate(() => ((window as any).holdPhoneLink = true));
    await openPhoneSettings(page);
    await expect(sheet.getByRole('status')).toHaveText('Creating QR code…');
    await page.keyboard.press('Escape');
    await expect(sheet).toHaveCount(0);
    expect(await calls(page, 'cancel_phone_link')).toHaveLength(1);
    await page.evaluate(() => (window as any).releasePhoneLink());
    await expect.poll(() => calls(page, 'cancel_phone_link')).toHaveLength(2);
  });

  test('a failed QR code shows the reason and can be retried', async ({ page }) => {
    await page.evaluate(() => ((window as any).phoneLinkError = 'Relay unavailable'));
    const sheet = await openPhoneSettings(page);
    await expect(sheet.getByRole('alert')).toHaveText('Couldn’t create the QR code. Try again.');
    await expect(sheet.getByRole('img')).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Back', exact: true })).toBeVisible();
    await page.evaluate(() => ((window as any).phoneLinkError = null));
    await sheet.getByRole('button', { name: 'Try again' }).click();
    await expect(sheet.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    await expect(sheet.getByRole('alert')).toHaveCount(0);
    await page.evaluate(() => (window as any).endPhoneLink());
    await expect(sheet.getByRole('status')).toHaveText('QR code expired');
    await expect(sheet.getByRole('img')).toHaveCount(0);
    await sheet.getByRole('button', { name: 'New QR code' }).click();
    await expect(sheet.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    expect(await calls(page, 'start_phone_link')).toHaveLength(3);
  });

  test('the phone button opens settings and disconnects only on request', async ({ page }) => {
    const sheet = await openPhoneLink(page);
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(sheet).toContainText('Connected to iPhone');
    await expect(sheet.getByRole('img')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('combobox')).toBeFocused();
    const phone = headerPhone(page);
    await expect(phone).toHaveAttribute('data-tip', 'Connected to iPhone');
    expect(await calls(page, 'cancel_phone_link')).toEqual([]);
    await phone.click();
    await expect(sheet).toContainText('Connected to iPhone');
    const disconnect = sheet.getByRole('button', { name: 'Disconnect', exact: true });
    await expect(disconnect).toBeFocused();
    await page.setViewportSize({ width: 420, height: 480 });
    await expect(disconnect).toBeInViewport({ ratio: 1 });
    expect(await calls(page, 'disconnect_phone')).toEqual([]);
    await disconnect.click();
    await expect(sheet.getByRole('button', { name: 'Connect phone' })).toBeFocused();
    expect(await calls(page, 'start_phone_link')).toHaveLength(1);
    await page.keyboard.press('Escape');
    await expect(phone).toHaveCount(0);
    await expect(page.getByRole('combobox')).toBeFocused();
    await expect(page.getByRole('alertdialog')).toHaveCount(0);
    expect(await calls(page, 'disconnect_phone')).toHaveLength(1);
  });

  test('Escape, Back and hiding QuickBar preserve a connected phone', async ({ page }) => {
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    const phone = headerPhone(page);
    const sheet = page.locator('.settings-sheet');
    await phone.press('Enter');
    await expect(sheet).toContainText('Connected to iPhone');
    await page.keyboard.press('Escape');
    await expect(sheet).toHaveCount(0);
    await expect(page.getByRole('combobox')).toBeFocused();
    await phone.click();
    await page.getByRole('button', { name: 'Back', exact: true }).click();
    await expect(sheet).toHaveCount(0);
    await expect(page.getByRole('combobox')).toBeFocused();
    await phone.click();
    await expect(sheet).toContainText('Connected to iPhone');
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(sheet).toHaveCount(0);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(phone).toBeVisible();
    expect(await calls(page, 'disconnect_phone', 'start_phone_link')).toEqual([]);
  });

  test('switching settings pages leaves phone transfer connected', async ({ page }) => {
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    const sheet = await openPhoneSettings(page);
    await expect(sheet).toContainText('Connected to iPhone');
    const tabs = page.locator('#settings-tabs');
    await tabs.getByRole('button', { name: 'General' }).click();
    await expect(sheet.getByRole('button', { name: 'Disconnect' })).toHaveCount(0);
    await tabs.getByRole('button', { name: 'Connect phone' }).click();
    await expect(sheet.getByRole('button', { name: 'Disconnect' })).toBeVisible();
    await expect(sheet).toContainText('Connected to iPhone');
    expect(await calls(page, 'disconnect_phone', 'start_phone_link')).toEqual([]);
  });

  test('a phone connected elsewhere appears without a QR code or a message', async ({ page }) => {
    await page.evaluate(() => (window as any).connectPhone('Android'));
    const phone = headerPhone(page, 'Android');
    await expect(phone).toBeVisible();
    await expect(page.locator('.qb-toast-pill')).toHaveCount(0);
    await phone.click();
    await expect(page.locator('.settings-sheet')).toContainText('Connected to Android');
    expect(await calls(page, 'start_phone_link')).toEqual([]);
    await page.evaluate(() => (window as any).endPhoneLink());
    await expect(page.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(phone).toHaveCount(0);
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
      .toEqual([{ cmd: 'send_to_phone', args: { id: 'clip-0', sessionId: '1' } }]);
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
    await expect(headerPhone(page)).toBeVisible();
    expect(await calls(page, 'send_to_phone')).toEqual([]);
  });

  test('a connected phone gets items directly, from the preview too, and failures explain why', async ({
    page,
  }) => {
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(headerPhone(page)).toBeVisible();
    const send = page.locator('aside footer').getByRole('button', { name: 'Send to phone' });
    await expect(page.locator('aside footer .featured button')).toHaveCount(2);
    await expect(send).toBeVisible();
    await page.evaluate(() => ((window as any).holdSend = true));
    await send.click();
    await expect(headerPhone(page)).toHaveCount(0);
    const sending = page
      .locator('.qb-header')
      .getByRole('button', { name: 'Sending to iPhone', exact: true });
    await expect(sending).toHaveAttribute('data-tip', 'Sending to iPhone');
    await expect(sending.locator('.qb-phone-dot')).toBeVisible();
    await page.evaluate(() => (window as any).finishSend());
    await expect(toast(page, 'Sent to iPhone')).toBeVisible();
    await expect(headerPhone(page).locator('.qb-phone-dot')).not.toHaveClass(/qb-pulse/);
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

  test('progress belongs to its item and a stopped transfer never reports success', async ({
    page,
  }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.connectPhone();
      w.holdSend = true;
    });
    const row = page.locator('#clip-item-clip-0');
    await page.locator('aside footer').getByRole('button', { name: 'Send to phone' }).click();
    const progress = row.getByRole('progressbar');
    await expect(progress).toHaveAttribute('aria-valuenow', '0');
    await page.evaluate(() =>
      (window as any).emitTestEvent('phone-send-progress', ['1', 'clip-0', 47])
    );
    await expect(progress).toHaveText('47%');
    await expect(page.locator('#clip-item-clip-1').getByRole('progressbar')).toHaveCount(0);
    await row.getByRole('button', { name: 'Stop sending' }).click();
    await expect(progress).toHaveCount(0);
    await expect(toast(page, 'Sending stopped')).toBeVisible();
    await expect(toast(page, 'Sent to iPhone')).toHaveCount(0);
    expect(await calls(page, 'cancel_phone_send')).toEqual([
      { cmd: 'cancel_phone_send', args: { id: 'clip-0', sessionId: '1' } },
    ]);
  });

  async function interruptSend(page: Page) {
    await page.evaluate(() => {
      const w = window as any;
      w.connectPhone();
      w.holdSend = true;
    });
    await page.locator('aside footer').getByRole('button', { name: 'Send to phone' }).click();
    await expect.poll(() => calls(page, 'send_to_phone')).toHaveLength(1);
    await page.evaluate(() => {
      const w = window as any;
      w.endPhoneLink();
      w.holdSend = false;
      w.finishSend();
    });
    await expect(toast(page, 'Keep common actions')).toContainText('Reconnect and send');
  }

  test('disabling phone transfer removes pending retry actions', async ({ page }) => {
    await interruptSend(page);
    await page.evaluate(() =>
      (window as any).emitTestEvent('update-status', {
        config: { announcements: [], features: { phoneLink: false, deviceSync: true } },
      })
    );
    await expect(page.getByRole('button', { name: 'Reconnect and send' })).toHaveCount(0);
    await page.keyboard.press('Shift+F10');
    await expect(page.getByRole('menu')).toBeVisible();
    await expect(page.locator('#action-sendToPhone')).toHaveCount(0);
  });

  test('disconnected send reconnects and resends only the requested item', async ({ page }) => {
    await interruptSend(page);
    await page.getByRole('button', { name: 'Reconnect and send' }).click();
    await expect(
      page.getByRole('dialog', { name: 'Connect phone' }).getByRole('img')
    ).toBeVisible();
    await page.evaluate(() => (window as any).connectPhone('Android'));
    await expect(toast(page, 'Sent to Android')).toBeVisible();
    expect((await calls(page, 'send_to_phone')).map((call) => call.args.id)).toEqual([
      'clip-0',
      'clip-0',
    ]);
  });

  test('searching for phone settings keeps Enter in navigation', async ({ page }) => {
    await page.evaluate(() => (window as any).connectPhone());
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const input = page.getByPlaceholder('Search settings');
    await input.fill('iphone');
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
    await expect(input).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(page.locator('#settings-tabs [aria-current]')).toBeFocused();
    expect(await calls(page, 'disconnect_phone')).toEqual([]);
  });

  test('offline phones keep their session but are not shown as connected', async ({ page }) => {
    await page.evaluate(() => (window as any).connectPhone());
    await expect(headerPhone(page)).toBeVisible();
    await page.evaluate(() => (window as any).phoneOffline());
    const status = 'Waiting for iPhone to reconnect';
    await page.getByRole('button', { name: status }).click();
    await expect(page.locator('.settings-sheet')).toContainText(status);
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
    expect(await calls(page, 'start_phone_link')).toEqual([]);
    await page.evaluate(() => (window as any).connectPhone());
    await expect(page.locator('.settings-sheet')).toContainText('Connected to iPhone');
  });

  test('remote downloads do not follow a replacement phone with the same name', async ({
    page,
  }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.connectPhone();
      w.loadRemoteFiles();
    });
    await page.locator('#clip-item-remote-0 .clip-hit').click({ button: 'right' });
    await page.locator('#action-sendToPhone').click();
    await expect.poll(() => calls(page, 'fetch_remote_files')).toHaveLength(1);
    await page.evaluate(() => {
      const w = window as any;
      w.endPhoneLink();
      w.connectPhone();
      w.finishFiles('remote-0');
    });
    await expect(
      page.locator('aside').getByRole('button', { name: 'Copy path' }).first()
    ).toBeVisible();
    expect(await calls(page, 'send_to_phone')).toEqual([]);
    await expect(toast(page, 'Sent to iPhone')).toHaveCount(0);
    await page.locator('#clip-item-remote-0 .clip-hit').click({ button: 'right' });
    await page.locator('#action-sendToPhone').click();
    await expect(toast(page, 'Sent 1 file to iPhone. Skipped 1 folder.')).toBeVisible();
    expect(await calls(page, 'send_to_phone')).toEqual([
      { cmd: 'send_to_phone', args: { id: 'remote-0', sessionId: '2' } },
    ]);
  });

  test('send keeps the selected photo privacy setting through QR pairing', async ({ page }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.fileInfo = { 'clip-8': [{ bytes: 2048, thumbnail: w.readImage('thumb', 'clip-9') }] };
    });
    await page.locator('#clip-item-clip-8').hover();
    await page
      .locator('aside footer')
      .getByRole('button', { name: 'Remove location data' })
      .click();
    await page.keyboard.press('Control+k');
    await page.locator('#action-sendToPhone').click();
    await expect(page.getByRole('dialog').getByRole('img')).toBeVisible();
    await page.evaluate(() => (window as any).connectPhone());
    await expect
      .poll(() => calls(page, 'send_to_phone'))
      .toEqual([{ cmd: 'send_to_phone', args: { id: 'clip-8', sessionId: '1' } }]);
  });

  test('an empty settings search returns on Backspace and folded settings are searchable', async ({
    page,
  }) => {
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const search = page.getByRole('textbox', { name: 'Search settings' });
    await search.fill('recent items');
    await expect(page.locator('#hide-tray-recent')).toBeVisible();
    await search.press('Escape');
    await expect(search).toHaveValue('');
    await expect(search).toBeFocused();
    await search.press('Backspace');
    await expect(page.getByRole('combobox')).toBeFocused();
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
    await page.locator('#quickbar-search').press('Home');
    await expect(page.locator('#clip-item-folder')).toBeInViewport();
    await expect(page.locator('aside footer .featured button')).toHaveCount(1);
    await expect(
      page.locator('aside footer').getByRole('button', { name: 'Send to phone' })
    ).toHaveCount(0);
  });

  test('screenshots cover the QR code in light and dark themes', async ({ page }, info) => {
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
    });
    await expect(page.locator('html')).not.toHaveClass(/dark/);
  });

  test('Chinese QR code, connected phone and settings', async ({ page }, info) => {
    await page.evaluate(() => {
      const w = window as any;
      w.locale = 'zh-CN';
      w.emitTestEvent('settings-changed');
    });
    await expect(page.locator('#quickbar-search')).toHaveAttribute('placeholder', /搜索/);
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
      .locator('.qb-header')
      .getByRole('button', { name: '已连接 iPhone', exact: true });
    await expect(phone).toBeVisible();
    await expect(page.locator('.qb-toast-pill').filter({ hasText: '已发到 iPhone' })).toBeVisible();
    await page.locator('#clip-item-clip-2').hover();
    await expect(
      page.locator('aside footer').getByRole('button', { name: '发到手机' })
    ).toBeVisible();
    await page.screenshot({ path: info.outputPath('phone-header.png'), animations: 'disabled' });
    await phone.hover();
    await expect(phone).toHaveAttribute('data-tip', '已连接 iPhone');
    await page.locator('.qb-header').screenshot({
      path: info.outputPath('phone-header-hover.png'),
      animations: 'disabled',
    });
    await phone.click();
    await expect(page.getByRole('button', { name: '断开', exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath('phone-settings.png'), animations: 'disabled' });
    await page.keyboard.press('Escape');
    await page.evaluate(() => {
      localStorage.setItem('theme', 'dark');
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }));
    });
    await expect(page.locator('html')).toHaveClass(/dark/);
    await page.mouse.move(10, 10);
    await page.screenshot({
      path: info.outputPath('phone-header-dark.png'),
      animations: 'disabled',
    });
  });
});
