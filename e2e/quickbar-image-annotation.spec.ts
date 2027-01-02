import { test, expect, type Page } from '@playwright/test';
import { calls } from './tauri-mock';
import {
  useQuickbarMock,
  hideWithoutAnimation,
  expectListOnReopen,
  keepQuickBarOpen,
} from './quickbar-fixture';

useQuickbarMock();

const editor = (page: Page) => page.locator('section[aria-label="Annotate"]');
const ready = async (page: Page) => {
  await expect(editor(page).locator('footer')).not.toHaveAttribute('inert');
  await expect(editor(page)).toHaveCSS('transform', 'none');
};
async function drag(page: Page, x = 200, y = 170, right = 400, bottom = 300) {
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(right, bottom, { steps: 5 });
  await page.mouse.up();
}

async function selectImage(page: Page, width: number, height: number) {
  await page.evaluate(
    ([width, height]) => (window as any).annotationImage(width, height),
    [width, height]
  );
  const input = page.getByRole('combobox');
  await input.press('ArrowDown');
  await input.press('ArrowDown');
}

test('screenshots cover 4K export at original resolution without selection handles', async ({
  page,
}, info) => {
  await selectImage(page, 3840, 2160);
  await page.keyboard.press('Control+e');
  await ready(page);
  await drag(page);
  await page.keyboard.press('4');
  await page.mouse.click(220, 210);
  await page.keyboard.insertText('Review');
  await page.keyboard.press('Enter');
  const image = page.locator('aside .img-checkerboard img:visible');
  await expect(image).toHaveJSProperty('naturalWidth', 3840);
  const previous = (await image.getAttribute('src'))!;
  const shown = await page.evaluateHandle(() => {
    const widths: number[] = [];
    const track = () => {
      const el = document.querySelector<HTMLImageElement>('aside .img-checkerboard img.block');
      if (el) widths.push(el.naturalWidth);
      requestAnimationFrame(track);
    };
    track();
    return widths;
  });
  let release!: () => void;
  const pending = new Promise<void>((resolve) => (release = resolve));
  const requested = page.waitForRequest('**/clip/image/clip-2?*');
  await page.route('**/clip/image/clip-2?*', async (route) => {
    await pending;
    await route.fallback();
  });
  try {
    await page.keyboard.press('Control+s');
    await requested;
    await expect(editor(page)).toHaveCount(0);
    await expect(image).toHaveJSProperty('naturalWidth', 3840);
    await expect(image).toHaveAttribute('src', previous);
  } finally {
    release();
  }
  await expect(image).not.toHaveAttribute('src', previous);
  expect(await shown.evaluate((widths) => [...new Set(widths)])).toEqual([3840]);
  expect(
    await image.evaluate((el: HTMLImageElement) => [el.naturalWidth, el.naturalHeight])
  ).toEqual([3840, 2160]);
  const { at } = (await calls(page, 'save_annotation'))[0].args.document.shapes[1];
  const pixel = await image.evaluate((el: HTMLImageElement, at) => {
    const ctx = document.createElement('canvas').getContext('2d')!;
    ctx.drawImage(el, -Math.round(at.x), -Math.round(at.y));
    return Array.from(ctx.getImageData(0, 0, 1, 1).data);
  }, at);
  expect(pixel).toEqual([255, 255, 255, 255]);
  await image.screenshot({ path: info.outputPath('annotation-4k.png') });
});

