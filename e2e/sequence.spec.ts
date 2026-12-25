import { expect, test } from '@playwright/test';
import { record, expectMotion } from './motion';
import { expectFixedWindow, useTauriMock } from './tauri-mock';

useTauriMock('sequence', () => {
  return async (cmd) => {
    if (cmd === 'sequence_pointer_inside') return Boolean((window as any).pointerInside);
    if (cmd === 'get_paste_progress')
      return {
        locale: 'en',
        completed: 0,
        total: 3,
        next: { contentType: 'text', content: 'First field' },
      };
    return null;
  };
});

test.use({ viewport: { width: 328, height: 100 } });

test('sequence shows the next item, progress and paste key without focusable controls', async ({
  page,
}) => {
  await page.goto('/');
  const panel = page.getByRole('status');
  await expect(panel).toContainText('Pasted 0 / 3');
  const prevented = await panel.evaluate((element) => {
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    element.dispatchEvent(event);
    return event.defaultPrevented;
  });
  expect(prevented).toBe(true);
  await expectFixedWindow(page);
  await expect(panel).toContainText('Paste next');
  await expect(panel).toContainText('First field');
  await expect(panel).toContainText(/Ctrl\+V|⌘V/);
  await expect(panel).toContainText('Esc');
  await expect(page.locator('input, button, textarea')).toHaveCount(0);
  await page.evaluate(() =>
    (window as any).emitTestEvent('paste-progress', {
      locale: 'zh-CN',
      completed: 1,
      total: 3,
      next: {
        contentType: 'files',
        fileCount: 2,
        content: '["/work/test.pdf","/work/brief.txt"]',
      },
    })
  );
  await expect(panel).toContainText('已粘贴 1 / 3');
  await expect(panel).toContainText('粘贴下一条');
  await expect(panel).toContainText('test.pdf +1');
  await expect(panel).not.toContainText('/work/');
  await page.evaluate(() => {
    localStorage.setItem('preview-enabled', 'false');
    (window as any).emitTestEvent('paste-progress', {
      locale: 'zh-CN',
      completed: 2,
      total: 3,
      next: {
        contentType: 'image',
        id: 'private-image',
        imageVersion: 'original',
        content: '',
        label: 'private-label',
      },
    });
  });
  await expect(panel).toContainText('图片');
  await expect(panel).not.toContainText('private-label');
  await expect(panel.locator('img')).toHaveCount(0);
  await page.evaluate(() =>
    (window as any).emitTestEvent('paste-progress', {
      locale: 'zh-CN',
      completed: 3,
      total: 3,
      next: null,
    })
  );
  await expect(panel).toContainText('已完成连续粘贴 3 项');
  await expect(panel.locator('.qb-toast-pill')).toHaveCSS('height', '34px');
  await expect(panel).not.toContainText('Esc');
  await page.evaluate(() => (window as any).emitTestEvent('paste-progress', null));
  await expect(panel).toHaveCount(0);
});

test('hidden fragments show only their type and a resumed final step counts as one item', async ({
  page,
}) => {
  await page.goto('/');
  const panel = page.getByRole('status');
  await expect(panel).toContainText('First field');
  for (const fragmentType of ['files', 'text']) {
    await page.evaluate((fragmentType) => {
      localStorage.setItem('preview-enabled', 'false');
      (window as any).emitTestEvent('paste-progress', {
        locale: 'zh-CN',
        completed: 0,
        total: 2,
        next: null,
        fragment: 'private.pdf',
        fragmentType,
      });
    }, fragmentType);
    await expect(panel).toContainText(fragmentType === 'files' ? '文件' : '文字');
    await expect(panel).not.toContainText('private.pdf');
  }
  await page.evaluate(() =>
    (window as any).emitTestEvent('paste-progress', {
      locale: 'en',
      completed: 1,
      total: 1,
      next: null,
      fragment: null,
      fragmentType: null,
    })
  );
  await expect(panel).toHaveText('Pasted 1 item');
});

test('fragment summary includes blank cells in the sequence', async ({ page }) => {
  await page.goto('/');
  const panel = page.getByRole('status');
  await expect(panel).toContainText('First field');
  for (const [completed, fragment] of ['0012', '', 'name'].entries()) {
    await page.evaluate(
      ({ completed, fragment }) =>
        (window as any).emitTestEvent('paste-progress', {
          locale: 'zh-CN',
          completed,
          total: 3,
          next: null,
          fragmentType: 'text',
          fragment,
        }),
      { completed, fragment }
    );
    await expect(panel).toContainText(fragment || '第 2 格 · 空');
    await expect(panel).toContainText('Esc');
  }
});

test('pointer dimming keeps the panel in place, and a label retains its link preview', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  const panel = page.getByRole('status');
  await expect(panel).toContainText('First field');
  const bounds = await panel.boundingBox();
  await page.evaluate(() => {
    (window as any).emitTestEvent('paste-progress', {
      locale: 'zh-CN',
      completed: 1,
      total: 3,
      next: {
        contentType: 'text',
        label: '项目主页',
        isLink: true,
        content: 'https://clipleaf.app/' + 'a'.repeat(150),
      },
    });
    (window as any).pointerInside = true;
  });
  await expect(panel).toHaveCSS('opacity', '0.14');
  await expect(panel).toContainText('项目主页');
  await expect(panel.locator('.item .qb-link-text').last()).toContainText('https://clipleaf.app/');
  await expect(panel.locator('.item')).toHaveCSS('animation-name', 'none');
  expect(await panel.boundingBox()).toEqual(bounds);
  expect(await panel.evaluate((el) => el.scrollWidth)).toBe(328);
  await page.evaluate(() => ((window as any).pointerInside = false));
  await expect(panel).toHaveCSS('opacity', '1');
  await page.evaluate(() => (window as any).emitTestEvent('paste-progress', null));
  await expect(panel).toHaveCount(0);
});

for (const completed of [2, 3]) {
  test('Motion continuity at sequence step ' + completed, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await page.goto('/');
    const panel = page.getByRole('status');
    await expect(panel).toContainText('First field');
    const advance = (count: number) =>
      page.evaluate(
        (completed) =>
          (window as any).emitTestEvent('paste-progress', {
            locale: 'en',
            completed,
            total: 3,
            next:
              completed === 3 ? null : { contentType: 'text', content: 'Field ' + (completed + 1) },
          }),
        count
      );
    await advance(completed - 1);
    await expect(panel).toContainText('Field ' + completed);
    await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished)));
    const film = await record(page, { panel: '.panel' }, () => advance(completed));
    expectMotion(film, { panel: 'smooth' });
    if (completed === 2) {
      for (const { panel } of film.frames) expect(panel.y + panel.height).toBeCloseTo(100, 1);
      await expect(panel).toContainText('Field 3');
    } else await expect(panel).toContainText('Pasted 3 items');
  });
}
