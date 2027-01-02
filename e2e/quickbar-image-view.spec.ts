import { expect, test, type Page } from '@playwright/test';
import { calls } from './tauri-mock';
import { expectMotion, record } from './motion';
import { useQuickbarMock } from './quickbar-fixture';

useQuickbarMock();

async function capture(page: Page, id: string, width: number, height: number) {
  await page.evaluate(
    ({ id, width, height }) => {
      const canvas = document.createElement('canvas');
      Object.assign(canvas, { width, height });
      const context = canvas.getContext('2d')!;
      for (let index = 0; index < 8; index++) {
        context.fillStyle = `hsl(${index * 45} 60% 60%)`;
        context.fillRect(0, (height / 8) * index, width, height / 8);
      }
      (window as any).captureImage(id, canvas);
    },
    { id, width, height }
  );
  await expect(page.locator('#clip-item-' + id)).toBeVisible();
}

function box(page: Page, selector: string) {
  return page.locator(selector).evaluate((node) => {
    const { x, y, width, height } = node.getBoundingClientRect();
    return { x, y, width, height };
  });
}

const image = '[data-preview-image]';
const stage = '[data-image-stage]';
const percent = (page: Page) => page.getByRole('button', { name: 'Reset zoom' });

async function show(page: Page, id: string) {
  await page.locator('#clip-item-' + id + ' .clip-hit').hover();
  await expect(page.locator('aside ' + image + '[data-preview-image="' + id + '"]')).toBeVisible();
}

test.describe('image preview', () => {
  test('zooms around the pointer, pans, and returns to the default view', async ({ page }) => {
    await page.clock.install();
    await capture(page, 'other', 640, 480);
    await capture(page, 'desk', 1920, 1080);
    await show(page, 'desk');
    const home = await box(page, image);
    expect(home.width / home.height).toBeCloseTo(1920 / 1080, 1);
    const shown = Math.round((home.width / 1920) * 100) + '%';
    await expect(percent(page)).toHaveText(shown);

    const pointer = { x: home.x + home.width * 0.25, y: home.y + home.height * 0.5 };
    await page.mouse.move(pointer.x, pointer.y);
    await page.keyboard.down('Control');
    for (let step = 0; step < 4; step++) await page.mouse.wheel(0, -60);
    await page.keyboard.up('Control');
    await expect.poll(async () => (await box(page, image)).width).toBeGreaterThan(home.width * 5);
    const zoomed = await box(page, image);
    expect((pointer.x - zoomed.x) / zoomed.width).toBeCloseTo(0.25, 1);
    expect((pointer.y - zoomed.y) / zoomed.height).toBeCloseTo(0.5, 1);

    await page.mouse.down();
    await page.mouse.move(pointer.x - 40, pointer.y - 30, { steps: 4 });
    await page.mouse.up();
    const panned = await box(page, image);
    expect(panned.x).toBeCloseTo(zoomed.x - 40, 0);
    expect(panned.y).toBeCloseTo(zoomed.y - 30, 0);
    await page.mouse.wheel(0, 50);
    await expect.poll(async () => (await box(page, image)).y).toBeCloseTo(panned.y - 50, 0);

    await page.mouse.click(pointer.x, pointer.y);
    await page.clock.runFor(400);
    await expect(page.locator('section[aria-label="Annotate"]')).toHaveCount(0);
    await percent(page).click();
    await expect.poll(() => box(page, image)).toEqual(home);
    await page.mouse.dblclick(pointer.x, pointer.y);
    await expect(percent(page)).toHaveText('100%');
    await expect(page.locator('section[aria-label="Annotate"]')).toHaveCount(0);

    await show(page, 'other');
    await show(page, 'desk');
    expect(await box(page, image)).toEqual(home);
    await page.mouse.click(pointer.x, pointer.y);
    await expect(page.locator('section[aria-label="Annotate"]')).toBeVisible();
  });

  test('shows a long image from its top and scrolls through it', async ({ page }) => {
    await capture(page, 'long', 600, 6000);
    await show(page, 'long');
    const area = await box(page, stage);
    const start = await box(page, image);
    expect(start.width).toBeGreaterThan(area.width * 0.8);
    expect(start.height).toBeGreaterThan(area.height * 2);
    expect(start.y).toBeGreaterThanOrEqual(area.y);
    await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2);
    await page.mouse.wheel(0, 300);
    await expect.poll(async () => (await box(page, image)).y).toBeCloseTo(start.y - 300, 0);
  });

  test.describe('motion', () => {
    test.use({ reducedMotion: 'no-preference' });

    test('buttons and double-clicks zoom smoothly', async ({ page }) => {
      await capture(page, 'desk', 1920, 1080);
      await show(page, 'desk');
      const targets = { image, header: 'aside header', footer: 'aside footer' };
      const modes = { image: 'smooth', header: 'still', footer: 'still' } as const;
      const area = await box(page, stage);
      const center = [area.x + area.width / 2, area.y + area.height / 2] as const;
      await page.mouse.move(...center);
      const zoomIn = page.locator('aside').getByRole('button', { name: 'Zoom in' });
      expectMotion(await record(page, targets, () => zoomIn.click()), modes);
      expectMotion(await record(page, targets, () => percent(page).click()), modes);
      expectMotion(await record(page, targets, () => page.mouse.dblclick(...center)), modes);
    });
  });
});

