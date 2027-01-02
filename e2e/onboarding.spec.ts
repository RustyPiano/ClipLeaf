import { expect, test } from '@playwright/test';
import { calls, useTauriMock } from './tauri-mock';

useTauriMock('main', () => {
  const w = window as any;
  w.onboardingCompleted = false;
  const params = new URLSearchParams(location.search);
  w.accessibility = params.get('permission') ?? 'full';
  w.autoPaste = true;
  w.enableAutostart = false;
  const sample = params.get('sample') ?? 'sample';
  return async (cmd: string, args: any) => {
    if (cmd === 'get_settings')
      return {
        autoPaste: w.autoPaste,
        enableAutostart: w.enableAutostart,
        autoCheckUpdates: true,
        shareUsageStats: true,
        ignoredApps: [],
        maxHistoryItems: 5000,
        capturePaused: false,
        pasteFormat: 'original',
        locale: 'en',
        onboardingCompleted: w.onboardingCompleted,
        globalShortcut: 'CommandOrControl+Shift+V',
      };
    if (cmd === 'get_update_status')
      return {
        available: true,
        currentVersion: '2.5.3',
        latestVersion: '2.6.0',
        body: null,
        date: null,
      };
    if (cmd === 'check_accessibility_permission')
      return { pane: params.get('pane') ?? 'accessibility', level: w.accessibility };
    if (cmd === 'shortcut_failures')
      return location.search.includes('shortcut=failed') ? ['globalShortcut'] : [];
    if (cmd === 'complete_onboarding') {
      if (w.failAutostart && args.enableAutostart) throw new Error('Launch at startup failed');
      w.enableAutostart = args.enableAutostart ?? w.enableAutostart;
      w.onboardingCompleted = true;
      w.autoPaste = args.autoPaste;
      return null;
    }
    if (cmd === 'show_quickbar') w.emitTestEvent('quickbar-opened');
    if (cmd === 'copy_example') {
      w.emitTestEvent('clipboard-changed', {
        id: 'example',
        contentType: 'text',
        content: sample,
        timestamp: Date.now() / 1000,
        isPinned: sample.includes('{{'),
        pinOrder: null,
        label: null,
        sourceApp: 'ClipLeaf',
        hasHtml: false,
        contentBytes: sample.length,
        fileCount: 0,
        isLink: false,
      });
      return null;
    }
    if (cmd === 'get_clip' && params.has('delay') && !w.releaseDetail)
      await new Promise<void>((resolve) => (w.releaseDetail = resolve));
    if (cmd === 'get_clip')
      return { id: args.id, contentType: 'text', text: sample, truncated: false, filePaths: [] };
    if (cmd === 'get_recent_clips') return { items: [], remaining: 0 };
    if (cmd === 'get_pinned_clips') return [];
    return null;
  };
});

test('first launch shows the welcome page until the user starts', async ({ page }) => {
  await page.goto('/');
  const welcome = page.getByRole('region', { name: 'Try pasting with ClipLeaf' });
  await expect(welcome).toBeVisible();
  const start = welcome.getByRole('button', { name: 'Get started', exact: true });
  await expect(start).toBeFocused();
  await expect(welcome.getByRole('checkbox', { name: 'Launch at startup' })).toBeChecked();
  expect(await calls(page, 'complete_onboarding', 'update_settings')).toEqual([]);
  await expect(page.getByText('Allow auto-paste')).toHaveCount(0);

  await page.keyboard.press('Enter');
  await expect(welcome).toHaveCount(0);
  expect(await calls(page, 'complete_onboarding')).toEqual([
    { cmd: 'complete_onboarding', args: { autoPaste: true, enableAutostart: true } },
  ]);
  await expect(page.locator('#quickbar-search')).toBeFocused();
  await expect(page.getByText('Nothing copied yet')).toBeVisible();
  await expect(page.getByText('Copy some text to get started')).toBeVisible();
});

test('startup is optional and a failed registration keeps the welcome page usable', async ({
  page,
}) => {
  await page.goto('/');
  const startup = page.getByRole('checkbox', { name: 'Launch at startup' });
  await expect(startup).toBeChecked();
  expect(await calls(page, 'complete_onboarding', 'update_settings')).toEqual([]);
  await page.evaluate(() => ((window as any).failAutostart = true));
  await page.getByRole('button', { name: 'Get started' }).click();
  await expect.poll(() => calls(page, 'complete_onboarding')).toHaveLength(1);
  await expect(startup).toBeChecked();
  await startup.uncheck();
  await page.getByRole('button', { name: 'Get started' }).click();
  await expect(page.locator('#quickbar-search')).toBeFocused();
  expect(await page.evaluate(() => (window as any).enableAutostart)).toBe(false);
});

