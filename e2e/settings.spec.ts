import { expect, test, type Page } from '@playwright/test';
import { expectMotion, record } from './motion';
import { calls, expectFixedWindow, expectInternalScroll, useTauriMock } from './tauri-mock';

useTauriMock('main', () => {
  const w = window as any;
  w.failLoad = false;
  w.failSave = false;
  w.settings = {
    globalShortcut: 'CommandOrControl+Shift+V',
    pinnedShortcut: null,
    previousShortcut: null,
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
    pocket: true,
    pocketPhone: false,
    trayClickOpensQuickbar: false,
    winVOpensQuickbar: false,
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
  w.storageUsage = {
    total: 3,
    pinned: 1,
    images: 0,
    databaseBytes: 4096,
    imageBytes: 0,
    receivedBytes: 0,
    exportBytes: 0,
  };
  w.imageCleanupOptions = [
    { olderThanDays: 7, images: 0, bytes: 0 },
    { olderThanDays: 30, images: 0, bytes: 0 },
    { olderThanDays: 90, images: 0, bytes: 0 },
    { olderThanDays: 0, images: 0, bytes: 0 },
  ];
  return async (cmd: string, args: any) => {
    if (cmd === 'check_clipboard_permission' && w.clipboardBusy) {
      if (w.holdCheck) await new Promise<void>((resolve) => (w.finishClipboardCheck = resolve));
      throw new Error('Failed to create clipboard: Clipboard busy');
    }
    if (cmd === 'disable_global_shortcut' && w.holdDisable)
      return new Promise<void>((resolve) => {
        w.finishDisable = resolve;
      });
    if (cmd === 'get_recent_clips') return { items: [], remaining: 0 };
    if (cmd === 'get_pinned_clips' || cmd === 'shortcut_failures') return [];
    if (cmd === 'get_settings') {
      if (w.failLoad) throw new Error('load unavailable');
      return structuredClone(w.settings);
    }
    if (cmd === 'check_accessibility_permission')
      return { pane: w.permissionPane ?? 'accessibility', level: w.accessLevel ?? 'missing' };
    if (cmd === 'recent_source_apps') return ['Browser', 'Editor'];
    if (cmd === 'set_capture_paused') {
      w.settings.capturePaused = args.paused;
      w.emitTestEvent('settings-changed');
      return;
    }
    if (cmd === 'pick_ignored_app') return 'Notes';
    if (cmd === 'get_current_data_path') {
      if (w.failDataPath) throw new Error('data path unavailable');
      return w.path ?? '/qa/data';
    }
    if (cmd === 'open_folder' && w.failOpenFolder) throw new Error('folder unavailable');
    if (cmd === 'open_feedback_email' && w.failEmail) throw new Error('no email client');
    if (cmd === 'choose_settings_path')
      return args.purpose === 'location' ? '/qa/new-data' : '/qa/favorites.json';
    if (cmd === 'export_favorites') return { exported: 3, skipped: 2 };
    if (cmd === 'find_ecopaste') {
      if (w.holdFind) await new Promise<void>((resolve) => (w.finishFind = resolve));
      if (w.unsupportedEco) throw new Error('Unsupported EcoPaste database version 3');
      return w.ecoSource ?? null;
    }
    if (cmd === 'import_ecopaste') {
      if (w.ecoFail) throw new Error('Write failed');
      w.emitTestEvent('ecopaste-import-progress', { completed: 320, total: 1234 });
      if (w.holdEco) await new Promise<void>((resolve) => (w.finishEco = resolve));
      return w.holdEco
        ? { ...w.ecoSkips, imported: 320, existing: 0, unreadable: 0, stopped: true }
        : { ...w.ecoSkips, imported: 1200, existing: 31, unreadable: 3, stopped: false };
    }
    if (cmd === 'stop_ecopaste_import') return w.finishEco();
    if (cmd === 'count_expired_clips') return 2;
    if (cmd === 'get_diagnostics')
      return 'ClipLeaf 2.5.3\nOS: macos aarch64 Version 27.3\nLog folder: /Users/A & B/Logs';
    if (cmd === 'get_storage_usage') {
      if (w.failUsage) throw new Error('storage unavailable');
      return structuredClone(w.storageUsage);
    }
    if (cmd === 'image_cleanup_options') {
      if (w.failImageCleanupOptions) throw new Error('options unavailable');
      return structuredClone(w.imageCleanupOptions);
    }
    if (cmd === 'image_cleanup_previews') {
      if (w.holdPreviews) await new Promise<void>((resolve) => (w.finishPreviews = resolve));
      if (w.failPreviews) throw new Error('Read failed');
      const range = w.imageCleanupOptions.find(
        (option: any) => option.olderThanDays === args.olderThanDays
      );
      return Array.from({ length: range.images }, (_, index) => ({
        id: 'photo-' + index,
        imageVersion: 'v1',
        label: null,
        timestamp: String(index + 1),
        bytes:
          Math.floor((range.bytes * (index + 1)) / range.images) -
          Math.floor((range.bytes * index) / range.images),
      }));
    }
    if (cmd === 'clean_images') {
      if (w.holdCleanImages) {
        w.holdCleanImages = false;
        await new Promise<void>((resolve) => {
          w.finishCleanImages = resolve;
        });
      }
      if (w.failCleanImages) throw new Error('clean unavailable');
      if (![7, 30, 90, 0].includes(args.olderThanDays)) throw new Error('invalid retention');
      const cleaned = {
        olderThanDays: args.olderThanDays,
        images: args.selected.length,
        bytes: args.selected.reduce((total: number, item: any) => total + item.bytes, 0),
      };
      w.storageUsage = {
        ...w.storageUsage,
        total: Math.max(w.storageUsage.pinned, w.storageUsage.total - cleaned.images),
        images: Math.max(0, w.storageUsage.images - cleaned.images),
        databaseBytes: Math.max(0, w.storageUsage.databaseBytes - cleaned.bytes),
        imageBytes: Math.max(0, w.storageUsage.imageBytes - cleaned.bytes),
      };
      w.imageCleanupOptions = w.imageCleanupOptions.map((opt: any) => {
        if (args.olderThanDays === 0 || opt.olderThanDays >= args.olderThanDays) {
          return { ...opt, images: 0, bytes: 0 };
        }
        return {
          ...opt,
          images: Math.max(0, opt.images - cleaned.images),
          bytes: Math.max(0, opt.bytes - cleaned.bytes),
        };
      });
      return cleaned;
    }
    if (cmd === 'list_old_backups') return w.backups ?? [];
    if (cmd === 'delete_old_backups') w.backups = [];
    if (cmd === 'get_update_status') return w.update;
    if (cmd === 'check_for_updates')
      return new Promise((resolve) => {
        w.finishCheck = () => resolve(w.update);
      });
    if (cmd === 'install_update') {
      if (w.updateError) throw new Error(w.updateError);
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
      const next = args.settings
        ? { ...w.settings, ...args.settings }
        : {
            ...w.settings,
            historyRetentionDays: 0,
            pinnedShortcut: null,
            previousShortcut: null,
          };
      if (
        next?.previousShortcut &&
        [next.globalShortcut, next.pinnedShortcut].includes(next.previousShortcut)
      )
        throw new Error('Shortcut cannot match another shortcut');
      w.settings = next;
      w.emitTestEvent('settings-changed');
      return { settings: structuredClone(next), warning: null };
    }
    return null;
  };
});

async function openSettings(page: Page) {
  await page.goto('/');
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  await page.getByRole('button', { name: /^(Settings|设置)$/ }).click();
  await expect(page.locator('.settings-shell')).toBeVisible();
}

test.describe('macOS Accessibility', () => {
  test.use({ userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)' });

  test('partial permission follows the target restriction and copy preference', async ({
    page,
  }) => {
    await page.addInitScript(() => {
      const w = window as any;
      w.permissionPane = 'protectionOverride';
      w.accessLevel = 'partial';
    });
    await openSettings(page);
    const message = page.getByText('Pastes only into the apps you chose', { exact: false });
    const settings = page.locator('.settings-shell');
    await expect(settings.getByText('Pastes only into the apps you chose')).toBeVisible();
    await settings.getByRole('button', { name: 'Open System Settings' }).click();
    await page.keyboard.press('Escape');
    await expect(message).toBeVisible();
    await page.getByRole('button', { name: 'Open System Settings' }).click();
    expect(await calls(page, 'open_accessibility_settings')).toHaveLength(2);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('radio', { name: 'Copy', exact: true }).click();
    await expect(message).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(message).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Open System Settings' })).toHaveCount(0);
  });

  test('missing access uses the current pane in settings and the notice', async ({ page }) => {
    await page.addInitScript(() => ((window as any).permissionPane = 'protectionOverride'));
    await openSettings(page);
    await expect(page.getByText('System & App Protection Override access required')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(
      page.getByText(/Allow ClipLeaf to use System & App Protection Override/)
    ).toBeVisible();
  });

  for (const source of ['settings', 'notice', 'paste failure']) {
    test(
      'granting access from ' + source + ' returns to QuickBar with feedback',
      async ({ page }) => {
        await openSettings(page);
        if (source === 'settings') {
          await page.getByRole('button', { name: 'Open System Settings' }).click();
        } else {
          await page.keyboard.press('Escape');
          if (source === 'notice') await page.getByRole('button', { name: 'Grant access' }).click();
          else
            await page.evaluate(() =>
              (window as any).emitTestEvent('accessibility-permission-required')
            );
        }
        if (source !== 'paste failure')
          expect(await calls(page, 'open_accessibility_settings')).toHaveLength(1);
        await page.evaluate(() => {
          const w = window as any;
          w.emitTestEvent('quickbar-hidden');
          w.accessLevel = 'full';
          w.emitTestEvent('quickbar-opened');
          w.emitTestEvent('accessibility-permission-granted');
        });
        await expect(page.getByText('Auto-paste is on')).toBeVisible();
        await expect(page.getByText('Allow auto-paste')).toHaveCount(0);
        await expect(page.locator('#quickbar-search')).toBeFocused();
        expect(await calls(page, 'complete_onboarding', 'update_settings')).toEqual([]);
      }
    );
  }
});

test('ordinary settings allow blur to hide the window and reopen on the list', async ({ page }) => {
  await openSettings(page);
  await expect(page.getByPlaceholder('Search settings')).toBeFocused();
  expect(await calls(page, 'set_window_held')).toEqual([]);
  await page.evaluate(() => {
    window.dispatchEvent(new Event('blur'));
    (window as any).emitTestEvent('quickbar-hidden');
  });
  await expect(page.locator('.settings-shell')).toHaveCount(0);
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
  await expect(page.getByRole('combobox')).toBeFocused();
});

test('restoring the QuickBar position leaves other settings untouched', async ({ page }) => {
  await openSettings(page);
  await page.getByPlaceholder('Search settings').fill('window position');
  await expect(page.locator('#settings-tabs [aria-current]')).toHaveText('General');
  await page.getByRole('button', { name: 'Restore default position' }).click();
  expect(await calls(page, 'reset_quickbar_position')).toHaveLength(1);
  expect(await calls(page, 'update_settings', 'hide_quickbar', 'set_quickbar_keep_open')).toEqual(
    []
  );
});

test('failed settings load cannot expose or save invented defaults; retry reads backend', async ({
  page,
}) => {
  await page.goto('/');
  await page.evaluate(() => {
    const w = window as any;
    w.failLoad = true;
    w.emitTestEvent('quickbar-opened');
    w.emitTestEvent('settings-open-tab', 'general');
  });
  await expect(page.getByRole('button', { name: 'Re-check', exact: true })).toBeVisible();
  await expect(page.getByRole('group', { name: 'Open favorites' })).toHaveCount(0);
  await page.evaluate(() => {
    (window as any).failLoad = false;
  });
  await page.getByRole('button', { name: 'Re-check', exact: true }).click();
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  await expect(page.getByRole('group', { name: 'Open favorites' })).toBeVisible();
  expect(await calls(page, 'update_settings')).toEqual([]);
});

test('changes save automatically and a rejected save reverts the control', async ({ page }) => {
  await openSettings(page);
  const autostart = page.locator('#enable-autostart');
  await autostart.check();
  await expect
    .poll(async () =>
      (await calls(page, 'update_settings')).map((c) => c.args.settings.enableAutostart)
    )
    .toEqual([true]);
  await expect(page.locator('.settings-shell aside [role=status]')).toBeEmpty();

  await page.evaluate(() => {
    (window as any).failSave = true;
  });
  await autostart.click();
  await expect(page.getByText('Failed to save', { exact: true })).toBeVisible();
  await expect(autostart).toBeChecked();
});

test('rapid changes submit only the edited field and keep both values', async ({ page }) => {
  await openSettings(page);
  await page.evaluate(() => ((window as any).holdSave = true));
  const autostart = page.locator('#enable-autostart');
  await autostart.check();
  await page.waitForFunction(() => !!(window as any).finishSave);
  await page.getByRole('button', { name: /^(Menu bar icon|Tray menu)$/ }).click();
  const labels = page.locator('#tray-labels-only');
  await labels.check();
  await expect(autostart).toBeChecked();
  await page.evaluate(() => (window as any).finishSave());
  await expect(page.locator('.settings-shell aside [role=status]')).toBeEmpty();
  expect((await calls(page, 'update_settings')).map((call) => call.args)).toEqual([
    { settings: { enableAutostart: true } },
    { settings: { trayLabelsOnly: true } },
  ]);
  await expect(autostart).toBeChecked();
  await expect(labels).toBeChecked();
});

test('reset delegates defaults to backend and keeps the saved value on failure', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await openSettings(page);
  const theme = page.getByRole('radiogroup', { name: 'Theme' });
  await theme.getByText('Dark', { exact: true }).click();
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  const shortcut = page.getByRole('group', { name: 'Open favorites' });
  await shortcut.getByRole('button').click();
  await page.keyboard.press('Control+Shift+f');
  await expect.poll(async () => (await calls(page, 'update_settings')).length).toBe(1);
  await page.evaluate(() => {
    (window as any).failSave = true;
  });
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByRole('button', { name: 'Reset', exact: true }).click();

  await page.getByRole('alertdialog').getByRole('button', { name: 'Reset', exact: true }).click();
  await expect(page.getByText('Failed to save', { exact: true })).toBeVisible();
  await expect(theme.getByRole('radio', { name: 'Dark' })).toBeChecked();
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  await expect(shortcut.getByText('F', { exact: true })).toBeVisible();
  await page.evaluate(() => {
    (window as any).failSave = false;
  });
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByRole('button', { name: 'Reset', exact: true }).click();

  await page.getByRole('alertdialog').getByRole('button', { name: 'Reset', exact: true }).click();
  await expect(theme.getByRole('radio', { name: 'System' })).toBeChecked();
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  await expect(shortcut.getByText('Not set')).toBeVisible();
  expect((await calls(page, 'update_settings'))[0].args.settings.pinnedShortcut).toMatch(
    /^(CommandOrControl|Control)\+Shift\+F$/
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
  await openSettings(page);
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

test('storage errors can be retried without switching tabs', async ({ page }) => {
  await openSettings(page);
  await page.evaluate(() => ((window as any).failUsage = true));
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  const failure = page.locator('.settings-shell main').getByRole('alert');
  await expect(failure).toBeVisible();
  await page.evaluate(() => ((window as any).failUsage = false));
  await failure.getByRole('button', { name: 'Re-check' }).click();
  await expect(failure).toHaveCount(0);
  await expect(page.locator('.settings-shell main')).toContainText('4.0 KB');
});

test('old backup controls appear only when backups exist', async ({ page }) => {
  await page.addInitScript(() => {
    (window as any).backups = [{ name: 'history.db.old', bytes: 128 }];
  });
  await openSettings(page);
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
    await openSettings(page);
    await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
    const app = page.getByPlaceholder('App name, e.g. 1Password');
    if (platform === 'Linux') {
      await expect(app).toHaveCount(0);
      await expect(page.getByText('Exclude apps from history', { exact: true })).toHaveCount(0);
    } else {
      expect(
        await app.evaluate((el) => {
          const links = document.querySelector('#clean-tracking-links')!;
          const capacity = document.querySelector('#max-items')!;
          return [links, capacity].every((control) =>
            Boolean(control.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING)
          );
        })
      ).toBe(true);
      await app.fill('wei');
      await app.dispatchEvent('keydown', { key: 'Enter', isComposing: true, keyCode: 229 });
      await expect(app).toHaveValue('wei');
      await app.fill('Mail');
      await app.press('Enter');
      await page.getByRole('button', { name: 'Choose app…' }).click();
      await expect
        .poll(async () => (await calls(page, 'update_settings')).at(-1)?.args.settings.ignoredApps)
        .toEqual(['Mail', 'Notes']);
      const browser = page.getByRole('switch', { name: 'Browser', exact: true });
      await expect(browser).not.toBeChecked();
      await browser.check();
      await expect
        .poll(async () => (await calls(page, 'update_settings')).at(-1)?.args.settings.ignoredApps)
        .toEqual(['Mail', 'Notes', 'Browser']);
      await browser.uncheck();
      await expect
        .poll(async () => (await calls(page, 'update_settings')).at(-1)?.args.settings.ignoredApps)
        .toEqual(['Mail', 'Notes']);
    }
  });
}

test('settings refresh keeps an unfinished number and updates other controls', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  await page.getByRole('button', { name: 'Size limits' }).click();
  const size = page.locator('#max-image-dimension');
  await size.fill('1234');
  await page.evaluate(() => {
    const w = window as any;
    w.settings.maxImageDimension = 2048;
    w.settings.skipSecrets = false;
    w.emitTestEvent('settings-changed');
  });
  await expect(page.locator('#skip-secrets')).not.toBeChecked();
  await expect(size).toHaveValue('1234');
  expect(await calls(page, 'update_settings')).toEqual([]);
  await size.press('Tab');
  await expect
    .poll(() => calls(page, 'update_settings'))
    .toEqual([{ cmd: 'update_settings', args: { settings: { maxImageDimension: 1234 } } }]);
});

async function trayDisclosure(page: Page) {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await openSettings(page);
  await page.locator('.quickbar-panel').evaluate(async (panel) => {
    await Promise.all(panel.getAnimations().map((animation) => animation.finished));
  });
  const toggle = page.getByRole('button', { name: /^(Menu bar icon|Tray menu)$/ });
  const id = await toggle.getAttribute('aria-controls');
  return { toggle, panel: '#' + id, button: `button[aria-controls="${id}"]` };
}

test('tray disclosure stays still on press and opens and closes smoothly', async ({ page }) => {
  const { toggle, panel, button } = await trayDisclosure(page);
  const motion = { frameMs: 1000 / 120 };
  await toggle.hover();
  const press = await record(page, { title: button + ' span' }, () => page.mouse.down());
  expectMotion(press, { title: 'still' });
  const opening = await record(page, { panel }, () => page.mouse.up(), motion);
  expectMotion(opening, { panel: 'smooth' });
  const full = opening.frames.at(-1)!.panel.height;
  expect(opening.frames.some(({ panel }) => panel.height > 0 && panel.height < full)).toBe(true);
  expectMotion(await record(page, { panel }, () => toggle.click(), motion), { panel: 'smooth' });
  await expect(page.locator('#tray-text-length')).toBeHidden();

  await page.emulateMedia({ reducedMotion: 'reduce' });
  expect(
    await toggle.evaluate(async (button: HTMLButtonElement) => {
      const panel = document.getElementById(button.getAttribute('aria-controls')!)!;
      button.click();
      await Promise.resolve();
      return panel.getBoundingClientRect().height;
    })
  ).toBe(full);
});

test('tray disclosure reverses from its current height and stays inert', async ({ page }) => {
  const { toggle, panel, button } = await trayDisclosure(page);
  const full = await page.locator(panel + ' > .body').evaluate((node) => node.scrollHeight);
  const reversed = await record(page, { panel }, () => toggle.click(), {
    frameMs: 1000 / 120,
    reverse: { target: 'panel', height: full / 2, click: button },
  });
  expectMotion(reversed, { panel: 'smooth' });
  const closing = reversed.frames.slice(reversed.turn!);
  expect(closing[0].panel.height).toBeLessThan(full);
  expect(
    closing.some(({ panel }) => panel.height > 0 && panel.height < closing[0].panel.height)
  ).toBe(true);
  expect(reversed.frames.at(-1)!.panel.height).toBe(0);
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  const slider = page.locator('#tray-text-length');
  await slider.evaluate((node) => node.focus());
  await expect(slider).not.toBeFocused();
  await toggle.focus();
  await page.keyboard.press('Tab');
  expect(
    await toggle.evaluate((button) => {
      const panel = document.getElementById(button.getAttribute('aria-controls')!)!;
      return panel.inert && !panel.contains(document.activeElement);
    })
  ).toBe(true);
});

test('tray slider previews input and saves on change', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: /^(Menu bar icon|Tray menu)$/ }).click();
  const slider = page.locator('#tray-text-length');
  await slider.evaluate((el: HTMLInputElement) => {
    el.value = '90';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await expect(page.getByText('90', { exact: true })).toBeVisible();
  expect(await calls(page, 'update_settings')).toEqual([]);
  await slider.dispatchEvent('change');
  await expect
    .poll(() => calls(page, 'update_settings'))
    .toEqual([{ cmd: 'update_settings', args: { settings: { trayTextLength: 90 } } }]);
});

test('size inputs keep typed values and invalid fields are not saved', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'userAgent', { get: () => 'Linux' });
  });
  await openSettings(page);
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  await page.getByRole('button', { name: /Size limits|容量限制/ }).click();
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
  await openSettings(page);
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByText('简体中文', { exact: true }).click();
  await page.getByRole('button', { name: '记录', exact: true }).click();
  await page.getByRole('button', { name: /Size limits|容量限制/ }).click();
  const imageSize = page.locator('#max-image-dimension');
  const saves = () => calls(page, 'update_settings');
  const before = (await saves()).length;
  for (const value of ['256', '1', '511', '-1', '512.5', '16385']) {
    await imageSize.fill(value);
    await imageSize.press('Tab');
    await expect(imageSize).toHaveValue(value);
    await expect(imageSize).toHaveAccessibleDescription('请输入 512～16384，或输入 0 保留原尺寸。');
    expect(await saves()).toHaveLength(before);
  }
  for (const value of [512, 16384, 0]) {
    await imageSize.fill(String(value));
    await imageSize.press('Tab');
    await expect(imageSize).toHaveAttribute('aria-invalid', 'false');
    await expect
      .poll(async () => (await saves()).at(-1)?.args.settings.maxImageDimension)
      .toBe(value);
  }
});