test.describe('image annotation', () => {
  test.beforeEach(async ({ page }) => {
    await selectImage(page, 640, 416);
  });

  test.describe('kept open', () => {
    test.use({ userAgent: 'Macintosh' });
    test('annotation survives blur until hidden', async ({ page }) => {
      await keepQuickBarOpen(page);
      await page.locator('#quickbar-search').press('Control+e');
      await ready(page);
      await drag(page);
      await page.evaluate(() => window.dispatchEvent(new Event('blur')));
      await expect(editor(page)).toBeVisible();
      expect(await calls(page, 'save_annotation')).toHaveLength(0);
      await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
      await expect(editor(page)).toHaveCount(0);
      expect((await calls(page, 'save_annotation'))[0].args.document.shapes).toHaveLength(1);
    });
  });

  test('hiding QuickBar saves and removes the editor without animation frames', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('3');
    await drag(page);
    await page.evaluate(() => ((window as any).holdAnnotation = true));
    await hideWithoutAnimation(page);
    await expect(editor(page)).toHaveAttribute('aria-busy', 'true');
    await page.evaluate(() => (window as any).finishAnnotation());
    await expect(page.locator('#clip-item-clip-2 [data-tip="Annotated"]')).toHaveCount(1);
    const writes = await calls(page, 'save_annotation');
    expect(writes).toHaveLength(1);
    expect(writes[0].args.document.shapes).toMatchObject([{ type: 'pen' }]);
    await expectListOnReopen(page);
  });

  test('hiding QuickBar interrupts an editor exit started by blur', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await hideWithoutAnimation(page);
    await expectListOnReopen(page);
  });

  test('failed hidden save keeps the drawing and error on reopen', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    await page.evaluate(() => ((window as any).failAnnotation = true));
    await hideWithoutAnimation(page);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(editor(page).getByRole('alert')).toContainText('Could not save');
    await expect(editor(page).getByRole('button', { name: 'Save', exact: true })).toBeEnabled();
  });

  async function practiceAnnotation(page: Page) {
    await page.evaluate(async () => {
      const path = '/clipboard.js';
      const { clipboardStore } = await import(path);
      clipboardStore.onboardingCompleted = false;
    });
    await expect(page.locator('#onboarding-start')).toBeFocused();
    await page.evaluate(() => (window as any).emitTestEvent('onboarding-open'));
    const input = page.getByRole('combobox');
    await input.press('ArrowDown');
    await input.press('ArrowDown');
    await input.press('Control+e');
    await ready(page);
    await drag(page);
  }

  test('practice shows the saved annotation and refocuses welcome', async ({ page }) => {
    await practiceAnnotation(page);
    await page.keyboard.press('Enter');
    await expect(editor(page)).toHaveCount(0);
    await expect(page.locator('#onboarding-start')).toBeFocused();
    await expect(page.locator('.paper img')).toHaveAttribute('src', /v=annotation-/);
    expect(await calls(page, 'paste_clip', 'copy_to_system_clipboard')).toEqual([]);
  });

  test('a failed automatic save keeps the practice drawing on reopen', async ({ page }) => {
    await practiceAnnotation(page);
    await page.evaluate(() => ((window as any).failAnnotation = true));
    await hideWithoutAnimation(page);
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-opened'));
    await expect(editor(page).getByRole('alert')).toContainText('Could not save');
    await page.evaluate(() => ((window as any).failAnnotation = false));
    await page.keyboard.press('Enter');
    await expect(page.locator('#onboarding-start')).toBeFocused();
    await expect(page.locator('.paper img')).toHaveAttribute('src', /v=annotation-/);
  });

  test('a late annotation save cannot dismiss the next practice menu', async ({ page }) => {
    await practiceAnnotation(page);
    await page.evaluate(() => ((window as any).holdAnnotation = true));
    await page.keyboard.press('Enter');
    await page.waitForFunction(() => !!(window as any).finishAnnotation);
    const toggle = () => page.evaluate(() => (window as any).emitTestEvent('onboarding-open'));
    await toggle();
    await expect(page.locator('#onboarding-start')).toBeFocused();
    await toggle();
    await page.getByRole('combobox').press('Control+k');
    const search = page.getByPlaceholder('Search actions');
    await expect(search).toBeFocused();
    await page.evaluate(() => (window as any).finishAnnotation());
    await expect(page.locator('#clip-item-clip-2 [data-tip="Annotated"]')).toHaveCount(1);
    await expect(search).toBeFocused();
    expect(await calls(page, 'paste_clip', 'copy_to_system_clipboard')).toEqual([]);
  });

  test('rectangle saves before Enter takes the image', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    await page.keyboard.press('Enter');
    await expect(editor(page)).toHaveCount(0);
    const actions = await calls(page, 'save_annotation', 'paste_clip');
    expect(actions.map((call) => call.cmd)).toEqual(['save_annotation', 'paste_clip']);
    expect(actions[0].args).toMatchObject({
      id: 'clip-2',
      width: 640,
      height: 416,
      document: { crop: null, shapes: [{ type: 'rect', color: 'red' }] },
    });
    expect(actions[1].args).toMatchObject({ id: 'clip-2', mode: 'paste' });
  });

  test('text composition, shortcuts, undo, save and restore original', async ({ page }) => {
    await page.locator('aside').getByRole('button', { name: 'Annotate' }).click();
    await ready(page);
    await page.keyboard.press('4');
    await page.mouse.click(250, 200);
    const input = editor(page).getByRole('textbox');
    await input.fill('中文');
    await input.dispatchEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true });
    await expect(input).toBeVisible();
    await input.press('Shift+Enter');
    await page.keyboard.insertText('2');
    await input.press('Enter');
    await expect(input).toHaveCount(0);
    await page.keyboard.press('2');
    await expect(editor(page).getByRole('button', { name: 'Arrow' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await drag(page, 420, 320, 510, 380);
    await page.keyboard.press('Control+z');
    await page.keyboard.press('Control+s');
    await expect(editor(page)).toHaveCount(0);
    expect((await calls(page, 'save_annotation'))[0].args.document.shapes).toMatchObject([
      { type: 'text', text: '中文\n2' },
    ]);
    await expect(page.locator('#clip-item-clip-2')).toHaveAttribute('aria-selected', 'true');
    const thumbnail = page.locator('#clip-item-clip-2 img[src*="/thumb/"]');
    const preview = page.locator('aside .img-checkerboard img:visible');
    await expect(thumbnail).toHaveAttribute('src', /clip-2\?v=annotation-1$/);
    await expect(preview).toHaveAttribute('src', /\/image\/clip-2\?v=annotation-1$/);
    await page.keyboard.press('Control+k');
    await expect(page.locator('#action-restoreImage')).toBeVisible();
    await expect(page.locator('#action-compress')).toHaveCount(0);
    await page.locator('#action-restoreImage').click();
    await expect.poll(() => calls(page, 'remove_annotation')).toHaveLength(1);
    expect(await calls(page, 'get_annotation')).toHaveLength(1);
    await expect(page.locator('#clip-item-clip-2 [data-tip="Annotated"]')).toHaveCount(0);
    await expect(thumbnail).toHaveAttribute('src', /clip-2\?v=original$/);
    await expect(preview).toHaveAttribute('src', /\/image\/clip-2\?v=original$/);
    expect(await calls(page, 'paste_clip')).toEqual([]);
  });

  test('saving a mask clears the previous QR code and recognized words', async ({ page }) => {
    const qr = page.locator('aside').getByRole('group', { name: 'QR code in this image' });
    await expect(qr).toBeVisible();
    const mask = async () => {
      await page.keyboard.press('Control+e');
      await ready(page);
      await page.keyboard.press('5');
      await drag(page);
      await page.keyboard.press('Control+s');
      await expect(editor(page)).toHaveCount(0);
    };
    await mask();
    await expect(qr).toHaveCount(0);
    const input = page.getByRole('combobox');
    for (let i = 2; i < 9; i++) await input.press('ArrowDown');
    const words = page.locator('aside .img-checkerboard span');
    await expect(words).toHaveCount(8);
    await mask();
    await expect(words).toHaveCount(0);
    await page.keyboard.press('Control+k');
    await expect(page.locator('#action-restoreImage')).toBeVisible();
    await expect(page.locator('#action-imageText')).toHaveCount(0);
  });

  test('failed save prevents paste and keeps the drawing for retry', async ({ page }) => {
    await page.keyboard.press('Shift+F10');
    await page.getByRole('menuitem', { name: /Annotate/ }).click();
    await ready(page);
    await drag(page);
    await page.evaluate(() => ((window as any).failAnnotation = true));
    await page.keyboard.press('Enter');
    await expect(editor(page).getByRole('alert')).toContainText('Could not save');
    expect(await calls(page, 'paste_clip')).toEqual([]);
    await page.evaluate(() => ((window as any).failAnnotation = false));
    await page.keyboard.press('Control+Enter');
    await expect.poll(() => calls(page, 'paste_clip')).toHaveLength(1);
    expect((await calls(page, 'paste_clip'))[0].args.mode).toBe('copy');
    expect((await calls(page, 'save_annotation'))[1].args.document.shapes).toHaveLength(1);
  });

  test('hidden editor saves only cropped pixels with a fully opaque cover', async ({ page }) => {
    await page.keyboard.press('Control+k');
    await page.locator('#action-annotate').click();
    await ready(page);
    await page.keyboard.press('5');
    await drag(page, 230, 190, 370, 275);
    await page.keyboard.press('6');
    await drag(page, 150, 110, 460, 360);
    await page.keyboard.press('1');
    await page.evaluate(() => (window as any).emitTestEvent('quickbar-hidden'));
    await expect(editor(page)).toHaveCount(0);
    const { crop, shapes } = (await calls(page, 'save_annotation'))[0].args.document;
    expect(crop.width).toBeLessThan(640);
    expect(shapes[0]).toMatchObject({ type: 'mask', color: 'black' });
    const result = await page.evaluate(
      async ({ crop, rect }) => {
        const api = (window as any).__TAURI_INTERNALS__;
        const { imageVersion } = await api.invoke('get_clip', {
          id: 'clip-2',
        });
        const image = new Image();
        image.src = `${api.convertFileSrc('image', 'clip')}/clip-2?v=${imageVersion}`;
        await image.decode();
        const canvas = document.createElement('canvas');
        canvas.width = image.width;
        canvas.height = image.height;
        const ctx = canvas.getContext('2d')!;
        ctx.drawImage(image, 0, 0);
        const { data } = ctx.getImageData(
          rect.x - crop.x,
          rect.y - crop.y,
          rect.width,
          rect.height
        );
        return {
          width: image.width,
          height: image.height,
          opaque: data.every((v, i) => v === (i % 4 === 3 ? 255 : 23)),
        };
      },
      { crop, rect: shapes[0].rect }
    );
    expect(result).toEqual({ width: crop.width, height: crop.height, opaque: true });
    expect(await calls(page, 'paste_clip')).toEqual([]);
  });

  test('reopens the saved document, cancels a drag, and removes the last mark', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    await page.keyboard.press('Control+s');
    await expect(editor(page)).toHaveCount(0);
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.mouse.move(250, 220);
    await page.mouse.down();
    await page.mouse.move(380, 260);
    await page.keyboard.press('Escape');
    await page.mouse.up();
    await expect(editor(page)).toBeVisible();
    await page.mouse.click(300, 170);
    await page.keyboard.press('Backspace');
    await page.keyboard.press('Control+s');
    await expect(editor(page)).toHaveCount(0);
    expect(await calls(page, 'remove_annotation')).toHaveLength(1);
    expect(await calls(page, 'save_annotation')).toHaveLength(1);
  });

  test('screenshots cover discard confirmation, keyboard isolation and continuing edits', async ({
    page,
  }, info) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await expect(editor(page).getByRole('button', { name: 'Undo' })).toHaveCount(1);
    await drag(page);
    const dialog = page.getByRole('alertdialog', { name: 'Discard changes?' });
    const keep = dialog.getByRole('button', { name: 'Keep Editing' });
    await page.keyboard.press('Escape');
    await expect(keep).toBeFocused();
    await page.screenshot({
      path: info.outputPath('annotation-discard.png'),
      animations: 'disabled',
    });
    for (const key of ['2', 'Delete', 'Control+z', 'Control+s', 'Meta+s', 'Control+Enter']) {
      await page.keyboard.press(key);
      await expect(keep).toBeFocused();
    }
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(editor(page).getByRole('button', { name: 'Rectangle' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(editor(page).getByRole('button', { name: 'Save' })).toBeEnabled();
    await editor(page).getByRole('button', { name: 'Cancel', exact: true }).click();
    await keep.click();
    await expect(dialog).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(keep).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(dialog).toHaveCount(0);
    await page.keyboard.press('2');
    await expect(editor(page).getByRole('button', { name: 'Arrow' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await page.keyboard.press('Escape');
    const discarded = await dialog
      .getByRole('button', { name: 'Discard', exact: true })
      .evaluate(async (button: HTMLButtonElement) => {
        button.click();
        await new Promise(requestAnimationFrame);
        return !document.querySelector('section.quickbar-panel');
      });
    expect(discarded).toBe(true);
    await expect(page.getByRole('combobox')).toBeFocused();
    expect(await calls(page, 'save_annotation', 'remove_annotation')).toEqual([]);
    expect(await calls(page, 'paste_clip')).toEqual([]);
  });

  test('Escape closes unchanged and fully undone edits without saving', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('Escape');
    await expect(editor(page)).toHaveCount(0);
    await expect(page.getByRole('combobox')).toBeFocused();
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    await page.keyboard.press('Control+z');
    await page.keyboard.press('Escape');
    await expect(editor(page)).toHaveCount(0);
    expect(await calls(page, 'save_annotation', 'paste_clip')).toEqual([]);
  });

  test('hiding during confirmation saves pending text and dismisses the dialog', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('4');
    await page.mouse.click(270, 190);
    await editor(page).getByRole('textbox').fill('Pending');
    await editor(page).getByRole('button', { name: 'Cancel' }).click();
    await expect(page.getByRole('alertdialog')).toBeVisible();
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(page.getByRole('alertdialog')).toHaveCount(0);
    await expect(editor(page)).toHaveCount(0);
    expect((await calls(page, 'save_annotation'))[0].args.document.shapes).toMatchObject([
      { type: 'text', text: 'Pending' },
    ]);
  });

  test('Save requires a change, keeps edits and never takes the clip', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    const save = editor(page).getByRole('button', { name: 'Save', exact: true });
    const actions = editor(page).locator('footer > div:last-child button');
    await expect(actions).toHaveText(['Cancel', 'Save', 'Copy', 'Paste']);
    await page.evaluate(() => {
      const w = window as any;
      w.autoPaste = false;
      w.emitTestEvent('settings-changed');
    });
    await expect(actions).toHaveText(['Cancel', 'Save', 'Paste', 'Copy']);
    await expect(save).toHaveAttribute('data-tip', 'Save');
    await expect(save).toHaveAttribute('data-tip-keys', /^(Ctrl\+|⌘)S$/);
    await expect(save).toBeDisabled();
    await page.keyboard.press('Control+s');
    await drag(page);
    await expect(save).toBeEnabled();
    await page.keyboard.press('Control+z');
    await expect(save).toBeDisabled();
    await page.keyboard.press('4');
    await page.mouse.click(250, 200);
    const input = editor(page).getByRole('textbox');
    await input.fill('discard');
    await input.press('Escape');
    await expect(save).toBeDisabled();
    await page.mouse.click(250, 200);
    await input.fill('keep');
    await input.dispatchEvent('keydown', {
      key: 's',
      ctrlKey: true,
      isComposing: true,
      bubbles: true,
    });
    await expect(input).toBeVisible();
    await save.click();
    await expect(editor(page)).toHaveCount(0);
    await page.keyboard.press('Control+e');
    await ready(page);
    await expect(save).toBeDisabled();
    await drag(page);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Discard', exact: true }).click();
    await expect(editor(page)).toHaveCount(0);
    const writes = await calls(page, 'save_annotation', 'remove_annotation', 'paste_clip');
    expect(writes).toHaveLength(1);
    expect(writes[0].args.document.shapes).toMatchObject([{ type: 'text', text: 'keep' }]);
  });

  test('outside drags start on the edge and outside clicks never select or add text', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page, 3, 100, 190, 185);
    await page.mouse.click(3, 135);
    await page.keyboard.press('Backspace');
    await page.keyboard.press('4');
    await page.mouse.click(3, 135);
    await expect(editor(page).getByRole('textbox')).toHaveCount(0);
    for (const key of ['2', '3', '5', '6']) {
      await page.keyboard.press(key);
      await drag(page, 10, 10, 320, 250);
    }
    await page.keyboard.press('Meta+s');
    await expect(editor(page)).toHaveCount(0);
    const { crop, shapes } = (await calls(page, 'save_annotation'))[0].args.document;
    expect(crop).toMatchObject({ x: 0, y: 0 });
    expect(shapes).toHaveLength(4);
    expect(shapes[0]).toMatchObject({ type: 'rect', rect: { x: 0 } });
    expect(shapes[1].points[0]).toEqual({ x: 0, y: 0 });
    expect(shapes[2].points[0]).toEqual({ x: 0, y: 0 });
    expect(shapes[3]).toMatchObject({ type: 'mask', rect: { x: 0, y: 0 } });
  });

  test('screenshots cover the synced cover warning and save controls', async ({ page }, info) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('5');
    await expect(editor(page).getByRole('button', { name: 'Cover' })).toHaveAttribute(
      'aria-pressed',
      'true'
    );
    await expect(
      editor(page)
        .getByRole('status')
        .filter({ hasText: /Covers/ })
    ).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(editor(page)).toHaveCount(0);
    await page.evaluate(() => {
      const w = window as any;
      w.syncStatus.devices = [{ ...w.peer, connected: false }];
    });
    await page.keyboard.press('Control+e');
    await ready(page);
    const warning = editor(page)
      .getByRole('status')
      .filter({ hasText: /Covers/ });
    await expect(warning).toHaveCount(0);
    await page.keyboard.press('5');
    await expect(warning).toContainText('Other computers keep the original image');
    await drag(page);
    await page.screenshot({ path: info.outputPath('annotation-cover-sync.png') });
    await page.keyboard.press('1');
    await expect(warning).toHaveCount(0);
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(editor(page)).toHaveCount(0);
    expect(await calls(page, 'save_annotation')).toHaveLength(1);
  });

  test('screenshots cover long and short arrows, moving and resizing by the tip', async ({
    page,
  }, info) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('2');
    await drag(page, 520, 370, 320, 275);
    await drag(page, 365, 207, 330, 207);
    await page.keyboard.press('1');
    const surface = editor(page).locator('canvas').last();
    await page.mouse.move(420, 322);
    await expect(surface).toHaveCSS('cursor', 'move');
    await page.screenshot({ path: info.outputPath('annotation-arrows.png') });
    await drag(page, 420, 322, 420, 352);
    await page.mouse.move(320, 305);
    await expect(surface).toHaveCSS('cursor', 'nwse-resize');
    await page.keyboard.down('Shift');
    await drag(page, 320, 305, 350, 390);
    await page.keyboard.up('Shift');
    await page.mouse.move(350, 400);
    await expect(surface).toHaveCSS('cursor', 'ew-resize');
    await page.keyboard.press('Control+s');
    await expect(editor(page)).toHaveCount(0);
    const { shapes } = (await calls(page, 'save_annotation'))[0].args.document;
    expect(shapes).toHaveLength(2);
    for (const shape of shapes) {
      expect(shape.type).toBe('arrow');
      expect(shape.points).toHaveLength(2);
      expect(shape.points[0].y).toBeCloseTo(shape.points[1].y);
    }
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.mouse.move(420, 400);
    await expect(surface).toHaveCSS('cursor', 'move');
  });

  test('resize handles, crop, text and space take precedence over the drawing cursor', async ({
    page,
  }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page);
    const surface = editor(page).locator('canvas').last();
    const cursor = async (x: number, y: number, name: string) => {
      await page.mouse.move(x, y);
      await expect(surface).toHaveCSS('cursor', name);
    };
    await cursor(200, 170, 'nwse-resize');
    await cursor(400, 170, 'nesw-resize');
    await cursor(300, 170, 'move');
    await page.keyboard.down('Space');
    await expect(surface).toHaveCSS('cursor', 'grab');
    await page.keyboard.up('Space');
    await page.keyboard.press('4');
    await expect(surface).toHaveCSS('cursor', 'move');
    await cursor(300, 200, 'text');
    await page.keyboard.press('6');
    await cursor(300, 170, 'crosshair');
    await drag(page);
    await cursor(300, 170, 'ns-resize');
    await cursor(400, 235, 'ew-resize');
  });

  test('screenshots cover contrasting text outlines while typing and after editing', async ({
    page,
  }, info) => {
    await page.evaluate(() => (window as any).annotationImage(640, 416, true));
    await page.keyboard.press('Control+e');
    await ready(page);
    await page.keyboard.press('4');
    const input = editor(page).getByRole('textbox');
    for (const [i, color] of ['Red', 'Blue', 'Black', 'Yellow'].entries()) {
      await page.mouse.click(305, 194 + i * 45);
      await editor(page).getByRole('button', { name: color, exact: true }).click();
      await input.fill('Review the selected orders');
      await expect(input).toHaveCSS(
        '-webkit-text-stroke-color',
        color === 'Yellow' ? /^rgba\(0, 0, 0, 0\.7/ : 'rgb(255, 255, 255)'
      );
      if (color === 'Yellow')
        await page.screenshot({ path: info.outputPath('annotation-text-input.png') });
      await input.press('Enter');
    }
    await page.mouse.move(330, 205);
    await expect(editor(page).locator('canvas').last()).toHaveCSS('cursor', 'move');
    await page.screenshot({ path: info.outputPath('annotation-text-stroke.png') });
  });

  test('toolbar zoom and redo respect the drawing history', async ({ page }) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    const button = (name: string) => editor(page).getByRole('button', { name, exact: true });
    await expect(button('Reset zoom')).toHaveText('123%');
    await button('Zoom in').click();
    await expect(button('Reset zoom')).toHaveText('185%');
    await button('Reset zoom').click();
    await expect(button('Zoom out')).toBeDisabled();
    await drag(page, 260, 190, 430, 375);
    await button('Undo').click();
    await expect(button('Save')).toBeDisabled();
    await button('Redo').click();
    await expect(button('Save')).toBeEnabled();
  });

  test('screenshots cover light, dark, pink and 520px toolbar', async ({ page }, info) => {
    await page.keyboard.press('Control+e');
    await ready(page);
    await drag(page, 655, 410, 780, 474);
    await page.keyboard.press('2');
    await drag(page, 530, 515, 685, 482);
    await page.keyboard.press('1');
    await expect(editor(page).getByRole('button', { name: 'Pen', exact: true })).toBeVisible();
    const icons = editor(page).locator('footer > div:first-child svg');
    await expect(icons).toHaveCount(9);
    for (const theme of ['light', 'dark', 'light-pink', 'narrow']) {
      if (theme === 'narrow') await page.setViewportSize({ width: 520, height: 420 });
      else
        await page.evaluate(
          (value) =>
            window.dispatchEvent(new StorageEvent('storage', { key: 'theme', newValue: value })),
          theme
        );
      await page.evaluate(
        () =>
          new Promise<void>((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
          )
      );
      for (const area of [editor(page), editor(page).locator('footer')]) {
        expect(await area.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
      }
      expect(
        await icons.evaluateAll((nodes) =>
          nodes.every((node) => {
            const style = getComputedStyle(node);
            return style.width === '18px' && style.height === '18px' && style.strokeWidth === '2px';
          })
        )
      ).toBe(true);
      await page.screenshot({ path: info.outputPath('annotation-' + theme + '.png') });
    }
  });
});
