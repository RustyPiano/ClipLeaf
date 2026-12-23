import { test, expect, type Page } from '@playwright/test';
import { calls } from './tauri-mock';
import { useQuickbarMock } from './quickbar-fixture';

useQuickbarMock();

test.describe('remote files', () => {
  test.beforeEach(async ({ page }) => {
    await page.evaluate(() => (window as any).loadRemoteFiles());
    await expect(page.locator('#clip-item-remote-0')).toContainText('notes.pdf');
    await page.getByRole('combobox').focus();
  });

  const fetched = async (page: Page) =>
    (await calls(page, 'fetch_remote_files')).map((call) => call.args.id);
  const finish = (page: Page, id = 'remote-0', error?: string) =>
    page.evaluate(({ id, error }) => (window as any).finishFiles(id, error), { id, error });

  test('metadata, availability and actions change when files become local', async ({ page }) => {
    const preview = page.locator('aside');
    const input = page.getByRole('combobox');
    await expect(preview).toContainText('2.0 KB');
    await expect(preview).toContainText('Archive.zip');
    await expect(preview).toContainText('Folder');
    await expect(preview).not.toContainText('0 B');
    await expect(preview.locator('dl')).toContainText('2.0 KB');
    await expect(preview.getByRole('button', { name: 'Copy path' })).toHaveCount(0);
    await page.evaluate(() => {
      const w = window as any;
      Object.assign(w.remote['remote-0'], { online: false, changed: true });
      w.emitTestEvent('sync-status', w.syncStatus);
    });
    await expect(preview).toContainText('Changed since copying');
    await expect(preview).toContainText('Office PC is offline');
    await expect(page.locator('#clip-item-remote-0')).not.toContainText('Office PC is offline');
    await expect(preview.locator('footer .take button:enabled')).toHaveCount(0);
    await expect(preview.getByRole('button', { name: 'Item actions' })).toBeEnabled();
    await input.press('Shift+F10');
    await expect(page.getByRole('menuitem').first()).toBeDisabled();
    await page.keyboard.press('Escape');
    await page.evaluate(() => {
      const w = window as any;
      w.remote['remote-0'].online = true;
      w.emitTestEvent('sync-status', w.syncStatus);
    });
    await expect(preview.locator('footer button').last()).toBeEnabled();
    await input.press('Control+k');
    await expect(page.locator('#action-paste')).toBeVisible();
    await expect(
      page.locator('#action-paths,#action-reveal,#action-withoutLocation,#action-view')
    ).toHaveCount(0);
    expect(await calls(page, 'file_info', 'preview_clip_text', 'fetch_remote_files')).toEqual([]);
    await page.locator('#action-copy').click();
    await expect.poll(() => fetched(page)).toEqual(['remote-0']);
    expect(await calls(page, 'paste_clip')).toEqual([]);
    await finish(page);
    await expect.poll(async () => (await calls(page, 'paste_clip'))[0]?.args.mode).toBe('opposite');
    await page.evaluate(() => {
      const w = window as any;
      w.remote['remote-0'].online = false;
      w.emitTestEvent('quickbar-opened');
    });
    await expect(preview.getByRole('button', { name: 'Copy path' })).toHaveCount(2);
    await preview.getByRole('button', { name: 'Copy path' }).first().click();
    expect((await calls(page, 'copy_plain_text'))[0].args.text).toBe(
      '/received/remote-0/notes.pdf'
    );
    await input.press('Control+k');
    await expect(page.locator('#action-reveal')).toBeVisible();
    await expect(page.locator('#action-withoutLocation')).toBeVisible();
    await page.locator('#action-reveal').click();
    await page.locator('#action-file-0').click();
    await expect
      .poll(async () => (await calls(page, 'reveal_in_folder'))[0]?.args.paths)
      .toEqual(['/received/remote-0/notes.pdf']);
    await input.press('Control+k');
    await page.locator('#action-paths').click();
    await expect
      .poll(async () => (await calls(page, 'use_draft'))[0]?.args.text)
      .toBe('/received/remote-0/notes.pdf\n/received/remote-0/Archive.zip');
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await input.press('Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(2);
    expect(await fetched(page)).toEqual(['remote-0']);
  });

  for (const entry of ['click', 'Meta+Enter', 'Control+2', 'menu', 'preview copy'] as const) {
    test(entry + ' waits for download and then uses the requested mode', async ({ page }) => {
      const input = page.getByRole('combobox');
      const id = entry === 'Control+2' ? 'remote-1' : 'remote-0';
      const command = entry === 'preview copy' ? 'copy_to_system_clipboard' : 'paste_clip';
      if (entry === 'click') await page.locator('#clip-item-remote-0 .clip-hit').click();
      else if (entry === 'menu') {
        await input.press('Shift+F10');
        await page.getByRole('menuitem', { name: /^Copy/ }).click();
      } else if (entry === 'preview copy')
        await page
          .locator('aside footer')
          .getByRole('button', { name: 'Copy', exact: true })
          .click();
      else await input.press(entry);
      await expect.poll(() => fetched(page)).toEqual([id]);
      expect(await calls(page, command)).toEqual([]);
      await finish(page, id);
      await expect.poll(() => calls(page, command)).toHaveLength(1);
      const args = (await calls(page, command))[0].args;
      if (entry === 'preview copy') expect(args.clipId).toBe(id);
      else
        expect(args).toMatchObject({
          id,
          mode: entry === 'Meta+Enter' || entry === 'menu' ? 'opposite' : 'default',
        });
    });
  }

  test('missing originals are reported by the status check before use', async ({ page }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.statusError = 'remote_file_missing';
      w.emitTestEvent('sync-status', w.syncStatus);
    });
    await expect(page.locator('aside')).toContainText('Original file was deleted');
    await expect(page.locator('aside footer button').last()).toBeDisabled();
    expect(await calls(page, 'file_info', 'fetch_remote_files')).toEqual([]);
  });

  test('fast downloads do not display progress', async ({ page }) => {
    await page.evaluate(() => {
      const w = window as any;
      w.fastFiles = true;
      w.progressShown = false;
      new MutationObserver((records) => {
        for (const record of records)
          for (const node of record.addedNodes)
            if (
              node instanceof Element &&
              (node.matches('progress') || node.querySelector('progress'))
            )
              w.progressShown = true;
      }).observe(document.body, { childList: true, subtree: true });
    });
    await page.keyboard.press('Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
    await page.waitForTimeout(350);
    expect(await page.evaluate(() => (window as any).progressShown)).toBe(false);
  });

  test('progress follows folder expansion and the row when moving away and back', async ({
    page,
  }) => {
    const input = page.getByRole('combobox');
    await input.press('Enter');
    await input.press('Enter');
    const preview = page.locator('aside');
    await expect(preview.getByRole('progressbar')).toBeVisible();
    expect(await fetched(page)).toEqual(['remote-0']);
    await page.evaluate(() => (window as any).progressFiles('remote-0', 1024, 8192));
    await expect(preview).toContainText('1.0 KB / 8.0 KB');
    await expect(preview.getByRole('progressbar')).toHaveAttribute('max', '8192');
    await input.press('ArrowDown');
    await expect(page.locator('#clip-item-remote-0 progress')).toHaveAttribute('value', '1024');
    await input.press('ArrowUp');
    await expect(preview.getByRole('progressbar')).toBeVisible();
    await finish(page);
    await expect(preview.getByRole('button', { name: 'Copy path' }).first()).toBeVisible();
    expect(await calls(page, 'paste_clip')).toEqual([]);
  });

  test('narrow rows allow cancellation and Esc wins over clearing search', async ({ page }) => {
    await page.setViewportSize({ width: 520, height: 460 });
    const input = page.getByRole('combobox');
    await input.fill('many');
    await expect(page.getByRole('grid')).toHaveAttribute('aria-busy', 'false');
    const row = page.locator('#clip-item-remote-0');
    for (const method of ['button', 'Escape']) {
      await input.press('Enter');
      await expect(row.getByRole('progressbar')).toBeVisible();
      if (method === 'button') await row.getByRole('button', { name: 'Cancel' }).click();
      else await input.press('Escape');
      await expect(row.getByRole('progressbar')).toHaveCount(0);
      await expect(input).toHaveValue('many');
    }
    expect(await calls(page, 'cancel_remote_files')).toHaveLength(2);
    expect(await calls(page, 'paste_clip', 'hide_quickbar')).toEqual([]);
  });

  for (const change of ['search', 'blur', 'hide']) {
    test(change + ' lets downloads finish without pasting', async ({ page }) => {
      const input = page.getByRole('combobox');
      await input.press('Enter');
      await expect(page.getByRole('progressbar')).toBeVisible();
      if (change === 'search') await input.fill('many');
      else if (change === 'blur')
        await page.evaluate(() => window.dispatchEvent(new Event('blur')));
      else
        await page.evaluate(() => {
          const w = window as any;
          w.emitTestEvent('quickbar-hidden');
          w.emitTestEvent('quickbar-opened');
        });
      await expect(page.getByRole('grid')).toHaveAttribute('aria-busy', 'false');
      await expect(page.getByRole('progressbar')).toBeVisible();
      await finish(page);
      await expect(page.getByRole('progressbar')).toHaveCount(0);
      await expect(
        page.locator('aside').getByRole('button', { name: 'Copy path' }).first()
      ).toBeVisible();
      expect(await calls(page, 'paste_clip', 'cancel_remote_files')).toEqual([]);
    });
  }

  test('preview cancels and resumes a partial file, and reports interruptions', async ({
    page,
  }) => {
    const preview = page.locator('aside');
    await page.keyboard.press('Enter');
    await expect(preview.getByRole('progressbar')).toBeVisible();
    await page.evaluate(() => (window as any).progressFiles('remote-0', 512, 2048));
    await preview.getByRole('button', { name: 'Cancel' }).click();
    await expect(preview).toContainText('Paused. Resume to finish.');
    const resume = preview.getByRole('button', { name: /Resume/ });
    await resume.click();
    await expect(preview).toContainText('512 B / 2.0 KB');
    await finish(page, 'remote-0', 'remote_transfer_interrupted');
    await expect(preview).toContainText('Transfer interrupted');
    expect(await calls(page, 'paste_clip')).toEqual([]);
    await resume.click();
    await expect.poll(() => fetched(page)).toHaveLength(3);
    await finish(page);
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
  });

  for (const [code, reason] of [
    ['remote_file_missing', 'Original file was deleted'],
    ['remote_no_space', 'Not enough space'],
    ['remote_device_offline', 'Office PC is offline'],
  ]) {
    test(code + ' stops use with a specific reason', async ({ page }) => {
      await page.keyboard.press('Enter');
      await expect(page.getByRole('progressbar')).toBeVisible();
      await finish(page, 'remote-0', code);
      await expect(page.locator('aside')).toContainText(reason);
      expect(await calls(page, 'paste_clip')).toEqual([]);
    });
  }

  for (const command of ['paste_clips', 'start_paste_sequence']) {
    test(command + ' downloads in order and preserves selection on failure', async ({ page }) => {
      const input = page.getByRole('combobox');
      await input.press('Shift+ArrowDown');
      await input.press('Control+k');
      await expect(page.locator('#action-merge')).toBeVisible();
      expect(await calls(page, 'preview_clip_text')).toEqual([]);
      await page.locator(command === 'paste_clips' ? '#action-merge' : '#action-sequence').click();
      await expect.poll(() => fetched(page)).toEqual(['remote-0']);
      await finish(page);
      await expect.poll(() => fetched(page)).toEqual(['remote-0', 'remote-1']);
      expect(await calls(page, command)).toEqual([]);
      await finish(page, 'remote-1', 'remote_no_space');
      await expect(page.locator('.qb-toast-pill')).toContainText('Not enough space');
      expect(await calls(page, command)).toEqual([]);
      await expect(page.getByRole('row', { selected: true })).toHaveCount(2);
      if (command === 'paste_clips') await input.press('Enter');
      else await page.getByRole('button', { name: /Paste in order/ }).click();
      await expect.poll(() => fetched(page)).toEqual(['remote-0', 'remote-1', 'remote-1']);
      await finish(page, 'remote-1');
      if (command === 'paste_clips') {
        await expect
          .poll(async () => (await calls(page, command))[0]?.args.bundleFiles)
          .toEqual({ withoutLocation: [] });
      }
      await expect
        .poll(async () => (await calls(page, command))[0]?.args.ids)
        .toEqual(['remote-0', 'remote-1']);
    });
  }
});

test('remote clips show the computer in the list and keep the source filter in the preview', async ({
  page,
}) => {
  await page.evaluate(async () => {
    const path = '/src/lib/stores/clipboard.svelte.ts';
    const { clipboardStore } = await import(path);
    const w = window as any;
    w.syncStatus.devices = [w.peer];
    w.emitTestEvent('clipboard-changed', {
      ...clipboardStore.recentItems[0],
      sourceDevice: w.peer.name,
    });
  });
  const row = page.getByRole('row').first().locator('.clip-hit');
  await expect(row).toContainText('Office PC');
  await expect(row).not.toContainText('Editor');
  const metadata = page.locator('aside dl');
  await expect(metadata.getByText('Office PC')).toBeVisible();
  await expect(metadata.getByRole('button', { name: 'Show clips from Editor' })).toBeVisible();
  await page.evaluate(() => (window as any).emitTestEvent('confirm-clear-history'));
  await expect(page.getByRole('alertdialog')).toContainText('Only this computer');
});