test('a slow save keeps narrow settings in place', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 450 });
  await openSettings(page);
  await page.evaluate(() => ((window as any).holdSave = true));
  const sheet = page.locator('.settings-sheet');
  const before = await sheet.boundingBox();
  await page.locator('#enable-autostart').check();
  await page.waitForFunction(() => !!(window as any).finishSave);
  await expect(page.locator('.settings-shell aside [role=status]')).toBeVisible();
  expect(await sheet.boundingBox()).toEqual(before);
  await page.evaluate(() => (window as any).finishSave());
  await expect(page.locator('.settings-shell aside [role=status]')).toBeEmpty();
  expect(await sheet.boundingBox()).toEqual(before);
});

test('sidebar changes without fading and only announces active saves', async ({ page }) => {
  await openSettings(page);
  const sidebar = page.locator('.settings-shell aside');
  await expect(sidebar.getByRole('status')).toBeEmpty();
  const general = sidebar.getByRole('button', { name: 'General' });
  const about = sidebar.getByRole('button', { name: 'About' });
  const selected = await general.evaluate((button) => getComputedStyle(button).backgroundColor);
  expect(selected).not.toBe('rgba(0, 0, 0, 0)');
  await about.hover();
  await expect(about).not.toHaveCSS('background-color', selected);
  await expect(about).toHaveCSS('transition-duration', '0s');
  await about.click();
  await expect(about).toHaveAttribute('aria-current', 'page');
  await expect(about).toHaveCSS('background-color', selected);
  await expect(general).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await expect(general).not.toHaveAttribute('aria-current');
  await expect(general).toHaveCSS('transition-duration', '0s');
});

test('shortcut buttons accept Space and Enter, Escape keeps the binding', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  const open = page.locator('#globalShortcut-record');
  await expect(page.getByRole('button', { name: 'Clear', exact: true })).toHaveCount(0);
  for (const key of ['Space', 'Enter']) {
    await open.press(key);
    await expect(open).toHaveText('Press shortcut');
    await page.keyboard.press('Escape');
    await expect(open.locator('kbd').last()).toHaveText('V');
  }
  expect(await calls(page, 'update_settings')).toEqual([]);
});

test('Open favorites rejects Command Shift P and restores the previous shortcut', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'userAgent', { get: () => 'Mac' });
    (window as any).settings.pinnedShortcut = 'CommandOrControl+Shift+F';
  });
  await openSettings(page);
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  const favorites = page.getByRole('group', { name: 'Open favorites' });
  const offsets = () =>
    page.locator('[id$="Shortcut-value"]').evaluateAll((values) =>
      values.map((value) => {
        const box = value.closest('button')!.parentElement!.getBoundingClientRect();
        const first = value.firstElementChild!.getBoundingClientRect();
        const last = value.lastElementChild!.getBoundingClientRect();
        return Math.round(Math.abs(first.left + last.right - box.left - box.right) / 2);
      })
    );
  expect(await offsets()).toEqual([0, 0, 0]);
  const clear = favorites.getByRole('button', { name: 'Clear', exact: true });
  await expect(clear).toHaveAttribute('data-tip', 'Clear');
  await page.locator('#pinnedShortcut-record').click();
  await page.keyboard.press('Meta+Shift+p');
  await expect(
    page.getByText('ClipLeaf already uses this for “Pause recording”. Choose another.')
  ).toBeVisible();
  await expect(favorites.locator('kbd').last()).toHaveText('F');
  await expect.poll(async () => (await calls(page, 'enable_global_shortcut')).length).toBe(1);
  expect(await calls(page, 'update_settings')).toEqual([]);
  await clear.click();
  await expect(favorites.getByText('Not set')).toBeVisible();
  expect(await offsets()).toEqual([0, 0, 0]);
  await expect(clear).toHaveCount(0);
});

test('Chinese recorders reject QuickBar settings and numbered slots without saving', async ({
  page,
}) => {
  await page.addInitScript(() => {
    (window as any).settings.locale = 'zh-CN';
  });
  await openSettings(page);
  await page.getByRole('button', { name: '快捷键', exact: true }).click();
  for (const [field, key, action] of [
    ['globalShortcut', 'Control+,', '设置'],
    ['previousShortcut', 'Control+9', '快速选择'],
  ]) {
    await page.locator('#' + field + '-record').click();
    await page.keyboard.press(key);
    await expect(page.getByText(`ClipLeaf 里已用于“${action}”，请换一个组合`)).toBeVisible();
  }
  await expect(page.locator('#globalShortcut-record kbd').last()).toHaveText('V');
  await expect(page.locator('#previousShortcut-record')).toHaveText('未设置');
  expect(await calls(page, 'update_settings')).toEqual([]);
});

test('shortcut recording ignores a modifier alone and records the main key', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  await page.locator('#globalShortcut-record').click();
  await page.keyboard.down('Control');
  await expect(page.locator('#globalShortcut-record')).toHaveText(/^\s*(⌃|Ctrl)$/);
  await page.keyboard.up('Control');
  await expect(page.locator('#globalShortcut-record')).toHaveText('Press shortcut');
  await page.keyboard.down('Control');
  await page.keyboard.press('j');
  await page.keyboard.up('Control');
  await expect(page.locator('#globalShortcut-record')).toHaveAttribute('aria-pressed', 'false');
  await expect(
    page.getByRole('group', { name: 'Open ClipLeaf' }).getByText('J', { exact: true })
  ).toBeVisible();
});

