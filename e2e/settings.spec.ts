import { expect, test } from '@playwright/test';
import { calls, useTauriMock } from './tauri-mock';

useTauriMock('settings', () => {
  const w = window as any;
  w.failLoad = false;
  w.failSave = false;
  w.settings = {
    globalShortcut: 'CommandOrControl+Shift+V',
    pinnedShortcut: null,
    autoPaste: true,
    pasteFormat: 'original',
    ignoreConcealed: true,
    maxHistoryItems: 321,
    historyRetentionDays: 0,
    trayTextLength: 70,
    trayLabelsOnly: false,
    hideTrayRecent: false,
    maxPinnedInTray: 5,
    maxRecentInTray: 20,
    customDataPath: '/qa/data',
    enableAutostart: false,
    locale: 'en',
    ignoredApps: [],
    skipSecrets: true,
    maxTextBytes: 2000000,
    maxImageDimension: 4096,
    capturePaused: true,
    onboardingCompleted: true,
    autoCheckUpdates: true,
    shareUsageStats: true,
    trayClickOpensQuickbar: false,
    cleanTrackingLinks: false,
    trackingExcludedDomains: [],
  };
  w.update = {
    available: false,
    currentVersion: '2.5.3',
    latestVersion: null,
    body: null,
    date: null,
    readyToRestart: false,
    progress: null,
  };
  return async (cmd: string, args: any) => {
    if (cmd === 'disable_global_shortcut' && w.holdDisable)
      return new Promise<void>((resolve) => {
        w.finishDisable = resolve;
      });
    if (cmd === 'get_settings') {
      if (w.failLoad) throw new Error('load unavailable');
      return structuredClone(w.settings);
    }
    if (cmd === 'check_accessibility_permission') return w.hasAccess ?? false;
    if (cmd === 'pick_ignored_app') return 'Notes';
    if (cmd === 'get_current_data_path') {
      if (w.failDataPath) throw new Error('data path unavailable');
      return '/qa/data';
    }
    if (cmd === 'open_folder' && w.failOpenFolder) throw new Error('folder unavailable');
    if (cmd === 'plugin:dialog|open') return '/qa/new-data';
    if (cmd === 'count_expired_clips') return 2;
    if (cmd === 'get_storage_usage') return { total: 3, pinned: 1, images: 0, databaseBytes: 4096 };
    if (cmd === 'list_old_backups') return w.backups ?? [];
    if (cmd === 'delete_old_backups') w.backups = [];
    if (cmd === 'get_update_status') return w.update;
    if (cmd === 'install_update') {
      w.update = { ...w.update, progress: null, readyToRestart: true };
      return null;
    }
    if (cmd === 'update_settings') {
      if (w.holdSave) {
        w.holdSave = false;
        await new Promise<void>((resolve) => {
          w.finishSave = resolve;
        });
      }
      if (w.failSave) throw new Error('save unavailable');
      return {
        settings: args.settings ?? {
          ...w.settings,
          historyRetentionDays: 0,
          pinnedShortcut: null,
        },
        warning: null,
      };
    }
    return null;
  };
});

test('failed settings load cannot expose or save invented defaults; retry reads backend', async ({
  page,
}) => {
  await page.addInitScript(() => {
    (window as any).failLoad = true;
  });
  await page.goto('/');
  await expect(page.getByRole('group', { name: 'Open favorites' })).toHaveCount(0);
  await page.evaluate(() => {
    (window as any).failLoad = false;
  });
  await page.getByRole('button', { name: '重新检查', exact: true }).click();
  await expect(page.getByRole('group', { name: 'Open favorites' })).toBeVisible();
  await page.waitForTimeout(500);
  expect(await calls(page, 'update_settings')).toEqual([]);
});

test('resetting the QuickBar position leaves other settings alone', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Restore default position' }).click();
  await expect(page.getByText('QuickBar position reset')).toBeVisible();
  expect(await calls(page, 'reset_quickbar_position')).toHaveLength(1);
  expect(await calls(page, 'reset_settings', 'update_settings')).toEqual([]);
});