test.describe('stitch', () => {
  async function select(page: Page) {
    await capture(page, 'c', 400, 300);
    await capture(page, 'b', 800, 400);
    await capture(page, 'a', 400, 400);
    for (const id of ['a', 'b', 'c'])
      await page.locator('#clip-item-' + id + ' .clip-glyph').click();
    await expect(page.locator('[data-stitch-size]')).toHaveText('800 × 1800');
    await expect(page.locator('[data-image] img')).toHaveCount(3);
    await page.waitForFunction(
      () => !document.getAnimations().some(({ playState }) => playState === 'running')
    );
  }

  const piece = (id: string) => '[data-stitch="' + id + '"]';
  const order = (page: Page) =>
    page.locator('[data-image]').evaluateAll((nodes) =>
      nodes
        .map((node) => ({ id: node.getAttribute('data-image'), y: node.getBoundingClientRect().y }))
        .sort((first, second) => first.y - second.y)
        .map(({ id }) => id)
    );

  test('dragging, arrow keys and removing set the pasted order', async ({ page }) => {
    await page.clock.install();
    await select(page);
    const first = await box(page, piece('a'));
    const last = await box(page, piece('c'));
    await page.mouse.move(first.x + 20, first.y + 20);
    await page.mouse.down();
    await page.mouse.move(first.x + 20, last.y + last.height, { steps: 8 });
    await expect.poll(() => order(page)).toEqual(['b', 'c', 'a']);
    const before = (await calls(page, 'prepare_stitch')).length;
    await page.clock.runFor(150);
    expect(await calls(page, 'prepare_stitch')).toHaveLength(before);
    await page.mouse.up();

    const moved = page.locator('[data-image="a"]');
    await expect(moved).toHaveAccessibleName('3 of 3, 400 × 400');
    await moved.focus();
    await page.keyboard.press('ArrowUp');
    await expect(moved).toHaveAccessibleName('2 of 3, 400 × 400');
    await expect(moved).toBeFocused();
    await page.locator(piece('b')).hover();
    await page.locator(piece('b')).getByRole('button', { name: 'Remove' }).click();
    await expect(page.locator('[data-image]')).toHaveCount(2);
    await page.getByRole('combobox').press('Enter');
    await expect.poll(() => calls(page, 'use_image_result')).toHaveLength(1);
    expect((await calls(page, 'begin_image')).at(-1)?.args.ids).toEqual(['a', 'c']);
  });

  test('the size reflects scaling and a failure keeps the images', async ({ page }) => {
    await page.evaluate(() => ((window as any).stitchFails = true));
    await capture(page, 'b', 4000, 6000);
    await capture(page, 'a', 4000, 6000);
    for (const id of ['a', 'b']) await page.locator('#clip-item-' + id + ' .clip-glyph').click();
    const selection = page.locator('[data-selection]');
    await expect(selection).toContainText('scaled to 82%');
    await expect(selection.getByRole('button', { name: 'Same width' })).toHaveCount(0);
    await expect(selection.getByRole('alert')).toBeVisible();
    await expect(selection.locator('[data-image] img')).toHaveCount(2);
    await expect(selection.getByRole('button', { name: 'Stitch and paste' })).toBeDisabled();
    await selection.getByRole('button', { name: 'Horizontal' }).click();
    await page.evaluate(() => ((window as any).stitchFails = false));
    await selection.getByRole('button', { name: 'Vertical' }).click();
    await expect(selection.getByRole('alert')).toHaveCount(0);
    await expect(selection.getByRole('button', { name: 'Stitch and paste' })).toBeEnabled();
  });

  test.describe('motion', () => {
    test.use({ reducedMotion: 'no-preference' });

    test('pieces glide when the layout changes', async ({ page }) => {
      await select(page);
      const pieces = { a: piece('a'), b: piece('b'), c: piece('c') };
      const smooth = { a: 'smooth', b: 'smooth', c: 'smooth' } as const;
      for (const name of ['Horizontal', 'Vertical', 'Same width'])
        expectMotion(
          await record(page, pieces, () => page.getByRole('button', { name, exact: true }).click()),
          smooth
        );

      const from = await box(page, piece('a'));
      await page.mouse.move(from.x + 20, from.y + 20);
      await page.mouse.down();
      await page.mouse.move(from.x + 20, from.y + 60, { steps: 4 });
      expectMotion(await record(page, { a: piece('a') }, () => page.mouse.up()), { a: 'smooth' });

      await page.locator(piece('a')).hover();
      const remove = page.locator(piece('a')).getByRole('button', { name: 'Remove' });
      const rest = { b: piece('b'), c: piece('c') };
      expectMotion(await record(page, rest, () => remove.click()), { b: 'smooth', c: 'smooth' });
    });
  });
});