test('clicking search ends shortcut recording before the first keystroke', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  await page.locator('#globalShortcut-record').click();
  const search = page.getByPlaceholder('Search settings');
  await search.click();
  await page.keyboard.type('theme');
  await expect(search).toHaveValue('theme');
  await expect(page.locator('#settings-tabs [aria-current]')).toHaveText('General');
  expect(await calls(page, 'enable_global_shortcut')).toHaveLength(1);
  expect(await calls(page, 'update_settings')).toEqual([]);
});

test('ordinary keys keep the recorder open and a function key works on its own', async ({
  page,
}) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  const favorites = page.getByRole('group', { name: 'Open favorites' });
  await favorites.getByRole('button').click();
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

test('clipboard access ignores a late failed re-check after focus succeeds', async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.settings.capturePaused = false;
    w.clipboardBusy = true;
  });
  await page.goto('/');
  const retry = page.getByRole('button', { name: 'Re-check' });
  await expect(retry).toBeVisible();
  await page.evaluate(() => ((window as any).holdCheck = true));
  await retry.click();
  await page.waitForFunction(() => !!(window as any).finishClipboardCheck);
  await page.evaluate(() => {
    (window as any).clipboardBusy = false;
    window.dispatchEvent(new Event('focus'));
  });
  await expect(retry).toHaveCount(0);
  await page.evaluate(() => (window as any).finishClipboardCheck());
  await expect(retry).toHaveCount(0);
});

test('shortcut recording serializes disable and restore across remounts', async ({ page }) => {
  await openSettings(page);
  const tab = (name: string) => page.getByRole('button', { name, exact: true }).click();
  await tab('Shortcuts');
  await page.evaluate(() => ((window as any).holdDisable = true));
  await page.locator('#globalShortcut-record').click();
  await page.waitForFunction(() => !!(window as any).finishDisable);
  await tab('General');
  await tab('Shortcuts');
  await page.evaluate(() => ((window as any).holdDisable = false));
  const recorder = page.locator('#previousShortcut-record');
  await recorder.click();
  await expect(recorder).toHaveAttribute('aria-busy', 'true');
  await expect(recorder).toHaveAttribute('aria-pressed', 'false');
  await page.evaluate(() => (window as any).finishDisable());
  const disable = 'disable_global_shortcut';
  const enable = 'enable_global_shortcut';
  await expect
    .poll(async () => (await calls(page, disable, enable)).map((c) => c.cmd))
    .toEqual([disable, enable, disable]);
  await expect(recorder).toHaveAttribute('aria-pressed', 'true');
  await page.evaluate(() => ((window as any).holdSave = true));
  await page.keyboard.press('F12');
  await page.waitForFunction(() => !!(window as any).finishSave);
  await tab('General');
  await tab('Shortcuts');
  await recorder.click();
  await expect(recorder).toHaveAttribute('aria-busy', 'true');
  await page.evaluate(() => (window as any).finishSave());
  await expect(recorder).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Escape');
  await expect
    .poll(async () => (await calls(page, disable, enable, 'update_settings')).map((c) => c.cmd))
    .toEqual([disable, enable, disable, 'update_settings', enable, disable, enable]);
});

test('leaving settings restores shortcuts even while disable is pending', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  await page.evaluate(() => {
    (window as any).holdDisable = true;
  });
  await page.locator('#globalShortcut-record').click();
  await expect(page.locator('#globalShortcut-record')).toHaveAttribute('aria-busy', 'true');
  await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
  await expect(page.locator('.settings-shell')).toHaveCount(0);
  expect(
    await page.evaluate(() =>
      (window as any).calls.some((c: any) => c.cmd === 'enable_global_shortcut')
    )
  ).toBe(false);
  await page.evaluate(() => (window as any).finishDisable());
  await expect.poll(async () => (await calls(page, 'enable_global_shortcut')).length).toBe(1);
});

test('segments slide on selection and snap on resize, theme reveal and reduced motion', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'no-preference', colorScheme: 'dark' });
  await page.addInitScript(() => {
    (window as any).settings.historyRetentionDays = 1;
  });
  await openSettings(page);
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  const group = page.locator('#history-retention');
  const indicator = page.locator('#history-retention > span');
  const aligned = () =>
    group.evaluate((el) => {
      const button = el.querySelector('[aria-checked=true]')!.getBoundingClientRect();
      const marker = el.querySelector('span')!.getBoundingClientRect();
      return (
        Math.abs(button.left - marker.left) < 1 &&
        Math.abs(button.top - marker.top) < 1 &&
        Math.abs(button.width - marker.width) < 1
      );
    });
  await expect.poll(aligned).toBe(true);
  await expect(indicator).toHaveCSS('transition-duration', '0s');
  await expect(indicator).toHaveCSS('background-color', 'rgb(70, 70, 77)');
  await expect(indicator).not.toHaveCSS('box-shadow', 'none');
  await group.getByRole('radio', { name: '7 days' }).click();
  await expect(indicator).toHaveCSS('transition-duration', /^0\.14s/);
  await expect(indicator).toHaveCSS(
    'transition-timing-function',
    /^cubic-bezier\(0\.2, 0\.8, 0\.2, 1\)/
  );
  await expect.poll(aligned).toBe(true);
  await page.setViewportSize({ width: 480, height: 560 });
  await expect(indicator).toHaveCSS('transition-duration', '0s');
  await expect.poll(aligned).toBe(true);
  await page.locator('html').evaluate((el) => el.classList.add('switching-theme'));
  await group.getByRole('radio', { name: 'No time limit' }).click();
  await expect(indicator).toHaveCSS('transition-duration', '0s');
  await expect.poll(aligned).toBe(true);
  await page.locator('html').evaluate((el) => el.classList.remove('switching-theme'));
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByRole('radio', { name: '简体中文' }).click();
  const language = page.locator('[aria-labelledby=lang-label] > span');
  await expect(language).not.toHaveCSS('transition-duration', /^0\.14s/);
});

test('native radios support arrow navigation and saved locale updates document language', async ({
  page,
}) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'General', exact: true }).click();
  const english = page.getByRole('radio', { name: 'English', exact: true });
  await english.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(page.getByRole('radio', { name: '简体中文', exact: true })).toBeChecked();
  await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN');
});

test('destructive confirmation focuses Cancel and Escape cancels', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Reset', exact: true }).click();
  const dialog = page.getByRole('alertdialog');
  await expect(dialog.getByRole('button', { name: 'Cancel', exact: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(await calls(page, 'update_settings')).toEqual([]);
});

test('a closing dialog releases focus and input while it fades out', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await openSettings(page);
  const reset = page.getByRole('button', { name: 'Reset', exact: true });
  await reset.focus();
  const targets = { dialog: 'dialog', card: 'dialog .settings-dialog' };
  const opening = await record(page, targets, () => page.keyboard.press('Enter'));
  expectMotion(opening, { dialog: 'smooth', card: 'smooth' });
  const dialog = page.getByRole('alertdialog');
  await expect(dialog).toBeVisible();
  const closing = await record(page, targets, async () => {
    const state = await dialog
      .getByRole('button', { name: 'Cancel' })
      .evaluate(async (button: HTMLButtonElement) => {
        const dialog = button.closest('dialog')!;
        button.click();
        await new Promise(requestAnimationFrame);
        const box = dialog.getBoundingClientRect();
        return {
          open: dialog.open,
          focus: document.activeElement!.textContent!.trim(),
          blocks: dialog.contains(document.elementFromPoint(box.width / 2, box.height / 2)),
        };
      });
    expect(state).toEqual({ open: false, focus: 'Reset', blocks: false });
  });
  expectMotion(closing, { dialog: 'smooth', card: 'smooth' });
  expect(
    closing.frames.some(
      ({ dialog }) => dialog.height > 0 && dialog.opacity > 0 && dialog.opacity < 1
    )
  ).toBe(true);
  await expect(page.locator('dialog')).toHaveCount(0);
});

test('migration dialog focuses Cancel, Escape cancels and screenshots cover backup deletion', async ({
  page,
}, info) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await page.getByRole('button', { name: 'Change location', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Confirm data migration' });
  await expect(dialog.getByRole('button', { name: 'Cancel', exact: true })).toBeFocused();
  await expect(dialog.getByText('Delete data and backups from the old location')).toBeVisible();
  await page.screenshot({ path: info.outputPath('settings-storage-migration.png') });
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).focus();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(
    await page.evaluate(() =>
      (window as any).calls.some((c: any) => c.cmd === 'migrate_data_location')
    )
  ).toBe(false);
});

test('tray opens General and About in QuickBar', async ({ page }) => {
  await page.goto('/');
  await page.evaluate(() => {
    const w = window as any;
    w.emitTestEvent('quickbar-opened');
    w.emitTestEvent('settings-open-tab', 'general');
  });
  const title = page.locator('.settings-shell h2');
  await expect(title).toHaveText('General');
  await page.evaluate(() => (window as any).emitTestEvent('settings-open-tab', 'about'));
  await expect(title).toHaveText('About');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('combobox')).toBeFocused();
});

test('retention changes confirm expiration before updating settings', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  const retention = page.locator('#history-retention');
  const unlimited = retention.getByRole('radio', { name: 'No time limit', exact: true });
  const sevenDays = retention.getByRole('radio', { name: '7 days', exact: true });
  const oneDay = retention.getByRole('radio', { name: '24 hours', exact: true });
  await expect(unlimited).toBeChecked();
  await sevenDays.click();
  const dialog = page.getByRole('alertdialog');
  await expect(dialog).toContainText('2 non-favorite');
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(unlimited).toBeChecked();
  await unlimited.focus();
  await page.keyboard.press('ArrowRight');
  await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(oneDay).toBeChecked();
  await expect
    .poll(async () =>
      (await calls(page, 'update_settings')).map((c) => c.args.settings.historyRetentionDays)
    )
    .toEqual([1]);
});

test('history limit validates on commit and confirms deletions before saving', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  await page.getByRole('button', { name: 'Size limits' }).click();
  const limit = page.locator('#max-items');
  for (const invalid of ['0', '10001', '1.5', '']) {
    await limit.fill(invalid);
    await limit.press('Tab');
    await expect(limit).toHaveAccessibleDescription('Enter a whole number from 1 to 10000.');
  }
  await limit.fill('1');
  expect(await calls(page, 'update_settings')).toEqual([]);

  await limit.press('Tab');
  const dialog = page.getByRole('alertdialog');
  await expect(dialog).toContainText('The oldest 1 non-favorite item will be deleted now.');
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(limit).toHaveValue('321');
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
  await openSettings(page);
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

test('About expires notices and feature switches preserve preferences', async ({ page }) => {
  await openSettings(page);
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
  for (const name of ['Devices', 'Connect phone']) {
    await page.getByRole('button', { name, exact: true }).click();
    await expect(page.getByText(/temporarily unavailable/)).toBeVisible();
  }
  expect(await calls(page, 'start_phone_link', 'update_settings', 'start_pairing')).toEqual([]);
});

test('About shares usage statistics by default and saves only that preference', async ({
  page,
}) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const toggle = page.getByRole('switch', { name: 'Share usage statistics' });
  await expect(toggle).toBeChecked();
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  await expect
    .poll(() => calls(page, 'update_settings'))
    .toEqual([{ cmd: 'update_settings', args: { settings: { shareUsageStats: false } } }]);
});

test('About keeps updates beside the version and lists help in rows', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const row = page.locator('.settings-shell main div:has(> img)').filter({ hasText: 'v2.5.3' });
  const footer = page.locator('.settings-sheet footer');
  await expect(row.getByText('Clipboard manager', { exact: true })).toBeVisible();
  await expect(footer.getByRole('button', { name: 'Support ClipLeaf' })).toBeVisible();
  await footer.getByRole('button', { name: 'GitHub', exact: true }).click();
  await row.getByRole('button', { name: 'Check for updates' }).click();
  await expect(row.getByRole('button', { name: 'Checking' })).toBeDisabled();
  await page.evaluate(() => (window as any).finishCheck());
  await expect(row.getByText('You are on the latest version')).toBeVisible();
  const help = page.locator('.settings-sheet .settings-rows').last();
  await expect(help.getByRole('button', { name: 'Email feedback' })).toBeVisible();
  await expect(help.getByRole('button', { name: 'Report on GitHub' })).toBeVisible();
  await expect(help.getByRole('button', { name: 'Copy diagnostics' })).toBeVisible();
  const logs = help.getByRole('button', { name: 'Open log folder' });
  await page.getByPlaceholder('Search settings').fill('Open log folder');
  await expect(logs).toBeInViewport();
  await logs.click();
  expect(await calls(page, 'open_log_folder')).toHaveLength(1);
  expect(await calls(page, 'open_url')).toEqual([
    { cmd: 'open_url', args: { url: 'https://github.com/RustyPiano/ClipLeaf' } },
  ]);
});

async function switchToChinese(page: Page) {
  await page.evaluate(() => {
    const w = window as any;
    w.settings.locale = 'zh-CN';
    w.emitTestEvent('settings-changed');
  });
}

test('Guides and support links follow the language and email stays private', async ({ page }) => {
  await page.setViewportSize({ width: 510, height: 600 });
  await openSettings(page);
  const pages = [
    ['Devices', '同步电脑', [['How to sync', '同步教程', 'sync/']]],
    ['Storage', '存储', [['How to back up', '备份教程', 'backup/']]],
    [
      'About',
      '关于',
      [
        ['Website', '官网', ''],
        ['Support ClipLeaf', '支持 ClipLeaf', 'support/'],
        ['Open user guide', '打开使用指南', 'guide/'],
        ['Privacy', '隐私政策', 'privacy/'],
        ['Terms', '服务条款', 'terms/'],
      ],
    ],
  ] as const;
  for (const locale of ['en', 'zh'] as const) {
    if (locale === 'zh') await switchToChinese(page);
    const chinese = locale === 'zh';
    const base = chinese ? 'https://clipleaf.app/' : 'https://clipleaf.app/en/';
    for (const [tab, tabZh, links] of pages) {
      await page.getByRole('button', { name: chinese ? tabZh : tab, exact: true }).click();
      for (const [en, zh, path] of links) {
        await page.getByRole('button', { name: chinese ? zh : en, exact: true }).click();
        expect((await calls(page, 'open_url')).at(-1)?.args.url).toBe(base + path);
      }
    }
    await expect(page.getByText('me@rustypiano.com')).toHaveCount(0);
    const name = chinese ? '邮件反馈' : 'Email feedback';
    await page.getByRole('button', { name, exact: true }).click();
  }
  expect(await calls(page, 'open_feedback_email')).toHaveLength(2);
  await page.evaluate(() => ((window as any).failEmail = true));
  await page.getByRole('button', { name: '邮件反馈', exact: true }).click();
  await expect(page.getByText('没能打开邮件应用，请写信到 me@rustypiano.com')).toBeVisible();
  expect(await calls(page, 'get_diagnostics', 'copy_plain_text')).toEqual([]);
});