test('changes save automatically and a rejected save reverts the control', async ({ page }) => {
  await page.goto('/');
  const autostart = page.locator('#enable-autostart');
  await autostart.check();
  await expect
    .poll(async () =>
      (await calls(page, 'update_settings')).map((c) => c.args.settings.enableAutostart)
    )
    .toEqual([true]);
  await expect(
    page.getByRole('status').filter({ hasText: 'Changes are saved automatically' })
  ).toBeVisible();

  await page.evaluate(() => {
    (window as any).failSave = true;
  });
  await autostart.uncheck();
  await expect(page.getByText('Failed to save', { exact: true })).toBeVisible();
  await expect(autostart).toBeChecked();
});

test('reset delegates defaults to backend and keeps the saved value on failure', async ({
  page,
}) => {
  await page.goto('/');
  const shortcut = page.getByRole('group', { name: 'Open favorites' });
  await shortcut.getByRole('button', { name: 'Set', exact: true }).click();
  await page.keyboard.press('Control+Shift+p');
  await expect.poll(async () => (await calls(page, 'update_settings')).length).toBe(1);
  await page.evaluate(() => {
    (window as any).failSave = true;
  });
  await page.getByRole('button', { name: 'Reset', exact: true }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Reset', exact: true }).click();
  await expect(page.getByText('Failed to save', { exact: true })).toBeVisible();
  await expect(shortcut.getByText('P', { exact: true })).toBeVisible();
  await page.evaluate(() => {
    (window as any).failSave = false;
  });
  await page.getByRole('button', { name: 'Reset', exact: true }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Reset', exact: true }).click();
  await expect(shortcut.getByText('Not set')).toBeVisible();
  expect((await calls(page, 'update_settings'))[0].args.settings.pinnedShortcut).toMatch(
    /^(CommandOrControl|Control)\+Shift\+P$/
  );
  expect((await calls(page, 'update_settings')).slice(1).map((c) => c.args)).toEqual([
    { settings: null },
    { settings: null },
  ]);
});

test('data path errors allow retry and folder errors are shown', async ({ page }) => {
  await page.addInitScript(() => {
    (window as any).failDataPath = true;
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('Could not read the storage location');
  const openFolder = page.getByRole('button', { name: 'Open folder', exact: true });
  await expect(openFolder).toBeDisabled();
  await page.evaluate(() => {
    (window as any).failDataPath = false;
    (window as any).failOpenFolder = true;
  });
  await page.getByRole('button', { name: 'Re-check', exact: true }).click();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(page.getByText('/qa/data', { exact: true })).toBeVisible();
  await openFolder.click();
  await expect(page.getByText('Could not open the folder')).toBeVisible();
});

test('old backup controls appear only when backups exist', async ({ page }) => {
  await page.addInitScript(() => {
    (window as any).backups = [{ name: 'history.db.old', bytes: 128 }];
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await expect(page.getByText('history.db.old')).toBeVisible();
  await expect(page.getByText(/They may contain deleted content/)).toBeVisible();
  await page.getByRole('button', { name: 'Delete old backups' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Delete old backups' })).toHaveCount(0);
  await expect(page.getByText('Old backup files', { exact: true })).toHaveCount(0);
});

for (const platform of ['Mac', 'Windows', 'Linux']) {
  test(`app exclusions on ${platform}`, async ({ page }) => {
    await page.addInitScript((value) => {
      Object.defineProperty(navigator, 'userAgent', { get: () => value });
    }, platform);
    await page.goto('/');
    await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
    const app = page.getByPlaceholder('App name, e.g. 1Password');
    if (platform === 'Mac') {
      await app.fill('wei');
      await app.dispatchEvent('keydown', { key: 'Enter', isComposing: true, keyCode: 229 });
      await expect(app).toHaveValue('wei');
      await app.fill('Mail');
      await app.press('Enter');
      await page.getByRole('button', { name: 'Choose app…' }).click();
      await expect
        .poll(async () => (await calls(page, 'update_settings')).at(-1)?.args.settings.ignoredApps)
        .toEqual(['Mail', 'Notes']);
    } else {
      await expect(app).toHaveCount(0);
    }
  });
}

test('size inputs keep typed values and invalid fields are not saved', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'userAgent', { get: () => 'Linux' });
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  const textSize = page.locator('#max-text-bytes');
  const imageSize = page.locator('#max-image-dimension');
  await textSize.fill('51');
  await textSize.press('Tab');
  await expect(textSize).toHaveValue('51');
  await expect(textSize).toHaveAttribute('aria-invalid', 'true');
  await expect(textSize).toHaveAccessibleDescription('Enter a value from 0.004096 to 50 MB.');
  expect(await calls(page, 'update_settings')).toEqual([]);
  await textSize.fill('1.5');
  await textSize.press('Tab');
  await imageSize.fill('');
  await imageSize.press('Tab');
  await expect
    .poll(async () =>
      (await calls(page, 'update_settings')).map((c) => c.args.settings.maxTextBytes)
    )
    .toEqual([1500000]);
  await expect(imageSize).toHaveAttribute('aria-invalid', 'true');
  await expect(imageSize).toHaveAccessibleDescription(
    'Enter 512–16384, or 0 to keep the original size.'
  );
  await imageSize.fill('0');
  await expect(imageSize).toHaveValue('0');
  await imageSize.press('Tab');
  await expect
    .poll(
      async () => (await calls(page, 'update_settings')).at(-1)?.args.settings.maxImageDimension
    )
    .toBe(0);
});

test('image size enforces the backend bounds and uses the app language', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Appearance', exact: true }).click();
  await page.getByText('简体中文', { exact: true }).click();
  await page.getByRole('button', { name: '剪贴板', exact: true }).click();
  await page.clock.install();
  const imageSize = page.locator('#max-image-dimension');
  const saves = () => calls(page, 'update_settings');
  const before = (await saves()).length;
  for (const value of ['256', '1', '511', '-1', '512.5', '16385']) {
    await imageSize.fill(value);
    await imageSize.press('Tab');
    await expect(imageSize).toHaveValue(value);
    await expect(imageSize).toHaveAccessibleDescription('请输入 512～16384，或输入 0 保留原尺寸。');
    await page.clock.runFor(500);
    expect(await saves()).toHaveLength(before);
  }
  for (const value of [512, 16384, 0]) {
    await imageSize.fill(String(value));
    await imageSize.press('Tab');
    await expect(imageSize).toHaveAttribute('aria-invalid', 'false');
    await page.clock.runFor(500);
    await expect
      .poll(async () => (await saves()).at(-1)?.args.settings.maxImageDimension)
      .toBe(value);
  }
});

test('shortcut recording ignores a modifier alone and records the main key', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Change', exact: true }).click();
  await page.keyboard.down('Control');
  await expect(page.getByRole('button', { name: 'Cancel', exact: true })).toBeVisible();
  await page.keyboard.press('k');
  await page.keyboard.up('Control');
  await expect(page.getByRole('button', { name: 'Change', exact: true })).toBeVisible();
  await expect(
    page.getByRole('group', { name: 'Open ClipLeaf' }).getByText('K', { exact: true })
  ).toBeVisible();
});

test('ordinary keys keep the recorder open and a function key works on its own', async ({
  page,
}) => {
  await page.goto('/');
  const favorites = page.getByRole('group', { name: 'Open favorites' });
  await favorites.getByRole('button', { name: 'Set', exact: true }).click();
  for (const key of ['a', 'Shift+Q', 'Space', 'Enter']) {
    await page.keyboard.press(key);
    await expect(favorites.getByText(/Hold Ctrl, Alt/)).toBeVisible();
  }
  expect(await calls(page, 'update_settings', 'enable_global_shortcut')).toEqual([]);
  await page.keyboard.press('F12');
  await expect(favorites.getByText('F12', { exact: true })).toBeVisible();
  await expect
    .poll(async () => (await calls(page, 'update_settings'))[0]?.args.settings.pinnedShortcut)
    .toBe('F12');
});

test('leaving settings restores shortcuts even while disable is pending', async ({ page }) => {
  await page.goto('/');
  await page.evaluate(() => {
    (window as any).holdDisable = true;
  });
  await page.getByRole('button', { name: 'Change', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Cancel', exact: true })).toBeVisible();
  await page.evaluate(async () => {
    await (window as any).__TAURI_INTERNALS__.invoke('plugin:event|emit', {
      event: 'settings-hidden',
    });
  });
  expect(
    await page.evaluate(() =>
      (window as any).calls.some((c: any) => c.cmd === 'enable_global_shortcut')
    )
  ).toBe(false);
  await page.evaluate(() => (window as any).finishDisable());
  await expect.poll(async () => (await calls(page, 'enable_global_shortcut')).length).toBe(1);
  await expect(page.getByRole('button', { name: 'Change', exact: true })).toBeVisible();
});

test('native hidden event and blur restore a recording only once', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Change', exact: true }).click();
  await page.evaluate(async () => {
    await (window as any).__TAURI_INTERNALS__.invoke('plugin:event|emit', {
      event: 'settings-hidden',
    });
    window.dispatchEvent(new Event('blur'));
  });
  await expect.poll(async () => (await calls(page, 'enable_global_shortcut')).length).toBe(1);
});

test('native radios support arrow navigation and saved locale updates document language', async ({
  page,
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Appearance', exact: true }).click();
  const english = page.getByRole('radio', { name: 'English', exact: true });
  await english.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(page.getByRole('radio', { name: '简体中文', exact: true })).toBeChecked();
  await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN');
});

test('destructive confirmation focuses Cancel and Escape cancels', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Reset', exact: true }).click();
  const dialog = page.getByRole('alertdialog');
  await expect(dialog.getByRole('button', { name: 'Cancel', exact: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(await calls(page, 'update_settings')).toEqual([]);
});

test('migration dialog focuses Cancel and Escape cancels', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await page.getByRole('button', { name: 'Change location', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Confirm data migration' });
  await expect(dialog.getByRole('button', { name: 'Cancel', exact: true })).toBeFocused();
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).focus();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(
    await page.evaluate(() =>
      (window as any).calls.some((c: any) => c.cmd === 'migrate_data_location')
    )
  ).toBe(false);
});

test('settings-open-tab switches the visible page', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('#enable-autostart')).toBeVisible();
  await page.evaluate(async () => {
    await (window as any).__TAURI_INTERNALS__.invoke('plugin:event|emit', {
      event: 'settings-open-tab',
      payload: 'about',
    });
  });
  await expect(page.locator('#auto-check-updates')).toBeVisible();
});

test('retention changes confirm expiration before updating settings', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  const select = page.locator('#history-retention');
  await expect(select).toHaveValue('0');
  await select.selectOption('7');
  const dialog = page.getByRole('alertdialog');
  await expect(dialog).toContainText('2 non-favorite');
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(select).toHaveValue('0');
  await select.selectOption('1');
  await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(select).toHaveValue('1');
  await expect
    .poll(async () =>
      (await calls(page, 'update_settings')).map((c) => c.args.settings.historyRetentionDays)
    )
    .toEqual([1]);
});

test('history limit validates on commit and confirms deletions before saving', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  const limit = page.locator('#max-items');
  for (const invalid of ['0', '10001', '1.5', '']) {
    await limit.fill(invalid);
    await limit.press('Tab');
    await expect(limit).toHaveAccessibleDescription('Enter a whole number from 1 to 10000.');
  }
  await limit.fill('1');
  await page.waitForTimeout(500);
  expect(await calls(page, 'update_settings')).toEqual([]);

  await limit.press('Tab');
  const dialog = page.getByRole('alertdialog');
  await expect(dialog).toContainText('The oldest 1 non-favorite items will be deleted now.');
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(limit).toHaveValue('321');
  await page.waitForTimeout(500);
  expect(await calls(page, 'update_settings')).toEqual([]);

  await limit.fill('1');
  await limit.press('Enter');
  await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect
    .poll(async () =>
      (await calls(page, 'update_settings')).map((c) => c.args.settings.maxHistoryItems)
    )
    .toEqual([1]);
  await page.getByRole('button', { name: '500', exact: true }).click();
  await expect(limit).toHaveValue('500');
  await expect
    .poll(async () => (await calls(page, 'update_settings')).at(-1)?.args.settings.maxHistoryItems)
    .toBe(500);
});

test('a reset confirmed while a save is in flight runs after it', async ({ page }) => {
  await page.goto('/');
  await page.evaluate(() => {
    (window as any).holdSave = true;
  });
  await page.locator('#enable-autostart').check();
  await expect.poll(async () => (await calls(page, 'update_settings')).length).toBe(1);
  await page.getByRole('button', { name: 'Reset', exact: true }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Reset', exact: true }).click();
  await page.evaluate(() => (window as any).finishSave());
  await expect
    .poll(async () => (await calls(page, 'update_settings')).map((c) => c.args.settings === null))
    .toEqual([false, true]);
});

test('usage statistics can be disabled without turning off update checks', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const toggle = page.getByRole('switch', { name: 'Share usage statistics' });
  await expect(toggle).toBeChecked();
  await toggle.click();
  await expect
    .poll(async () => (await calls(page, 'update_settings')).at(-1)?.args.settings.shareUsageStats)
    .toBe(false);
  await expect(page.locator('#auto-check-updates')).toBeChecked();
});

test('About removes expired announcements while the page stays open', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'About', exact: true }).click();
  await expect(page.getByText('v2.5.3', { exact: true })).toBeVisible();
  await page.clock.install();
  await page.evaluate(() => {
    const w = window as any;
    const announcements = [
      {
        id: 'news',
        rollout: 100,
        title: { en: 'Service notice', 'zh-CN': '服务公告' },
        startsAt: new Date(Date.now() + 30_000).toISOString(),
        expiresAt: new Date(Date.now() + 60_000).toISOString(),
      },
      { id: 'general', rollout: 100, title: { en: 'General notice', 'zh-CN': '普通公告' } },
    ];
    const config = { announcements, features: { phoneLink: false, deviceSync: false } };
    w.emitTestEvent('update-status', { ...w.update, config });
  });
  const notice = page.getByText('Service notice');
  const general = page.getByText('General notice');
  const shown = async () =>
    (await calls(page, 'record_usage'))
      .filter(({ args }) => args.event === 'noticeShown')
      .map(({ args }) => args.id);
  await expect(general).toBeVisible();
  await expect.poll(shown).toEqual(['general']);
  await expect(notice).toHaveCount(0);
  await page.clock.fastForward(31_000);
  await expect(notice).toBeVisible();
  await expect(general).toHaveCount(0);
  await expect.poll(shown).toEqual(['general', 'news']);
  await page.clock.fastForward(30_000);
  await expect(notice).toHaveCount(0);
  await expect(general).toBeVisible();
  await page.evaluate(() => (window as any).emitTestEvent('settings-hidden'));
  await expect(general).toHaveCount(0);
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(general).toBeVisible();
});

test('an installed update keeps the restart button after switching tabs', async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.update = { ...w.update, available: true, latestVersion: '2.6.0' };
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'About', exact: true }).click();
  await page.getByRole('button', { name: 'Install update', exact: true }).click();
  const restart = page.getByRole('button', { name: 'Restart now', exact: true });
  await expect(restart).toBeVisible();
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByRole('button', { name: 'About', exact: true }).click();
  await expect(restart).toBeVisible();
  await expect(page.getByRole('button', { name: 'Install update', exact: true })).toHaveCount(0);
});