test('welcome offers to change an unavailable shortcut instead of showing its keys', async ({
  page,
}) => {
  await page.goto('/?shortcut=failed');
  const welcome = page.getByRole('region', { name: 'Try pasting with ClipLeaf' });
  await expect(welcome.getByText('Shortcut unavailable')).toBeVisible();
  await expect(welcome.locator('kbd')).toHaveCount(0);
  await welcome.getByRole('button', { name: 'Change shortcut' }).click();
  await expect(page.locator('#globalShortcut-record')).toBeFocused();
  await page.getByRole('button', { name: 'Back', exact: true }).click();
  await expect(page.locator('.settings-shell')).toHaveCount(0);
  await expect(welcome.getByRole('button', { name: 'Get started' })).toBeFocused();
  expect(await calls(page, 'complete_onboarding')).toEqual([]);
});

test.describe('macOS Accessibility', () => {
  test.use({ userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)' });

  for (const [pane, name] of [
    ['accessibility', 'Accessibility'],
    ['deviceControl', 'Device Control and Data Access'],
    ['protectionOverride', 'System & App Protection Override'],
  ]) {
    test('welcome names ' + name, async ({ page }) => {
      await page.goto('/?permission=missing&pane=' + pane);
      await expect(
        page.getByRole('region').getByText('Allow ClipLeaf to use ' + name, { exact: false })
      ).toBeVisible();
    });
  }

  test('partial access allows starting with the chosen apps', async ({ page }) => {
    await page.goto('/?permission=partial&pane=protectionOverride');
    const welcome = page.getByRole('region', { name: 'Try pasting with ClipLeaf' });
    await expect(welcome.getByText('Pastes only into the apps you chose')).toBeVisible();
    await welcome.getByRole('checkbox', { name: 'Launch at startup' }).uncheck();
    await welcome.getByRole('button', { name: 'Get started' }).click();
    await expect(page.getByRole('button', { name: 'Open System Settings' })).toBeVisible();
    expect(await calls(page, 'complete_onboarding', 'open_accessibility_settings')).toEqual([
      { cmd: 'complete_onboarding', args: { autoPaste: true, enableAutostart: false } },
    ]);
  });

  test('copy only completes onboarding without prompting when QuickBar reopens', async ({
    page,
  }) => {
    await page.goto('/?permission=missing');
    await expect(page.getByRole('button', { name: 'Enable auto-paste' })).toBeFocused();
    await expect(page.getByRole('checkbox', { name: 'Launch at startup' })).toBeChecked();
    await page.getByRole('button', { name: 'Copy only' }).click();
    await expect(page.locator('#quickbar-search')).toBeFocused();
    expect(await calls(page, 'complete_onboarding', 'open_accessibility_settings')).toEqual([
      { cmd: 'complete_onboarding', args: { autoPaste: false, enableAutostart: true } },
    ]);
    await page.evaluate(() => {
      (window as any).emitTestEvent('quickbar-opened');
      (window as any).emitTestEvent('accessibility-permission-required');
      window.dispatchEvent(new Event('focus'));
    });
    await expect(page.getByText('Allow auto-paste')).toHaveCount(0);
    await page.evaluate(() => {
      const w = window as any;
      w.accessibility = 'full';
      w.emitTestEvent('accessibility-permission-granted');
    });
    await expect(page.getByText('Accessibility access granted')).toBeVisible();
    await expect(page.getByText('Auto-paste is on')).toHaveCount(0);
    expect(await calls(page, 'complete_onboarding')).toHaveLength(1);
  });

  test('permission granted on return enables auto-paste and it can later be turned off', async ({
    page,
  }) => {
    await page.goto('/?permission=missing');
    await page.getByRole('button', { name: 'Enable auto-paste' }).click();
    expect(await calls(page, 'open_accessibility_settings')).toHaveLength(1);
    expect(await calls(page, 'complete_onboarding')).toHaveLength(0);
    await page.evaluate(() => {
      const w = window as any;
      w.emitTestEvent('quickbar-hidden');
      w.accessibility = 'full';
      w.emitTestEvent('quickbar-opened');
      w.emitTestEvent('accessibility-permission-granted');
    });
    await expect(page.getByText('Auto-paste is on')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Get started' })).toBeFocused();
    expect(await calls(page, 'complete_onboarding')).toHaveLength(0);
    await page.getByRole('button', { name: 'Get started' }).click();
    await expect(page.locator('#quickbar-search')).toBeFocused();
    await page.evaluate(() => {
      (window as any).accessibility = 'missing';
      window.dispatchEvent(new Event('focus'));
    });
    await expect(page.getByText('Allow auto-paste')).toBeVisible();
    await page.getByRole('button', { name: 'Copy only' }).click();
    await expect(page.getByText('Allow auto-paste')).toHaveCount(0);
    await expect(page.locator('#quickbar-search')).toBeFocused();
    expect((await calls(page, 'complete_onboarding')).map((c) => c.args.autoPaste)).toEqual([
      true,
      false,
    ]);
  });
});

test('keyboard focus cannot reach QuickBar controls behind the welcome page', async ({ page }) => {
  await page.goto('/');
  const welcome = page.getByRole('region', { name: 'Try pasting with ClipLeaf' });
  await expect(welcome.getByRole('button', { name: 'Get started', exact: true })).toBeFocused();
  for (let step = 0; step < 4; step++) {
    await page.keyboard.press('Tab');
    expect(
      await page.evaluate(
        () =>
          document.activeElement === document.body ||
          document.activeElement?.closest('[aria-labelledby="onboarding-title"]') !== null
      )
    ).toBe(true);
  }
  await expect(page.locator('#quickbar-search')).not.toBeFocused();
});

test('Escape hides QuickBar without finishing the welcome page', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Get started', exact: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect.poll(async () => (await calls(page, 'hide_quickbar')).length).toBe(1);
  expect(await calls(page, 'complete_onboarding', 'update_settings')).toEqual([]);
});

test('an available update opens About in QuickBar and Escape returns to search', async ({
  page,
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Get started', exact: true }).click();
  await page.getByRole('button', { name: 'Version 2.6.0 available', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'About', exact: true })).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Search settings' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(page.locator('#quickbar-search')).toBeFocused();
});

test('a first sample teaches taking an item without showing upgrade news', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Get started' }).click();
  await page.getByRole('button', { name: 'Copy sample text' }).click();
  await expect(page.getByRole('row')).toContainText('sample');
  await expect(page.getByText('Click a row to paste', { exact: false })).toBeVisible();
  await expect(page.getByRole('button', { name: 'What’s new' })).toHaveCount(0);
  await page.keyboard.press('Enter');
  expect((await calls(page, 'paste_clip'))[0].args.id).toBe('example');
});