test('About opens the localized issue form with diagnostics without copying', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const diagnostics =
    'ClipLeaf 2.5.3\nOS: macos aarch64 Version 27.3\nLog folder: /Users/A & B/Logs';
  async function checkForm(name: string, template: string) {
    await page.getByRole('button', { name }).click();
    const url = new URL((await calls(page, 'open_url')).at(-1)!.args.url);
    expect(url.origin + url.pathname).toBe('https://github.com/RustyPiano/ClipLeaf/issues/new');
    expect(Object.fromEntries(url.searchParams)).toEqual({
      template,
      version: '2.5.3',
      system: 'macos aarch64 Version 27.3',
      diagnostics,
    });
  }
  await checkForm('Report on GitHub', 'bug-en.yml');
  await switchToChinese(page);
  await checkForm('GitHub 反馈', 'bug-zh.yml');
  expect(await calls(page, 'copy_plain_text')).toEqual([]);
  await page.getByRole('button', { name: '复制诊断信息' }).click();
  expect(await calls(page, 'copy_plain_text')).toEqual([
    { cmd: 'copy_plain_text', args: { text: diagnostics } },
  ]);
});

test('About renders release notes in the current language', async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.update = {
      ...w.update,
      available: true,
      latestVersion: '3.0.0',
      body: '## ClipLeaf v3.0.0\n\n### 改进\n\n- **搜索**\n\n---\n\n# ClipLeaf v3.0.0\n\n### Improvements\n\n- **Search** with `Ctrl+K`\n\n[Details](https://clipleaf.app/)',
    };
  });
  await openSettings(page);
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const notes = page.getByText('Release Notes', { exact: true }).locator('..');
  await expect(notes.getByRole('heading')).toHaveText('Improvements');
  await expect(notes.locator('li strong')).toHaveText('Search');
  await expect(notes.locator('code')).toHaveText('Ctrl+K');
  await expect(notes).not.toContainText('搜索');
  await notes.getByRole('button', { name: 'Details' }).click();
  expect(await calls(page, 'open_url')).toEqual([
    { cmd: 'open_url', args: { url: 'https://clipleaf.app/' } },
  ]);
  await switchToChinese(page);
  const chinese = page.getByText('更新内容', { exact: true }).locator('..');
  await expect(chinese.getByRole('heading')).toHaveText('改进');
  await expect(chinese.locator('li strong')).toHaveText('搜索');
  await expect(chinese).not.toContainText('Search');
  await page.evaluate(() => {
    const w = window as any;
    w.emitTestEvent('update-status', { ...w.update, body: '中文\n\nEnglish' });
  });
  await expect(chinese.locator(':scope > div > p')).toHaveText(['中文', 'English']);
});

for (const width of [510, 820]) {
  test(`release notes push the About settings down smoothly at ${width}px`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await page.setViewportSize({ width, height: 600 });
    await openSettings(page);
    await page.getByRole('button', { name: 'About', exact: true }).click();
    await page.evaluate(() => {
      const w = window as any;
      w.update = {
        ...w.update,
        available: true,
        latestVersion: '3.0.0',
        body: '### New\n\n- One\n- Two\n- Three\n- Four\n- Five\n- Six\n- Seven\n- Eight',
      };
    });
    await page.getByRole('button', { name: 'Check for updates' }).click();
    const film = await record(page, { below: 'label:has(#auto-check-updates)' }, () =>
      page.evaluate(() => (window as any).finishCheck())
    );
    expectMotion(film, { below: 'smooth' });
  });
}

test('update failures stay visible when the final status arrives after the error', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.update = { ...w.update, available: true, latestVersion: '2.6.0' };
    w.updateError = 'Failed to download the update: timeout';
  });
  await openSettings(page);
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const install = page.getByRole('button', { name: 'Install update', exact: true });
  await install.click();
  const failure = page.getByText('Download failed. Check your connection and try again.');
  await expect(failure).toBeVisible();
  await page.evaluate(() => {
    const w = window as any;
    w.emitTestEvent('update-status', { ...w.update, body: 'Final status received' });
    w.updateError = 'Failed to verify the update: signature';
  });
  await expect(page.getByText('Final status received')).toBeVisible();
  await expect(failure).toBeVisible();
  await install.click();
  await expect(
    page.getByText('Update signature verification failed. Installation stopped.')
  ).toBeVisible();
  await expect(failure).toHaveCount(0);
});

test('an installed update keeps the restart button after switching tabs', async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.update = { ...w.update, available: true, latestVersion: '2.6.0' };
  });
  await openSettings(page);
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const row = page.locator('.settings-shell main div:has(> img)').filter({ hasText: 'v2.5.3' });
  await expect(row.getByText('Update available 2.6.0')).toBeVisible();
  await row.getByRole('button', { name: 'Install update', exact: true }).click();
  const restart = row.getByRole('button', { name: 'Restart now', exact: true });
  await expect(restart).toBeVisible();
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByRole('button', { name: 'About', exact: true }).click();
  await expect(restart).toBeVisible();
  await expect(page.getByRole('button', { name: 'Install update', exact: true })).toHaveCount(0);
});

test('expanding What’s New keeps About content in place when the scrollbar appears', async ({
  page,
}) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'About', exact: true }).click();
  await page.addStyleTag({
    content: `
      .settings-sheet main { scrollbar-width: auto; scrollbar-color: auto; }
      .settings-sheet main::-webkit-scrollbar { width: 12px; }
    `,
  });
  const main = page.locator('.settings-sheet main');
  const toggle = main.getByRole('button', { name: 'What’s new' });
  const measure = () =>
    toggle.evaluate((node) => {
      const { left, right } = node.getBoundingClientRect();
      const scroller = node.closest('main')!;
      return { left, right, scrolls: scroller.scrollHeight > scroller.clientHeight };
    });
  await expect(toggle).toBeVisible();
  const before = await measure();
  expect(before.scrolls).toBe(false);
  await toggle.click();
  await expect.poll(measure).toEqual({ ...before, scrolls: true });
});

test('wheel scrolling stays inside the settings page', async ({ page }) => {
  await page.setViewportSize({ width: 820, height: 360 });
  await openSettings(page);
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  await expectFixedWindow(page);
  await expectInternalScroll(page.locator('.settings-shell'), page.locator('.settings-shell main'));
});

test('tabs restore their own scroll position', async ({ page }) => {
  await page.setViewportSize({ width: 820, height: 360 });
  await openSettings(page);
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  const content = page.locator('.settings-shell main');
  const previousScroll = await content.evaluate((main) => {
    main.scrollTop = 90;
    return main.scrollTop;
  });
  expect(previousScroll).toBeGreaterThan(0);
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await expect.poll(() => content.evaluate((main) => main.scrollTop)).toBe(0);
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  await expect.poll(() => content.evaluate((main) => main.scrollTop)).toBe(previousScroll);
});