test('tabs restore their own scroll position and a shortcut conflict opens the requested recorder', async ({
  page,
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  const content = page.locator('main');
  await content.evaluate((main) => (main.scrollTop = 500));
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await expect.poll(() => content.evaluate((main) => main.scrollTop)).toBe(0);
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  await expect.poll(() => content.evaluate((main) => main.scrollTop)).toBe(500);
  await page.evaluate(() => (window as any).emitTestEvent('settings-open-tab', 'pinnedShortcut'));
  await expect(
    page.getByRole('group', { name: 'Open favorites' }).getByRole('button', { name: 'Cancel' })
  ).toBeFocused();
  await page.keyboard.press('Escape');
  await expect.poll(async () => (await calls(page, 'enable_global_shortcut')).length).toBe(1);
});

test('QuickBar privacy changes preserve local edits without enabling automatic paste again', async ({
  page,
}) => {
  await page.addInitScript(() =>
    Object.defineProperty(navigator, 'userAgent', { get: () => 'Mac' })
  );
  await page.goto('/');
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Open System Settings' })).toBeVisible();
  await page.clock.install();
  await page.locator('#skip-secrets').uncheck();
  await page.evaluate(() => {
    const w = window as any;
    w.settings.ignoredApps = ['Notes'];
    w.settings.autoPaste = false;
    w.emitTestEvent('settings-changed');
  });
  await expect(page.getByText('Notes', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Open System Settings' })).toHaveCount(0);
  await expect(page.locator('#auto-paste')).not.toBeChecked();
  await page.clock.runFor(500);
  await expect
    .poll(async () => (await calls(page, 'update_settings')).at(-1)?.args.settings)
    .toMatchObject({
      autoPaste: false,
      ignoredApps: ['Notes'],
      skipSecrets: false,
    });
});

test('returning to About restores a pending download with known or unknown total size', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.update = {
      ...w.update,
      available: true,
      latestVersion: '2.6.0',
      progress: { downloaded: 700, total: 1000 },
    };
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'About', exact: true }).click();
  await expect(page.getByText('Downloading 70%')).toBeVisible();
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const bar = page.getByRole('progressbar');
  await expect(bar).toHaveAttribute('value', '70');
  await expect(page.getByRole('button', { name: 'Install update', exact: true })).toHaveCount(0);
  await page.evaluate(() =>
    (window as any).emitTestEvent('update-progress', { downloaded: 720, total: null })
  );
  await expect(bar).not.toHaveAttribute('value');
  await page.evaluate(() => {
    const w = window as any;
    w.emitTestEvent('update-status', {
      ...w.update,
      progress: null,
      readyToRestart: true,
    });
  });
  await expect(page.getByRole('button', { name: 'Restart now' })).toBeVisible();
  await expect(page.getByText('Update available', { exact: true })).toHaveCount(0);
});

test('a new shortcut saves before restoring shortcuts even if another save is pending', async ({
  page,
}) => {
  await page.goto('/');
  await page.evaluate(() => {
    (window as any).holdSave = true;
  });
  await page.locator('#enable-autostart').check();
  await expect.poll(async () => (await calls(page, 'update_settings')).length).toBe(1);
  await page.locator('#globalShortcut-record').click();
  await page.keyboard.press('Control+Shift+K');
  await expect(
    page.getByRole('group', { name: 'Open ClipLeaf' }).getByText('K', { exact: true })
  ).toBeVisible();
  expect(await calls(page, 'enable_global_shortcut')).toEqual([]);
  await page.evaluate(() => (window as any).finishSave());
  await expect.poll(async () => (await calls(page, 'enable_global_shortcut')).length).toBe(1);
  const events = await calls(
    page,
    'update_settings',
    'enable_global_shortcut',
    'disable_global_shortcut'
  );
  expect(events.map((event) => event.cmd)).toEqual([
    'update_settings',
    'disable_global_shortcut',
    'update_settings',
    'enable_global_shortcut',
  ]);
  expect(events[2].args.settings.globalShortcut).toMatch(/Shift\+K$/);
});