test('welcome practices copying and taking a real sample without sending keys outside ClipLeaf', async ({
  page,
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'developer.apple.com' }).click();
  await expect(page.getByRole('region').getByText('Copied', { exact: true })).toBeVisible();
  await page.evaluate(() => (window as any).emitTestEvent('onboarding-open'));
  await expect(page.getByRole('combobox')).toBeFocused();
  await expect(page.getByRole('row')).toContainText('sample');
  await expect(page.locator('aside')).toContainText('sample');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Pasted', { exact: true })).toBeVisible();
  await expect(page.getByRole('region').getByText('sample', { exact: true })).toBeVisible();
  expect(
    await calls(
      page,
      'copy_example',
      'copy_to_system_clipboard',
      'paste_clip',
      'complete_onboarding'
    )
  ).toEqual([{ cmd: 'copy_example', args: { sample: 'link' } }]);
});

for (const next of ['practice', 'regular use']) {
  test('late practice detail cannot change ' + next, async ({ page }) => {
    await page.goto('/?delay');
    await page.locator('.samples button').first().click();
    await page.locator('.welcome .open').click();
    const input = page.getByRole('combobox');
    await input.press('Enter');
    await page.waitForFunction(() => !!(window as any).releaseDetail);
    await page.keyboard.press('Escape');
    await expect(page.locator('#onboarding-start')).toBeFocused();
    if (next === 'practice') await page.locator('.welcome .open').click();
    else await page.locator('#onboarding-start').click();
    await expect(input).toBeFocused();
    await page.evaluate(() => (window as any).releaseDetail());
    await expect(page.locator('aside')).toContainText('sample');
    await expect(input).toBeFocused();
    expect(await calls(page, 'paste_clip', 'copy_to_system_clipboard')).toEqual([]);
    await input.press('Enter');
    if (next === 'practice') await expect(page.locator('.paper')).toHaveText('sample');
    else await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
  });
}

for (const layer of ['menu', 'result', 'split', 'template', 'copy']) {
  test('practice returns focus to welcome from ' + layer, async ({ page }) => {
    const sample = layer === 'template' ? 'Hi {{Name}}' : 'one, two';
    await page.goto('/?sample=' + encodeURIComponent(sample));
    await page.locator('.samples button').first().click();
    await page.locator('.welcome .open').click();
    const input = page.getByRole('combobox');
    await expect(input).toBeFocused();
    let result = sample;
    if (layer === 'template') {
      await input.press('Enter');
      await page.locator('aside textarea').fill('Jay');
      result = 'Hi Jay';
    } else if (layer !== 'copy') {
      await input.press('Control+k');
      if (layer === 'split') {
        await page.locator('#action-split').click();
        await page.getByRole('button', { name: 'Comma', exact: true }).click();
        await page.locator('section.quickbar-panel [role=option]').first().click();
        result = 'two';
      } else {
        await page.getByPlaceholder('Search actions').fill('uppercase');
        await expect(page.locator('[data-result=upper] pre').first()).toContainText('ONE');
        if (layer === 'result') await page.locator('#action-upper').click();
        result = sample.toUpperCase();
      }
    }
    await page.keyboard.press(layer === 'copy' ? 'Control+c' : 'Enter');
    await expect(page.locator('.paper')).toHaveText(result);
    await expect(page.locator('#onboarding-start')).toBeFocused();
    await expect(
      page.locator('[role=menu], section.quickbar-panel, [data-result], aside textarea')
    ).toHaveCount(0);
    expect(
      await calls(
        page,
        'copy_plain_text',
        'copy_to_system_clipboard',
        'use_draft',
        'paste_clip',
        'complete_onboarding'
      )
    ).toEqual([]);
  });
}