test('QuickBar privacy changes preserve local edits without enabling automatic paste again', async ({
  page,
}) => {
  await page.addInitScript(() =>
    Object.defineProperty(navigator, 'userAgent', { get: () => 'Mac' })
  );
  await openSettings(page);
  await expect(page.getByRole('button', { name: 'Open System Settings' })).toBeVisible();
  await page.getByRole('button', { name: 'Clipboard', exact: true }).click();
  await page.locator('#skip-secrets').uncheck();
  await page.evaluate(() => {
    const w = window as any;
    w.settings.ignoredApps = ['Notes'];
    w.settings.autoPaste = false;
    w.emitTestEvent('settings-changed');
  });
  await expect(page.getByText('Notes', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Open System Settings' })).toHaveCount(0);
  await expect(page.getByRole('radio', { name: 'Copy', exact: true })).toBeChecked();
  expect(await calls(page, 'update_settings')).toEqual([
    { cmd: 'update_settings', args: { settings: { skipSecrets: false } } },
  ]);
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
  await openSettings(page);
  await page.getByRole('button', { name: 'About', exact: true }).click();
  await expect(page.getByText('Downloading 70%')).toBeVisible();
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const bar = page.locator('.settings-shell main div:has(> img)').getByRole('progressbar');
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
  await openSettings(page);
  await page.evaluate(() => {
    (window as any).holdSave = true;
  });
  await page.locator('#enable-autostart').check();
  await expect.poll(async () => (await calls(page, 'update_settings')).length).toBe(1);
  const saving = page.locator('.settings-shell aside [role=status]');
  await expect(saving).toHaveText('Saving');
  await expect(saving.locator('svg')).toBeVisible();
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  await page.locator('#globalShortcut-record').click();
  await page.keyboard.press('Control+Shift+K');
  await expect(
    page.getByRole('group', { name: 'Open ClipLeaf' }).getByText('K', { exact: true })
  ).toBeVisible();
  expect(await calls(page, 'enable_global_shortcut')).toEqual([]);
  await page.evaluate(() => (window as any).finishSave());
  await expect.poll(async () => (await calls(page, 'enable_global_shortcut')).length).toBe(1);
  await expect(saving).toBeEmpty();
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

test.describe('Devices', () => {
  test.beforeEach(async ({ page }) => {
    await openSettings(page);
    await page.getByRole('button', { name: 'Devices' }).click();
    await expect(page.getByRole('button', { name: 'Add computer' })).toBeVisible();
  });

  test('adding a computer shows the saved choices and warns before pairing', async ({ page }) => {
    await page.evaluate(() => {
      const w = window as any;
      Object.assign(w.syncStatus, {
        devices: [{ ...w.peer, id: 'home', name: 'Home' }],
        receiveToClipboard: false,
        syncHistory: true,
        syncFavorites: true,
      });
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
    });
    const dialog = page.getByRole('dialog');
    await page.getByText('Enter pairing code', { exact: true }).click();
    await expect(dialog).toContainText('Favorites will also sync');
    await page.keyboard.press('Escape');
    await page.getByText('Add computer').click();
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    await expect(dialog).toContainText('Favorites will also sync');
    await page.evaluate(() => (window as any).finishPairing());
    await expect(dialog.getByRole('switch', { name: 'Shared clipboard' })).not.toBeChecked();
    await expect(dialog.getByRole('switch', { name: 'Sync history' })).toBeChecked();
    await expect(dialog.getByRole('switch', { name: 'Sync favorites' })).toBeChecked();
    await expect(dialog.getByText('Set up later')).toHaveCount(0);
    await dialog.getByText('Done').click();
    await expect(dialog).toBeHidden();
    expect(await calls(page, 'set_sync_choices')).toEqual([]);
  });

  test('pairing follows the roster until the paired computer leaves', async ({ page }) => {
    await page.getByText('Add computer').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    await page.evaluate(() => (window as any).finishPairing());
    await expect(dialog).toContainText('Paired with Office PC');
    await dialog.getByRole('switch', { name: 'Sync history' }).check();
    await dialog.getByRole('switch', { name: 'Sync favorites' }).check();
    await page.evaluate(() => {
      const w = window as any;
      w.syncStatus.devices[0].name = 'Study';
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
    });
    await expect(dialog).toContainText('Paired with Study');
    await expect(dialog.getByText('Done')).toBeEnabled();
    await page.evaluate(() => {
      const w = window as any;
      w.syncStatus.devices = [{ ...w.peer, id: 'other' }];
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
    });
    await expect(dialog).toBeHidden();
    await expect(page.getByText('Study left the group.')).toBeVisible();
    expect(await calls(page, 'set_sync_choices')).toEqual([]);
  });

  test('duplicate computer names show matching numbers through removal', async ({ page }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.syncStatus.device = { ...w.syncStatus.device, id: 'aa123456', name: w.peer.name };
      w.syncStatus.devices = ['bb123456', 'cc789012'].map((id) => ({ ...w.peer, id }));
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
    });
    for (const suffix of ['a123456', 'b123456', '789012']) {
      await expect(page.getByText('#' + suffix, { exact: true })).toBeVisible();
    }
    await page.getByRole('button', { name: 'Manage Office PC #b123456' }).click();
    await page.getByRole('menuitem', { name: 'Remove' }).click();
    await expect(page.getByText('Remove Office PC #b123456?')).toBeVisible();
    await page.getByRole('button', { name: 'Remove', exact: true }).click();
    expect(await calls(page, 'remove_sync_device')).toEqual([
      { cmd: 'remove_sync_device', args: { id: 'bb123456' } },
    ]);
  });

  test('a late rename leaves the next editor alone', async ({ page }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.syncStatus.devices = [w.peer];
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
      const invoke = w.__TAURI_INTERNALS__.invoke;
      w.__TAURI_INTERNALS__.invoke = async (cmd: string, args: unknown) => {
        if (cmd === 'rename_sync_device')
          await new Promise((resolve) => (w.finishRename = resolve));
        return invoke(cmd, args);
      };
    });
    const rename = async (name: string) => {
      await page.getByRole('button', { name: 'Manage ' + name }).click();
      await page
        .getByRole('menu', { name: 'Manage ' + name })
        .getByRole('menuitem', { name: 'Rename' })
        .click();
    };
    const input = page.getByLabel('Computer name');
    await rename('Office PC');
    await input.fill('Office2');
    await input.press('Enter');
    await page.waitForFunction(() => !!(window as any).finishRename);
    await expect(input).not.toBeFocused();
    await page.keyboard.press('Escape');
    await rename('MacBook Pro');
    await expect(input).toBeEditable();
    await input.fill('Draft');
    await page.evaluate(() => (window as any).finishRename());
    await expect(page.getByText('Office2', { exact: true })).toBeVisible();
    await expect(input).toHaveValue('Draft');
  });

  test('pairing survives window blur and refocus', async ({ page }) => {
    await page.getByRole('button', { name: 'Add computer' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    await page.evaluate(() => {
      window.dispatchEvent(new Event('blur'));
      window.dispatchEvent(new Event('focus'));
    });
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    expect(await calls(page, 'cancel_pairing')).toEqual([]);
    expect((await calls(page, 'set_window_held')).map((call) => call.args.held)).toEqual([true]);
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    expect((await calls(page, 'set_window_held')).map((call) => call.args.held)).toEqual([
      true,
      false,
    ]);
  });

  test('one-time code expires, regenerates and cancels on close or window hide', async ({
    page,
  }) => {
    const add = page.getByRole('button', { name: 'Add computer' });
    await page.clock.install();
    await add.click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    await expect(dialog).toContainText(/\d+:\d\d remaining/);
    await dialog.getByRole('button', { name: 'Copy' }).click();
    await expect
      .poll(() => calls(page, 'copy_plain_text'))
      .toEqual([{ cmd: 'copy_plain_text', args: { text: 'ABCD 2345 EFGH' } }]);
    await page.clock.fastForward(601_000);
    await expect(dialog).toContainText('expired');
    await page.evaluate(() => {
      const w = window as any;
      w.pairingCode = '5678ABCD2345';
    });
    await dialog.getByText('Generate new code').click();
    await expect(dialog).toContainText('5678 ABCD 2345');
    await page.keyboard.press('Escape');
    await expect(add).toBeFocused();
    await expect.poll(() => calls(page, 'cancel_pairing')).toHaveLength(1);
    await add.click();
    await expect(dialog).toContainText('5678 ABCD 2345');
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(dialog).toBeHidden();
    await expect.poll(() => calls(page, 'cancel_pairing')).toHaveLength(2);
  });

  test('Chinese sync settings keep the clipboard choice when enabling favorites', async ({
    page,
  }) => {
    await page.getByRole('button', { name: 'General', exact: true }).click();
    await page.getByText('简体中文', { exact: true }).click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN');
    await page.evaluate(() => {
      const w = window as any;
      Object.assign(w.syncStatus, {
        devices: [w.peer],
        receiveToClipboard: true,
        favorites: 8,
        keptFavorites: 1,
      });
    });
    await page.getByRole('button', { name: '同步电脑', exact: true }).click();
    await expect(page.getByRole('switch', { name: '同步历史记录' })).not.toBeChecked();
    await page.getByRole('switch', { name: '同步收藏' }).check();
    await expect(page.getByText('有 1 条收藏可能含有密钥，将留在本机。')).toBeVisible();
    await expect(page.getByRole('switch', { checked: true })).toHaveCount(2);
    await expect(
      page.getByRole('switch', { name: '共享剪贴板', exact: true })
    ).toHaveAccessibleDescription(
      '在线时，其他电脑复制的内容可直接粘贴，也会保存在本机历史记录中。'
    );
    await expect(page.getByRole('button', { name: '连接手机' })).toBeVisible();
  });

  test('first pairing starts live clipboard only after confirmation', async ({ page }) => {
    await page.getByText('Add computer').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    await page.evaluate(() => (window as any).finishPairing());
    await expect(dialog.getByRole('switch', { name: 'Shared clipboard' })).toBeChecked();
    await expect(dialog.getByRole('switch', { checked: true })).toHaveCount(1);
    expect(await calls(page, 'set_sync_choices')).toEqual([]);
    await dialog.getByText('Done').click();
    await expect(dialog).toBeHidden();
    expect(await calls(page, 'set_sync_choices')).toEqual([
      {
        cmd: 'set_sync_choices',
        args: { receiveToClipboard: true, syncHistory: false, syncFavorites: false },
      },
    ]);
  });

  test('the host can set up live clipboard only after dismissing pairing', async ({ page }) => {
    await page.getByText('Add computer').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    await page.evaluate(() => (window as any).finishPairing());
    await expect(dialog).toContainText('Paired with Office PC');
    await expect(dialog.getByRole('switch', { name: 'Sync favorites' })).toBeVisible();
    await expect(dialog.getByRole('button', { name: 'Set up later' })).toBeVisible();
    await expect(dialog.getByRole('switch')).toHaveCount(3);
    await expect(dialog.getByRole('switch', { checked: true })).toHaveCount(1);
    await expect(dialog.getByRole('switch').first()).toBeFocused();
    await dialog.getByRole('switch', { name: 'Sync history' }).check();
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    expect(await calls(page, 'cancel_pairing', 'set_sync_choices')).toEqual([]);
    await page.getByRole('button', { name: 'General', exact: true }).click();
    await page.getByRole('button', { name: 'Devices' }).click();
    await expect(page.getByRole('switch')).toHaveCount(3);
    await expect(page.getByRole('switch', { checked: true })).toHaveCount(0);
    await page.getByRole('switch', { name: 'Shared clipboard' }).check();
    await expect
      .poll(() => calls(page, 'set_sync_choices'))
      .toEqual([
        {
          cmd: 'set_sync_choices',
          args: { receiveToClipboard: true, syncHistory: false, syncFavorites: false },
        },
      ]);
  });

  test('joining normalizes pasted codes and saves the three switches independently', async ({
    page,
  }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.holdPairing = true;
      w.syncStatus.favorites = 128;
      w.syncStatus.keptFavorites = 3;
    });
    const enter = page.getByText('Enter pairing code', { exact: true });
    await enter.click();
    const input = page.getByRole('textbox', { name: 'Pairing code' });
    await expect(input).toBeFocused();
    await input.pressSequentially('abcd23');
    await expect(input).toHaveValue('ABCD 23');
    expect(await calls(page, 'join_with_code')).toEqual([]);
    await input.fill('abcd-2345 efgh');
    await expect(input).toHaveValue('ABCD 2345 EFGH');
    await expect(page.getByText('Connecting…')).toBeVisible();
    expect(await calls(page, 'join_with_code')).toEqual([
      { cmd: 'join_with_code', args: { code: 'ABCD2345EFGH' } },
    ]);
    await page.evaluate(() => (window as any).acceptPairing());
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('Paired with Office PC');
    await expect(dialog).toContainText('128 favorites on this computer');
    await expect(dialog.getByRole('switch', { checked: true })).toHaveCount(1);
    await expect(dialog.getByRole('switch', { name: 'Shared clipboard' })).toBeChecked();
    await dialog.getByRole('switch', { name: 'Sync favorites' }).check();
    await expect(dialog).toContainText(/3 favorites.*secret keys/);
    await dialog.getByRole('switch', { name: 'Sync history' }).check();
    await dialog.getByText('Done').click();
    await expect(enter).toBeFocused();
    await expect(page.getByRole('switch', { checked: true })).toHaveCount(3);
    await page.getByRole('switch', { name: 'Sync favorites' }).uncheck();
    await expect(page.getByText(/secret keys/)).toHaveCount(0);
    const history = page.getByRole('switch', { name: 'Sync history' });
    await history.uncheck();
    const shared = page.getByRole('switch', { name: 'Shared clipboard', exact: true });
    await expect(shared).toBeChecked();
    await expect(shared).toHaveAccessibleDescription(
      'While online, paste what you copy on other computers and keep it in local history.'
    );
    await shared.uncheck();
    await expect
      .poll(async () => (await calls(page, 'set_sync_choices')).map((call) => call.args))
      .toEqual([
        { receiveToClipboard: true, syncHistory: true, syncFavorites: true },
        { receiveToClipboard: true, syncHistory: true, syncFavorites: false },
        { receiveToClipboard: true, syncHistory: false, syncFavorites: false },
        { receiveToClipboard: false, syncHistory: false, syncFavorites: false },
      ]);
    await page.evaluate(() => {
      (window as any).failChoices = true;
    });
    await history.click();
    await expect(page.getByRole('alert')).toContainText('Operation failed');
    await expect(page.getByRole('switch', { checked: true })).toHaveCount(0);
  });

  test('pairing errors keep input available and event failures allow regeneration', async ({
    page,
  }) => {
    await page.getByText('Enter pairing code').click();
    const dialog = page.getByRole('dialog');
    const input = dialog.getByRole('textbox');
    for (const [code, message] of Object.entries({
      pairing_code_invalid: 'Invalid pairing code',
      pairing_unreachable: 'Cannot reach',
      pairing_rejected: 'Pairing failed',
      pairing_expired: 'expired',
      pairing_both_grouped: 'already paired',
      pairing_cancelled: 'cancelled',
      unexpected: 'Operation failed',
    })) {
      await page.evaluate((value) => {
        (window as any).pairingError = value;
      }, code);
      await input.fill('');
      await input.fill('abcd2345efgh');
      await expect(dialog.getByRole('alert')).toContainText(message);
      await expect(input).toBeEditable();
      if (code === 'pairing_unreachable') {
        const before = (await calls(page, 'join_with_code')).length;
        await dialog.getByRole('button', { name: 'Try again' }).click();
        await expect
          .poll(async () => (await calls(page, 'join_with_code')).length)
          .toBe(before + 1);
      } else if (code === 'pairing_code_invalid') {
        await expect(dialog.getByRole('button', { name: 'Try again' })).toHaveCount(0);
      }
    }
    await page.keyboard.press('Escape');
    await page.getByText('Add computer').click();
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    await page.evaluate(() =>
      (window as any).emitTestEvent('pairing-finished', { error: 'pairing_rejected' })
    );
    await expect(dialog.getByRole('alert')).toContainText('Pairing failed');
    await dialog.getByText('Generate new code').click();
    await expect(dialog).toContainText('ABCD 2345 EFGH');
  });

  test('device menu fades out inert and closes immediately with reduced motion', async ({
    page,
  }) => {
    await page.evaluate(() => {
      const w = window as any;
      Object.assign(w.syncStatus, {
        devices: [w.peer],
        receiveToClipboard: true,
        syncFavorites: false,
      });
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
    });
    const manage = page.getByRole('button', { name: 'Manage Office PC' });
    for (const reducedMotion of ['no-preference', 'reduce'] as const) {
      await page.emulateMedia({ reducedMotion });
      await manage.click();
      const menu = page.getByRole('menu');
      await expect(menu.getByRole('menuitem').first()).toBeFocused();
      const close = await menu.evaluate(async (el) => {
        while (el.getAnimations().length) await new Promise(requestAnimationFrame);
        el.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        );
        await new Promise(requestAnimationFrame);
        const inert = el.hasAttribute('inert');
        const blocked = getComputedStyle(el).pointerEvents === 'none';
        for (let frame = 0; el.isConnected && frame < 10; frame++) {
          for (const animation of el.getAnimations()) {
            const effect = animation.effect as KeyframeEffect;
            if (effect.getTiming().duration === 100) {
              return { inert, blocked, opacity: Number(effect.getKeyframes().at(-1)?.opacity) };
            }
          }
          await new Promise(requestAnimationFrame);
        }
        return null;
      });
      expect(close).toEqual(
        reducedMotion === 'reduce' ? null : { inert: true, blocked: true, opacity: 0 }
      );
      await expect(page.locator('[role=menu]')).toHaveCount(0);
      await expect(manage).toBeFocused();
    }
  });

  test('a phone connects without paired computers and disconnects', async ({ page }) => {
    const connect = page.getByRole('button', { name: 'Connect phone' });
    await expect(connect).toHaveCount(1);
    await connect.click();
    const dialog = page.locator('.settings-shell main');
    await expect(dialog.getByRole('img', { name: 'QR code to connect your phone' })).toBeVisible();
    await expect(dialog).toContainText('Scan with your phone camera');
    expect(await calls(page, 'set_window_held')).toEqual([]);
    expect(await calls(page, 'cancel_phone_link')).toHaveLength(0);
    await page.evaluate(() => (window as any).connectPhone('iPhone'));
    await expect(dialog.getByRole('img')).toBeHidden();
    await expect(page.getByRole('status').filter({ hasText: 'Connected to iPhone' })).toBeVisible();
    const disconnect = page.getByRole('button', { name: 'Disconnect', exact: true });
    await expect(disconnect).toBeFocused();
    await expect(connect).toHaveAttribute('aria-current', 'page');
    expect(await calls(page, 'cancel_phone_link')).toHaveLength(0);
    await disconnect.click();
    await expect(dialog.getByRole('button', { name: 'Connect phone' })).toBeFocused();
    expect(await calls(page, 'disconnect_phone')).toHaveLength(1);
    await expect(page.getByText('iPhone', { exact: true })).toHaveCount(0);
  });

  test('paired computers and phone have separate settings and a failed code can retry', async ({
    page,
  }) => {
    await page.evaluate(() => {
      const w = window as any;
      Object.assign(w.syncStatus, {
        devices: [w.peer],
        receiveToClipboard: true,
        syncFavorites: false,
      });
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
      w.phoneLinkError = 'Relay unavailable';
    });
    const add = page.getByRole('button', { name: 'Add computer' });
    const connect = page.getByRole('button', { name: 'Connect phone' });
    await expect(page.getByText('Share with your phone')).toHaveCount(0);
    await expect(add).toBeVisible();
    await expect(connect).toBeVisible();
    await connect.click();
    const dialog = page.locator('.settings-shell main');
    await expect(dialog.getByRole('alert')).toHaveText('Couldn’t create the QR code. Try again.');
    await page.evaluate(() => ((window as any).phoneLinkError = null));
    await dialog.getByRole('button', { name: 'Try again' }).click();
    await expect(dialog.getByRole('img')).toBeVisible();
    await page.evaluate(() => (window as any).connectPhone('Android'));
    await expect(dialog.getByRole('img')).toBeHidden();
    await expect(dialog.getByRole('status')).toContainText('Connected to Android');
    await expect(connect).toHaveAttribute('aria-current', 'page');
  });

  test('live status, keyboard menus, rename, remove and leave', async ({ page }) => {
    await page.setViewportSize({ width: 480, height: 460 });
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.evaluate(() => {
      const w = window as any;
      const date = new Date();
      date.setDate(date.getDate() - 1);
      date.setHours(12, 40);
      Object.assign(w.syncStatus, {
        devices: [
          w.peer,
          {
            ...w.peer,
            id: 'home',
            platform: 'linux',
            name: 'Home',
            connected: false,
            lastSeen: date.getTime() / 1000,
          },
          {
            ...w.peer,
            id: 'studio',
            platform: 'macos',
            name: 'Studio',
            connected: false,
            lastSeen: null,
          },
        ],
        receiveToClipboard: true,
        syncFavorites: false,
      });
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
    });
    await expect(page.getByText('Connected', { exact: true })).toBeVisible();
    await expect(page.getByText(/Last online: Yesterday/)).toBeVisible();
    await expect(page.getByText('Not connected yet', { exact: true })).toBeVisible();
    await page.evaluate(() => {
      const w = window as any;
      w.syncStatus.devices[1].connected = true;
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
    });
    await expect(page.getByText('Connected', { exact: true })).toHaveCount(2);
    expect(
      await page.locator('.settings-shell main').evaluate((el) => el.scrollWidth <= el.clientWidth)
    ).toBe(true);
    for (const [from, to] of [
      ['MacBook Pro', 'Work Mac'],
      ['Office PC', 'Desktop'],
    ]) {
      await page.getByRole('button', { name: 'Manage ' + from }).press('Enter');
      await expect(
        page.getByRole('menu', { name: 'Manage ' + from }).getByRole('menuitem', { name: 'Rename' })
      ).toBeFocused();
      await page.keyboard.press('Enter');
      const name = page.getByRole('textbox', { name: 'Computer name' });
      await expect(name).toBeFocused();
      await name.fill('  ' + to + '  ');
      await name.press('Enter');
      await expect(page.getByRole('button', { name: 'Manage ' + to })).toBeVisible();
    }
    expect((await calls(page, 'rename_sync_device')).map((call) => call.args)).toEqual([
      { id: null, name: 'Work Mac' },
      { id: 'office', name: 'Desktop' },
    ]);
    for (const [device, action] of [
      ['Desktop', 'Remove'],
      ['Work Mac', 'Leave sync'],
    ]) {
      const manage = page.getByRole('button', { name: 'Manage ' + device });
      await manage.click();
      await page.keyboard.press('ArrowDown');
      await expect(page.getByRole('menuitem', { name: action })).toBeFocused();
      await page.keyboard.press('Enter');
      const confirm = page.getByRole('alertdialog');
      await expect(confirm).toContainText('Existing history will be kept');
      await expect(confirm.getByText('Cancel')).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(manage).toBeFocused();
      await manage.click();
      await page.getByRole('menuitem', { name: action }).click();
      await confirm.getByRole('button', { name: action }).click();
      await expect(manage).toBeHidden();
    }
    expect(await calls(page, 'remove_sync_device', 'leave_sync_group')).toEqual([
      { cmd: 'remove_sync_device', args: { id: 'office' } },
      { cmd: 'leave_sync_group', args: {} },
    ]);
    await expect(page.getByRole('switch')).toHaveCount(0);
  });

  test('offline computers last online over thirty days ago show a stale hint', async ({ page }) => {
    await page.evaluate(() => {
      const w = window as any;
      const now = Date.now() / 1000;
      Object.assign(w.syncStatus, {
        devices: [
          {
            ...w.peer,
            id: 'old',
            name: 'Old PC',
            connected: false,
            lastSeen: now - 31 * 86400,
          },
          {
            ...w.peer,
            id: 'recent',
            name: 'Recent PC',
            connected: false,
            lastSeen: now - 29 * 86400,
          },
        ],
        receiveToClipboard: true,
        syncFavorites: false,
      });
      w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
    });
    const hint = 'This computer may no longer be in use, or may have removed this one.';
    await expect(page.getByText('Old PC', { exact: true }).locator('..')).toContainText(hint);
    await expect(page.getByText('Recent PC', { exact: true }).locator('..')).not.toContainText(
      hint
    );
  });
});

test('screenshots cover the devices page with a phone and the QR code', async ({ page }, info) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.settings.locale = 'zh-CN';
  });
  await openSettings(page);
  await page.getByRole('button', { name: '同步电脑', exact: true }).click();
  const connect = page.locator('.settings-shell aside').getByRole('button', { name: '连接手机' });
  await expect(connect).toBeVisible();
  await page.screenshot({ path: info.outputPath('settings-devices-phone-empty.png') });
  await connect.click();
  const dialog = page.locator('.settings-shell main');
  await expect(dialog.getByRole('img', { name: '扫码连接手机' })).toBeVisible();
  await page.screenshot({
    path: info.outputPath('settings-devices-phone-qr.png'),
    animations: 'disabled',
  });
  await page.getByRole('button', { name: '同步电脑', exact: true }).click();
  await expect(dialog.getByRole('img', { name: '扫码连接手机' })).toBeHidden();
  await connect.click();
  await page.setViewportSize({ width: 820, height: 720 });
  await page.evaluate(() => {
    const w = window as any;
    Object.assign(w.syncStatus, {
      devices: [
        { ...w.peer, name: '办公电脑', connected: true },
        {
          ...w.peer,
          id: 'home',
          name: '家里的台式机',
          connected: false,
          lastSeen: Date.now() / 1000 - 3600,
        },
      ],
      receiveToClipboard: true,
      syncFavorites: true,
    });
    w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
    w.connectPhone('iPhone');
  });
  await expect(page.getByRole('button', { name: '断开', exact: true })).toBeVisible();
  await page.mouse.move(0, 0);
  await page.screenshot({
    path: info.outputPath('settings-devices-phone-light.png'),
    animations: 'disabled',
  });
  await page.evaluate(() => {
    localStorage.setItem('theme', 'dark');
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'dark' }));
  });
  await expect(page.locator('html')).toHaveClass(/dark/);
  await page.screenshot({
    path: info.outputPath('settings-devices-phone-dark.png'),
    animations: 'disabled',
  });
  await page.getByRole('button', { name: '断开', exact: true }).click();
  await expect(connect).toBeVisible();
  await page.mouse.move(0, 0);
  await page.screenshot({
    path: info.outputPath('settings-devices-phone-buttons-dark.png'),
    animations: 'disabled',
  });
});

test('paste previous shortcut records, rejects duplicates and clears', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
  const previous = page.getByRole('group', { name: 'Paste previous item' });
  await expect(previous.getByText('Not set')).toBeVisible();
  await page.locator('#pinnedShortcut-record').click();
  await page.keyboard.press('F10');
  await expect(page.getByRole('group', { name: 'Open favorites' }).getByText('F10')).toBeVisible();
  await page.locator('#previousShortcut-record').click();
  await page.keyboard.press('F9');
  await expect(previous.getByRole('button', { name: 'Paste previous item F9' })).toBeVisible();
  await page.locator('#previousShortcut-record').click();
  await page.keyboard.press('F10');
  await expect(page.getByText('Choose a different shortcut for each action.')).toBeVisible();
  await expect(previous.getByRole('button', { name: 'Paste previous item F9' })).toBeVisible();
  await previous.getByRole('button', { name: 'Clear', exact: true }).click();
  await expect(previous.getByRole('button', { name: 'Paste previous item Not set' })).toBeVisible();
  await expect
    .poll(async () => (await calls(page, 'update_settings')).map((call) => call.args.settings))
    .toEqual([
      { pinnedShortcut: 'F10' },
      { previousShortcut: 'F9' },
      { previousShortcut: 'F10' },
      { previousShortcut: null },
    ]);
});

test('storage hides EcoPaste without a source and reports unknown versions', async ({ page }) => {
  await openSettings(page);
  const storage = page.getByRole('button', { name: 'Storage', exact: true });
  await storage.click();
  await expect.poll(async () => (await calls(page, 'find_ecopaste')).length).toBe(1);
  await expect(page.getByText('Import from EcoPaste')).toHaveCount(0);
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.evaluate(() => ((window as any).unsupportedEco = true));
  await storage.click();
  await expect(page.getByText('Unsupported EcoPaste database version.')).toBeVisible();
});

test('storage shows EcoPaste capacity and stops after committed progress', async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.settings.locale = 'zh-CN';
    w.ecoSource = { total: 1234, favorites: 50, recent: 800, limited: true };
    w.holdEco = true;
  });
  await openSettings(page);
  await page.getByRole('button', { name: '存储', exact: true }).click();
  const row = page.getByRole('region', { name: '从 EcoPaste 导入' });
  await expect(row.getByRole('status')).toHaveText(
    '将导入收藏和最近的 800 条，历史上限可在“记录”页调整'
  );
  await row.scrollIntoViewIfNeeded();
  const height = () => row.evaluate((el) => el.getBoundingClientRect().height);
  const initial = await height();
  await page.screenshot({ path: info.outputPath('settings-ecopaste.png') });
  await row.getByRole('button', { name: '导入' }).click();
  await expect(row.getByRole('status')).toHaveText('正在导入 320 / 1,234');
  expect(await height()).toBe(initial);
  await row.getByRole('button', { name: '停止' }).click();
  await expect(row.getByRole('status')).toHaveText('已停止，已导入 320 条');
  expect(await height()).toBe(initial);
  expect(await calls(page, 'stop_ecopaste_import')).toHaveLength(1);
  await page.getByRole('button', { name: '常规', exact: true }).click();
  await expect(row).toHaveCount(0);
  await page.getByPlaceholder('搜索设置').fill('EcoPaste');
  await expect(row.getByRole('status')).toHaveText('已停止，已导入 320 条');
});

test('storage retries failed EcoPaste import and distinguishes existing and unreadable items', async ({
  page,
}) => {
  await page.setViewportSize({ width: 480, height: 560 });
  await page.addInitScript(() => {
    const w = window as any;
    w.ecoSource = { total: 1234, favorites: 50, recent: 1150, limited: false };
    w.ecoFail = true;
  });
  await openSettings(page);
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  const row = page.getByRole('region', { name: 'Import from EcoPaste' });
  const action = row.getByRole('button', { name: 'Import', exact: true });
  await expect(row.getByRole('status')).toHaveText('Found 1,234 items');
  await settleMotion(page);
  const height = () => row.evaluate((el) => el.getBoundingClientRect().height);
  const initial = await height();
  await action.click();
  await expect(row.getByRole('status')).toHaveText('Import failed. Try again.');
  expect(await height()).toBe(initial);
  await page.evaluate(() => ((window as any).ecoFail = false));
  await action.click();
  await expect(row.getByRole('status')).toHaveText(
    'Imported 1,200, 31 already in ClipLeaf, 3 unreadable'
  );
  expect(await height()).toBe(initial);
  await page.evaluate(
    () => ((window as any).ecoSkips = { secrets: 12, ignored: 0, expired: 2900, full: 1 })
  );
  await action.click();
  await expect(row).toContainText(
    'Not imported: 12 with possible secrets, 2,900 past the retention period, 1 over the history limit.'
  );
});

async function settleMotion(page: Page) {
  await page.waitForFunction(
    () =>
      !document.getAnimations().some((a) => Number.isFinite(a.effect?.getComputedTiming().endTime))
  );
}

test.describe('EcoPaste import motion', () => {
  test.use({ reducedMotion: 'no-preference' });

  for (const locale of ['zh-CN', 'en'] as const) {
    for (const width of [510, 820]) {
      test(`stays in place through retry, import and stop (${locale}, ${width})`, async ({
        page,
      }) => {
        await page.setViewportSize({ width, height: 600 });
        await page.addInitScript((locale) => {
          const w = window as any;
          w.settings.locale = locale;
          w.unsupportedEco = true;
          w.holdEco = true;
        }, locale);
        await openSettings(page);
        const zh = locale === 'zh-CN';
        await page.getByRole('button', { name: zh ? '存储' : 'Storage', exact: true }).click();
        const name = zh ? '从 EcoPaste 导入' : 'Import from EcoPaste';
        const section = `section[aria-label="${name}"]`;
        const row = page.getByRole('region', { name });
        await expect(row.getByRole('status')).toBeVisible();
        await row.scrollIntoViewIfNeeded();
        await settleMotion(page);
        const targets = { title: section + ' h3', button: section + ' button' };

        await page.evaluate(() => Object.assign(window as any, { holdFind: true }));
        const checking = await record(page, targets, () => row.getByRole('button').click());
        expectMotion(checking, { title: 'still', button: 'still' });
        await row.getByRole('button').click();
        expect(await calls(page, 'find_ecopaste')).toHaveLength(2);
        const found = await record(page, targets, () =>
          page.evaluate(() => {
            const w = window as any;
            w.unsupportedEco = false;
            w.ecoSource = { total: 1234, favorites: 50, recent: 1184, limited: false };
            w.finishFind();
          })
        );
        expectMotion(found, { title: 'still', button: 'still' });
        await expect(row.getByRole('status')).toContainText('1,234');
        await settleMotion(page);

        const importing = await record(page, targets, () =>
          row.getByRole('button', { name: zh ? '导入' : 'Import', exact: true }).click()
        );
        expectMotion(importing, { title: 'still', button: 'still' });
        const stop = row.getByRole('button', { name: zh ? '停止' : 'Stop', exact: true });
        const position = await stop.boundingBox();
        const stopping = await record(page, { title: targets.title }, () => stop.click());
        expectMotion(stopping, { title: 'still' });
        expect(await row.getByRole('button').boundingBox()).toEqual(position);
        await expect(row.getByRole('status')).toContainText('320');
      });
    }
  }

  test('says so when a retry finds nothing', async ({ page }) => {
    await page.addInitScript(() => ((window as any).unsupportedEco = true));
    await openSettings(page);
    await page.getByRole('button', { name: 'Storage', exact: true }).click();
    const row = page.getByRole('region', { name: 'Import from EcoPaste' });
    await expect(row).toBeVisible();
    await row.scrollIntoViewIfNeeded();
    await settleMotion(page);
    await page.evaluate(() => ((window as any).unsupportedEco = false));
    const section = 'section[aria-label="Import from EcoPaste"]';
    const film = await record(page, { title: section + ' h3', button: section + ' button' }, () =>
      row.getByRole('button', { name: 'Re-check' }).click()
    );
    expectMotion(film, { title: 'still', button: 'still' });
    await expect(row.getByRole('status')).toHaveText('Nothing to import.');
  });
});

test('storage image cleanup shows breakdown, disables empty ranges, cleans with progress and refreshes', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.storageUsage = {
      total: 420,
      pinned: 24,
      images: 86,
      databaseBytes: 120 * 1024 * 1024,
      imageBytes: 96 * 1024 * 1024,
      receivedBytes: 8 * 1024 * 1024,
      exportBytes: 128 * 1024 * 1024,
    };
    w.imageCleanupOptions = [
      { olderThanDays: 7, images: 42, bytes: 48 * 1024 * 1024 },
      { olderThanDays: 30, images: 18, bytes: 20 * 1024 * 1024 },
      { olderThanDays: 90, images: 0, bytes: 0 },
      { olderThanDays: 0, images: 80, bytes: 90 * 1024 * 1024 },
    ];
    w.holdCleanImages = true;
  });
  await openSettings(page);
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await expect(page.getByText('256.0 MB', { exact: true })).toBeVisible();
  await expect(page.getByText('Received files', { exact: true })).toBeVisible();
  await expect(page.getByText('8.0 MB', { exact: true })).toBeVisible();
  await expect(page.getByText('Export cache', { exact: true })).toBeVisible();
  await expect(page.getByText('128.0 MB', { exact: true })).toBeVisible();
  await expect(page.getByText('96.0 MB', { exact: true })).toBeVisible();
  await expect(page.getByText('24.0 MB', { exact: true })).toBeVisible();

  await page.getByRole('button', { name: 'Clean images', exact: true }).click();
  const group = page.getByRole('radiogroup', { name: 'Choose which images to clean' });
  const radios = group.getByRole('radio');
  await expect(radios).toHaveCount(4);
  await expect(group.getByText('Unused for over 7 days')).toBeVisible();
  await expect(group.getByText('42 images')).toBeVisible();
  await expect(group.getByText('48.0 MB')).toBeVisible();
  await expect(group.getByText('Unused for over 90 days')).toBeVisible();
  await expect(radios.nth(2)).toBeDisabled();
  await expect(
    page.getByText(/Favorites, text, links, and files are kept\. Images on other computers/)
  ).toBeVisible();
  const cleanImages = page.getByRole('button', { name: 'Clean images', exact: true });
  await expect(cleanImages).toHaveCount(1);
  await expect(cleanImages).toBeDisabled();

  await radios.nth(1).check();
  const confirmBtn = page.getByRole('button', { name: 'Clean 18 images (20.0 MB)', exact: true });
  await expect(confirmBtn).toBeEnabled();
  await expect(page.locator('.thumbs button')).toHaveCount(18);
  await page.clock.install();
  await confirmBtn.click();
  await expect(page.getByRole('button', { name: /Undo/ })).toBeVisible();
  expect(await calls(page, 'clean_images')).toEqual([]);
  await page.clock.fastForward(8010);
  await expect(page.getByRole('button', { name: 'Cleaning…' })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Cancel', exact: true })).toBeDisabled();
  await page.evaluate(() => (window as any).finishCleanImages());

  await expect(
    page.getByRole('status').filter({ hasText: 'Cleaned 18 images and freed 20.0 MB' })
  ).toBeVisible();
  await expect(page.getByText('236.0 MB', { exact: true })).toBeVisible();
  await expect(page.getByText('76.0 MB', { exact: true })).toBeVisible();
  expect(await calls(page, 'image_cleanup_options', 'image_cleanup_previews')).toEqual([
    { cmd: 'image_cleanup_options', args: {} },
    { cmd: 'image_cleanup_previews', args: { olderThanDays: 30 } },
  ]);
  const [cleaned] = await calls(page, 'clean_images');
  expect(cleaned.args.olderThanDays).toBe(30);
  expect(cleaned.args.selected).toHaveLength(18);
});

test('storage image cleanup handles empty state and backend errors without faking success', async ({
  page,
}) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await page.getByRole('button', { name: 'Clean images', exact: true }).click();
  await expect(page.getByText('No non-favorite images to clean.')).toBeVisible();
  const radios = page.getByRole('radiogroup').getByRole('radio');
  for (let i = 0; i < 4; i++) {
    await expect(radios.nth(i)).toBeDisabled();
  }
  const cleanImages = page.getByRole('button', { name: 'Clean images', exact: true });
  await expect(cleanImages).toHaveCount(1);
  await expect(cleanImages).toBeDisabled();
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(radios).toHaveCount(0);

  await page.evaluate(() => {
    const w = window as any;
    w.imageCleanupOptions = [
      { olderThanDays: 7, images: 5, bytes: 1024 * 1024 },
      { olderThanDays: 30, images: 0, bytes: 0 },
      { olderThanDays: 90, images: 0, bytes: 0 },
      { olderThanDays: 0, images: 5, bytes: 1024 * 1024 },
    ];
    w.failCleanImages = true;
  });
  await page.getByRole('button', { name: 'Clean images', exact: true }).click();
  await page.getByRole('radiogroup').getByRole('radio').first().check();
  await page.clock.install();
  await page.getByRole('button', { name: /Clean 5 images/ }).click();
  await page.clock.fastForward(8010);
  await expect(page.getByRole('alert')).toContainText('Failed to clear');
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await expect(page.getByRole('alert')).toHaveCount(0);
});

test('screenshots cover storage totals and skipped file favorites', async ({ page }, info) => {
  await page.addInitScript(() => {
    Object.assign((window as any).storageUsage, {
      images: 1,
      imageBytes: 3072,
      exportBytes: 8192,
      receivedBytes: 2048,
    });
  });
  await page.setViewportSize({ width: 640, height: 640 });
  await openSettings(page);
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await expect(page.getByText('14.0 KB', { exact: true })).toBeVisible();
  await page.screenshot({ path: info.outputPath('settings-storage-usage.png') });
  await page.getByRole('button', { name: 'Export favorites', exact: true }).click();
  await expect(
    page.getByText('Exported 3 favorites. Skipped 2 with files from other computers.')
  ).toBeVisible();
  await page.screenshot({ path: info.outputPath('settings-storage-export-skipped.png') });
});

test('screenshots cover theme reveal from pointer and keyboard', async ({ page }, info) => {
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'no-preference' });
  await openSettings(page);
  await page.getByRole('button', { name: 'General', exact: true }).click();
  test.skip(!(await page.evaluate(() => typeof document.startViewTransition === 'function')));
  const root = page.locator('html');
  const dark = page.locator('label').filter({ has: page.getByRole('radio', { name: 'Dark' }) });
  const box = (await dark.boundingBox())!;
  const pause = () =>
    page.addStyleTag({
      content:
        'html.switching-theme::view-transition-new(root) { animation-play-state: paused; animation-delay: -100ms; }',
    });
  let style = await pause();
  const x = Math.floor(box.x + 24);
  const y = Math.floor(box.y + box.height / 2);
  await page.mouse.click(x, y);
  await expect(root).toHaveClass(/switching-theme/);
  await expect(root).toHaveClass(/dark/);
  const origin = () => root.evaluate((el) => el.style.getPropertyValue('--theme-origin'));
  expect(await origin()).toBe(x + 'px ' + y + 'px');
  const radius = await root.evaluate((el) =>
    parseFloat(el.style.getPropertyValue('--theme-radius'))
  );
  const viewport = page.viewportSize()!;
  expect(radius).toBeCloseTo(
    Math.hypot(Math.max(x, viewport.width - x), Math.max(y, viewport.height - y))
  );
  await expect(dark).toHaveCSS('transition-duration', '0s');
  await page.screenshot({ path: info.outputPath('settings-theme-reveal.png') });
  await style.evaluate((el) => el.parentNode!.removeChild(el));
  await expect(root).not.toHaveClass(/switching-theme/);
  const pink = page.locator('label').filter({ has: page.getByRole('radio', { name: 'Pink' }) });
  const rect = (await pink.boundingBox())!;
  style = await pause();
  await page.getByRole('radio', { name: 'Dark' }).press('ArrowRight');
  await expect(root).toHaveClass(/light-pink/);
  expect(await origin()).toBe(rect.x + rect.width / 2 + 'px ' + (rect.y + rect.height / 2) + 'px');
  await style.evaluate((el) => el.parentNode!.removeChild(el));
  await expect(root).not.toHaveClass(/switching-theme/);
});

test('theme changes from other windows apply without being written back', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await openSettings(page);
  const root = page.locator('html');
  await expect(root).toHaveClass(/dark/);
  await page.evaluate(() => {
    const w = window as any;
    w.themeWrites = [];
    const setItem = Storage.prototype.setItem;
    Storage.prototype.setItem = function (key: string, value: string) {
      if (key === 'theme') w.themeWrites.push(value);
      return setItem.call(this, key, value);
    };
    for (const value of ['dark', 'light', 'light-pink', 'light'])
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: value }));
  });
  await expect(root).not.toHaveClass(/dark|light-pink/);
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page
    .getByRole('radiogroup', { name: 'Theme' })
    .getByText('System', { exact: true })
    .click();
  await expect(root).toHaveClass(/dark/);
  expect(await page.evaluate(() => (window as any).themeWrites)).toEqual(['system']);
});

test('theme changes immediately with reduced motion or without View Transitions', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await openSettings(page);
  await page.getByRole('button', { name: 'General', exact: true }).click();
  const root = page.locator('html');
  await page.evaluate(() => {
    const w = window as any;
    w.transitions = 0;
    const original = document.startViewTransition?.bind(document);
    if (original)
      document.startViewTransition = (callback) => {
        w.transitions++;
        return original(callback);
      };
  });
  await page.getByText('Dark', { exact: true }).click();
  await expect(root).toHaveClass(/\bdark\b/);
  await page.emulateMedia({ reducedMotion: 'no-preference', colorScheme: 'light' });
  await page.evaluate(() =>
    window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: 'system' }))
  );
  await expect(root).not.toHaveClass(/dark/);
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect(root).toHaveClass(/\bdark\b/);
  expect(await page.evaluate(() => (window as any).transitions)).toBe(0);
  await page.evaluate(() =>
    Object.defineProperty(document, 'startViewTransition', { value: undefined })
  );
  await page.getByText('Pink', { exact: true }).click();
  await expect(root).toHaveClass(/\blight-pink\b/);
});

test('screenshots cover all settings tabs in light, dark, storage cleanup states and narrow window', async ({
  page,
}, testInfo) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'userAgent', { get: () => 'Mac' });
    const w = window as any;
    w.accessLevel = 'full';
    w.settings.locale = 'zh-CN';
    w.settings.maxHistoryItems = 5000;
    w.settings.historyRetentionDays = 30;
    w.settings.pinnedShortcut = 'CommandOrControl+Shift+F';
    w.settings.previousShortcut = 'Alt+V';
    w.settings.ignoredApps = ['1Password', 'Keychain Access'];
    w.settings.cleanTrackingLinks = true;
    w.settings.trackingExcludedDomains = ['internal.example.com'];
    w.storageUsage = {
      total: 1240,
      pinned: 36,
      images: 184,
      databaseBytes: Math.round(128.4 * 1024 * 1024),
      imageBytes: Math.round(96.2 * 1024 * 1024),
      receivedBytes: Math.round(18.6 * 1024 * 1024),
      exportBytes: 12 * 1024 * 1024,
    };
    w.imageCleanupOptions = [
      { olderThanDays: 7, images: 64, bytes: Math.round(42.5 * 1024 * 1024) },
      { olderThanDays: 30, images: 28, bytes: Math.round(19.8 * 1024 * 1024) },
      { olderThanDays: 90, images: 0, bytes: 0 },
      { olderThanDays: 0, images: 170, bytes: Math.round(88.6 * 1024 * 1024) },
    ];
    Object.assign(w.syncStatus, {
      devices: [
        { ...w.peer, name: '办公电脑', connected: true },
        {
          ...w.peer,
          id: 'home',
          name: '家里的台式机',
          connected: false,
          lastSeen: Date.now() / 1000 - 3600,
        },
      ],
      receiveToClipboard: true,
      syncFavorites: true,
    });
  });

  await page.setViewportSize({ width: 820, height: 600 });
  await openSettings(page);
  await expect(page.locator('#enable-autostart')).toBeVisible();

  const tabs = [
    { id: 'general', label: '常规' },
    { id: 'shortcuts', label: '快捷键' },
    { id: 'clipboard', label: '记录' },
    { id: 'devices', label: '同步电脑' },
    { id: 'storage', label: '存储' },
    { id: 'about', label: '关于' },
  ] as const;

  const setTheme = async (theme: 'light' | 'dark' | 'light-pink') => {
    await page.evaluate((value) => {
      localStorage.setItem('theme', value);
      window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: value }));
    }, theme);
    if (theme === 'dark') await expect(page.locator('html')).toHaveClass(/dark/);
    else if (theme === 'light-pink') await expect(page.locator('html')).toHaveClass(/light-pink/);
    else await expect(page.locator('html')).not.toHaveClass(/dark|light-pink/);
  };

  const palettes = new Set<string>();
  async function checkPalette() {
    const markers = page.locator('.settings-shell main [class*="--usage-"]');
    await expect(markers).toHaveCount(8);
    const colors = await markers.evaluateAll((elements) =>
      elements.map((el) => getComputedStyle(el).backgroundColor)
    );
    expect(new Set(colors).size).toBe(4);
    expect(colors.slice(0, 4)).toEqual(colors.slice(4));
    expect(colors).not.toContain('rgb(0, 0, 0)');
    palettes.add(colors.join('/'));
  }

  for (const theme of ['light', 'dark'] as const) {
    await setTheme(theme);
    for (const tab of tabs) {
      await page.getByRole('button', { name: tab.label, exact: true }).click();
      if (tab.id === 'storage') await checkPalette();
      if (tab.id === 'devices')
        await expect(page.getByRole('switch', { name: '共享剪贴板' })).toBeVisible();
      if (tab.id === 'about') await expect(page.getByText('v2.5.3')).toBeVisible();
      await page.screenshot({
        path: testInfo.outputPath(`settings-${tab.id}-${theme}.png`),
        animations: 'disabled',
      });
    }
  }

  await setTheme('light-pink');
  await page.getByRole('button', { name: '存储', exact: true }).click();
  await checkPalette();
  expect(palettes.size).toBe(3);
  await page.screenshot({ path: testInfo.outputPath('settings-storage-pink.png') });
  await page.getByRole('button', { name: '记录', exact: true }).click();
  await page.screenshot({ path: testInfo.outputPath('settings-clipboard-pink.png') });

  await setTheme('light');
  await page.getByRole('button', { name: '存储', exact: true }).click();
  await page.getByRole('button', { name: '清理图片', exact: true }).click();
  await page.getByRole('radiogroup').getByRole('radio').nth(1).check();
  await page.screenshot({ path: testInfo.outputPath('settings-storage-cleanup-select.png') });

  await setTheme('dark');
  await page.screenshot({ path: testInfo.outputPath('settings-storage-cleanup-select-dark.png') });

  await setTheme('light');
  await page.clock.install();
  await page.getByRole('button', { name: /清理 28 张/ }).click();
  await page.clock.fastForward(8010);
  await expect(page.getByRole('status').filter({ hasText: '已清理 28 张图片' })).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('settings-storage-cleanup-done.png') });

  await page.setViewportSize({ width: 480, height: 560 });
  for (const tab of tabs) {
    await page.getByRole('button', { name: tab.label, exact: true }).click();
    expect(
      await page.locator('.settings-shell main').evaluate((el) => el.scrollWidth <= el.clientWidth)
    ).toBe(true);
    await page.screenshot({ path: testInfo.outputPath(`settings-narrow-${tab.id}.png`) });
    if (tab.id === 'shortcuts') {
      for (const field of ['globalShortcut', 'pinnedShortcut', 'previousShortcut']) {
        const title = (await page.locator('#' + field + '-label').boundingBox())!;
        const frame = (await page.locator('#' + field + '-record').boundingBox())!;
        expect(frame.x).toBeGreaterThan(title.x + title.width);
        expect(frame.y).toBeLessThan(title.y + title.height);
        expect(frame.y + frame.height).toBeGreaterThan(title.y);
      }
      await page.locator('#pinnedShortcut-record').click();
      await expect(page.locator('#pinnedShortcut-record')).toHaveText('按下快捷键');
      await page.screenshot({ path: testInfo.outputPath('settings-narrow-general-recording.png') });
      await page.keyboard.press('Escape');
    }
  }
});

for (const [platform, visible] of [
  ['Windows NT 10.0', true],
  ['Mac', false],
  ['Linux', false],
] as const) {
  test(`Pocket switch and theme on ${platform}`, async ({ page }) => {
    await page.addInitScript((value) => {
      Object.defineProperty(navigator, 'userAgent', { get: () => value });
    }, platform);
    await openSettings(page);
    const toggle = page.locator('#pocket');
    if (platform === 'Linux') {
      await expect(toggle).toHaveCount(0);
      expect(await calls(page, 'set_pocket_theme')).toHaveLength(0);
      return;
    }
    await expect(toggle).toBeChecked();
    const sent = async () =>
      (await calls(page, 'set_pocket_theme')).map(({ args }) => args.theme).at(-1);
    expect(await sent()).toBe(platform === 'Mac' ? 'system' : undefined);
    await page.getByText('Dark', { exact: true }).click();
    await expect.poll(sent).toBe(platform === 'Mac' ? 'dark' : undefined);
    await page.getByPlaceholder('Search settings').fill('Pocket');
    await expect(
      page.getByText('Shake while dragging to open Pocket', { exact: true })
    ).toBeVisible();
    const phone = page.locator('#pocket-phone');
    await expect(phone).not.toBeChecked();
    const saved = async () => (await calls(page, 'update_settings')).at(-1)?.args.settings;
    await phone.check();
    await expect.poll(saved).toEqual({ pocketPhone: true });
    await toggle.uncheck();
    await expect.poll(saved).toEqual({ pocket: false });
    await expect(toggle).not.toBeChecked();
    await expect(phone).toHaveCount(0);
  });

  test(`Win+V switch visibility on ${platform}`, async ({ page }) => {
    await page.addInitScript((value) => {
      Object.defineProperty(navigator, 'userAgent', { get: () => value });
    }, platform);
    await openSettings(page);
    await page.getByRole('button', { name: 'Shortcuts', exact: true }).click();
    const toggle = page.locator('#win-v-opens-quickbar');
    if (visible) {
      await expect(page.getByText('Open with Win+V', { exact: true })).toBeVisible();
      await expect(
        page.getByText('Replaces Windows clipboard history. Turn off to restore it.', {
          exact: true,
        })
      ).toBeVisible();
      await expect(toggle).not.toBeChecked();
      await toggle.check();
      await expect
        .poll(
          async () => (await calls(page, 'update_settings')).at(-1)?.args.settings.winVOpensQuickbar
        )
        .toBe(true);
    } else {
      await expect(page.getByText('Open with Win+V', { exact: true })).toHaveCount(0);
      await expect(toggle).toHaveCount(0);
    }
  });
}

test('Win+V switch uses Chinese labels on Windows', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'userAgent', { get: () => 'Windows NT 10.0' });
    (window as any).settings.locale = 'zh-CN';
  });
  await openSettings(page);
  await page.getByRole('button', { name: '快捷键', exact: true }).click();
  await expect(page.getByText('用 Win+V 打开', { exact: true })).toBeVisible();
  await expect(page.getByText('代替系统剪贴板历史，关闭后恢复', { exact: true })).toBeVisible();
});

test('search highlights 不清理的网站 without enabling link cleaning', async ({ page }) => {
  await page.addInitScript(() => {
    (window as any).settings.locale = 'zh-CN';
  });
  await openSettings(page);
  await page.getByPlaceholder('搜索设置').fill('不清理的网站');
  const row = page.getByText('不清理的网站', { exact: true }).locator('../..');
  await expect(row).toBeInViewport();
  await expect.poll(() => row.evaluate((node) => node.getAnimations().length)).toBeGreaterThan(0);
  await expect(page.locator('#clean-tracking-links')).not.toBeChecked();
  expect(await calls(page, 'update_settings')).toEqual([]);
});

test('search finds recent apps before visiting Clipboard', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'userAgent', { get: () => 'Mac' });
  });
  await openSettings(page);
  expect(await calls(page, 'recent_source_apps')).toEqual([]);
  await page.getByPlaceholder('Search settings').fill('Browser');
  const app = page.getByText('Browser', { exact: true }).locator('xpath=ancestor::li');
  await expect(app).toBeInViewport();
  await expect.poll(() => app.evaluate((node) => node.getAnimations().length)).toBeGreaterThan(0);
  expect(await calls(page, 'recent_source_apps')).toHaveLength(1);
});

test('cross-page search reveals and scrolls to a collapsed setting', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 460 });
  await openSettings(page);
  await page.getByRole('button', { name: 'About', exact: true }).click();
  const search = page.getByPlaceholder('Search settings');
  await search.fill('max image');
  const target = page.locator('#max-image-dimension');
  await expect(target).toBeVisible();
  await expect(target).toBeInViewport();
  const row = page.locator('label[for=max-image-dimension]').locator('../..');
  await expect.poll(() => row.evaluate((node) => node.getAnimations().length)).toBeGreaterThan(0);
  await search.fill('retention');
  await expect(page.locator('#history-retention')).toBeInViewport();
  expect(await row.evaluate((node) => node.getAnimations().length)).toBe(0);
});

test('storage counts items, favorites and images independently', async ({ page }) => {
  await page.addInitScript(() =>
    Object.assign((window as any).storageUsage, { total: 1, pinned: 1, images: 1 })
  );
  await openSettings(page);
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await expect(
    page.getByText('1 item, including 1 favorite and 1 image', { exact: true })
  ).toBeVisible();
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.evaluate(() => Object.assign((window as any).storageUsage, { total: 2, pinned: 0 }));
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await expect(
    page.getByText('2 items, including 0 favorites and 1 image', { exact: true })
  ).toBeVisible();
});

test('image ranges keep the previous selection disabled until loaded and retry after cancel or failure', async ({
  page,
}) => {
  await page.addInitScript(() => {
    (window as any).imageCleanupOptions = [
      { olderThanDays: 7, images: 3, bytes: 3000 },
      { olderThanDays: 30, images: 2, bytes: 2000 },
    ];
  });
  await openSettings(page);
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await button('Storage').click();
  await button('Clean images').click();
  const ranges = page.locator('[name=image-cleanup-range]');
  const thumbs = page.locator('.thumbs button');
  await ranges.first().check();
  await expect(thumbs).toHaveCount(3);
  await thumbs.first().click();
  const clean = page.getByRole('button', { name: /^Clean 2 images/ });
  await expect(clean).toBeEnabled();
  const label = await clean.innerText();
  const height = await page.locator('.thumbs').evaluate((node) => node.clientHeight);
  await page.evaluate(() => ((window as any).holdPreviews = true));
  await ranges.last().check();
  await page.waitForFunction(() => !!(window as any).finishPreviews);
  await expect(clean).toBeDisabled();
  await expect(clean).toHaveText(label);
  await expect(thumbs).toHaveCount(3);
  await expect(thumbs.first()).toBeDisabled();
  expect(await page.locator('.thumbs').evaluate((node) => node.clientHeight)).toBe(height);
  await button('Cancel').click();
  await button('Clean images').click();
  await page.evaluate(() => {
    const w = window as any;
    w.holdPreviews = false;
    w.finishPreviews();
    w.failPreviews = true;
  });
  await expect(ranges.last()).toBeVisible();
  await expect(page.locator('main .animate-spin')).toHaveCount(0);
  await ranges.last().click();
  await expect(page.getByRole('alert')).toBeVisible();
  await expect(ranges.last()).not.toBeChecked();
  await page.evaluate(() => ((window as any).failPreviews = false));
  await ranges.last().click();
  await expect(thumbs).toHaveCount(2);
  await ranges.first().check();
  await expect(thumbs).toHaveCount(3);
  await thumbs.first().click();
  await ranges.last().check();
  await expect(thumbs).toHaveCount(2);
  expect(await calls(page, 'clean_images')).toEqual([]);
  await page.clock.install();
  await page.getByRole('button', { name: /^Clean 1 image/ }).click();
  await page.clock.fastForward(8100);
  const [request] = await calls(page, 'clean_images');
  expect(request.args.olderThanDays).toBe(30);
  expect(request.args.selected.map((image: any) => image.id)).toEqual(['photo-1']);
});

test('settings search, capture pause and yearly expiration use the stored settings', async ({
  page,
}) => {
  await openSettings(page);
  const search = page.getByRole('textbox', { name: 'Search settings' });
  await search.press('ArrowDown');
  await expect(page.locator('.settings-shell aside [aria-current]')).toHaveText('Shortcuts');
  await search.press('Enter');
  await expect(page.locator('.settings-shell aside [aria-current]')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('.settings-shell aside [aria-current]')).toHaveText('Clipboard');
  await expect(page.locator('.settings-shell aside [aria-current]')).toBeFocused();
  await search.fill('retention');
  await expect(page.locator('.settings-shell aside [aria-current]')).toHaveText('Clipboard');
  const pause = page.locator('#pause-recording');
  await expect(pause).toBeChecked();
  await pause.uncheck();
  await expect(pause).not.toBeChecked();
  expect(await calls(page, 'set_capture_paused')).toEqual([
    { cmd: 'set_capture_paused', args: { paused: false } },
  ]);
  await page.getByRole('radio', { name: '1 year' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click();
  await expect
    .poll(
      async () => (await calls(page, 'update_settings')).at(-1)?.args.settings.historyRetentionDays
    )
    .toBe(365);
  await search.press('Escape');
  await expect(search).toHaveValue('');
  await search.fill('max image');
  await expect(page.locator('#max-image-dimension')).toBeVisible();
});

test('cleanup keeps unchecked photos, supports undo and survives switching pages', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.imageCleanupOptions = [{ olderThanDays: 0, images: 3, bytes: 3072 }];
  });
  await page.route('**/clip/thumb/**', (route) =>
    route.fulfill({ path: 'src/assets/practice.jpg', contentType: 'image/jpeg' })
  );
  await openSettings(page);
  const storage = page.getByRole('button', { name: 'Storage', exact: true });
  await storage.click();
  await page.getByRole('button', { name: 'Clean images', exact: true }).click();
  await page.getByRole('radio').check();
  const photos = page.locator('.thumbs button');
  await expect(photos).toHaveCount(3);
  await photos.nth(1).click();
  await expect(photos.nth(1)).toHaveAttribute('aria-pressed', 'false');
  await expect
    .poll(() =>
      photos
        .nth(1)
        .locator('img')
        .evaluate((img) => (img as HTMLImageElement).naturalWidth)
    )
    .toBeGreaterThan(0);
  const clean = page.getByRole('button', { name: /Clean 2 images/ });
  await page.clock.install();
  await clean.click();
  await page.keyboard.press('Control+z');
  await page.clock.fastForward(9000);
  expect(await calls(page, 'clean_images')).toHaveLength(0);
  await clean.click();
  await page.getByRole('button', { name: 'General', exact: true }).click();
  await page.clock.fastForward(8100);
  const [request] = await calls(page, 'clean_images');
  expect(request.args.selected.map((image: any) => image.id)).toEqual(['photo-0', 'photo-2']);
  await storage.click();
  await expect(page.getByText(/Cleaned 2 images/)).toHaveCount(0);
});

test('migration invalidates a stale source and opens the current directory', async ({ page }) => {
  await openSettings(page);
  await page.getByRole('button', { name: 'Storage', exact: true }).click();
  await page.getByRole('button', { name: 'Change location', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Confirm data migration' });
  await expect(dialog).toContainText('/qa/data');
  await page.evaluate(() => {
    const w = window as any;
    w.path = '/qa/moved';
    w.emitTestEvent('received-moved');
  });
  await expect(dialog).toHaveCount(0);
  await expect(page.locator('#data-path')).toContainText('/qa/moved');
  await page.getByRole('button', { name: 'Change location', exact: true }).click();
  await expect(dialog).toContainText('/qa/moved');
  await dialog.getByRole('button').last().click();
  await expect
    .poll(async () => (await calls(page, 'migrate_data_location'))[0]?.args)
    .toEqual({ sourcePath: '/qa/moved', newPath: '/qa/new-data', deleteOld: false });
});
