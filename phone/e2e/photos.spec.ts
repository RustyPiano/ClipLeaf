import { expect, test, type Page } from '@playwright/test';
import { expectMotion, record } from '../../e2e/motion';

type Point = [x: number, y: number];
type Box = { x: number; y: number; width: number; height: number };

const receive = (page: Page, kind: string) =>
  page.evaluate(
    (detail) => window.dispatchEvent(new CustomEvent('mock:receive', { detail })),
    kind
  );

const tile = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const viewer = (page: Page) => page.getByRole('dialog');
const picture = (page: Page) => page.locator('[data-picture]');
const scale = (page: Page) =>
  picture(page).evaluate((node) => new DOMMatrix(getComputedStyle(node).transform).a);

async function touch(page: Page, ...fingers: Point[][]) {
  await picture(page).evaluate(async (node, fingers) => {
    const frame = () => new Promise(requestAnimationFrame);
    const send = (type: string, [clientX, clientY]: Point, pointerId: number) =>
      node.dispatchEvent(
        new PointerEvent(type, {
          bubbles: true,
          pointerId,
          pointerType: 'touch',
          clientX,
          clientY,
        })
      );
    fingers.forEach((path, id) => send('pointerdown', path[0], id + 1));
    for (let step = 1; step < fingers[0].length; step++) {
      await frame();
      fingers.forEach((path, id) => send('pointermove', path[step], id + 1));
    }
    fingers.forEach((path, id) => send('pointerup', path.at(-1)!, id + 1));
  }, fingers);
}

async function doubleTap(page: Page) {
  await picture(page).evaluate((node) => {
    for (const pointerId of [1, 2]) {
      const tap = { bubbles: true, pointerId, pointerType: 'touch', clientX: 200, clientY: 400 };
      node.dispatchEvent(new PointerEvent('pointerdown', tap));
      node.dispatchEvent(new PointerEvent('pointerup', tap));
    }
  });
}

function line(from: Point, to: Point, steps = 8): Point[] {
  return Array.from({ length: steps + 1 }, (_, step) => [
    from[0] + ((to[0] - from[0]) * step) / steps,
    from[1] + ((to[1] - from[1]) * step) / steps,
  ]);
}

async function openPhotos(page: Page, name = 'IMG_4002.jpg') {
  await page.goto('/#mock=photos');
  await expect(page.locator('[data-photo] img')).toHaveCount(11);
  await tile(page, name).click();
  await expect(viewer(page)).toBeVisible();
  await settled(page);
}

const settled = (page: Page) =>
  page.waitForFunction(() =>
    document.getAnimations().every((animation) => animation.playState !== 'running')
  );

for (const [scenario, count] of [
  ['empty', 1],
  ['photos', 8],
] as const) {
  test(`a single photo becomes a grid without jumping in ${scenario}`, async ({ page }) => {
    await page.goto(`/#mock=${scenario}`);
    if (scenario === 'empty') await receive(page, 'image');
    const last = page.locator('li').last();
    await expect(last.getByRole('button', { name: '存储', exact: true })).toBeVisible();
    await settled(page);
    const film = await record(page, { first: 'li:last-child [data-photo]' }, () =>
      receive(page, 'image')
    );
    expectMotion(film, { first: 'smooth' });
    expect(film.frames.at(-1)!.first.width).toBeLessThan(film.frames[0].first.width);
    await expect(page.locator('li')).toHaveCount(count);
    await expect(last.getByRole('button', { name: '全部存储', exact: true })).toBeVisible();
  });
}

test('photos open from their place and return to it', async ({ page }) => {
  await page.goto('/#mock=photos');
  await expect(page.locator('[data-photo] img')).toHaveCount(11);
  await tile(page, 'IMG_4002.jpg').scrollIntoViewIfNeeded();
  const id = await tile(page, 'IMG_4002.jpg').evaluate(
    (node) => node.closest<HTMLElement>('[data-photo]')!.dataset.photo
  );
  const targets = { tile: `[data-photo="${id}"]`, picture: '[data-picture]' };
  const distance = (from: Box, to: Box) =>
    Math.hypot(
      from.x + from.width / 2 - to.x - to.width / 2,
      from.y + from.height / 2 - to.y - to.height / 2
    );

  const opening = await record(page, targets, () => tile(page, 'IMG_4002.jpg').click());
  const shown = opening.frames.filter((frame) => frame.picture.id);
  const [start, end] = [shown[0].picture, shown.at(-1)!.picture];
  expect(distance(start, opening.frames[0].tile)).toBeLessThan(distance(start, end) * 0.1);
  expectMotion({ frames: shown, turn: null }, { picture: 'smooth' });
  expect(end.width).toBe(page.viewportSize()!.width);

  const closing = await record(page, targets, () =>
    page.getByRole('button', { name: '关闭' }).click()
  );
  const leaving = closing.frames.filter((frame) => frame.picture.id);
  expectMotion({ frames: leaving, turn: null }, { picture: 'smooth' });
  const last = closing.frames.at(-1)!;
  expect(last.tile.opacity).toBe(1);
  await expect(viewer(page)).toHaveCount(0);
  await expect(tile(page, 'IMG_4002.jpg')).toBeFocused();
});

test('going back closes the photo and keeps the page', async ({ page }) => {
  await page.goto('/#mock=photos');
  await page.evaluate(() => Object.assign(window, { kept: true }));
  await tile(page, 'IMG_4002.jpg').click();
  await expect(viewer(page)).toBeVisible();
  const focused = await page.locator('textarea').evaluate((node) => {
    node.focus();
    return document.activeElement === node;
  });
  expect(focused).toBe(false);
  await page.goBack();
  await expect(viewer(page)).toHaveCount(0);
  await tile(page, 'IMG_4001.jpg').click();
  await expect(viewer(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(viewer(page)).toHaveCount(0);
  await expect(page).toHaveURL(/#mock=photos$/);
  expect(await page.evaluate(() => 'kept' in window)).toBe(true);
  await expect(page.getByRole('status')).toHaveText('已连接');
});

test('swiping turns pages within the group and swiping down closes', async ({ page }) => {
  await openPhotos(page);
  await expect(viewer(page)).toContainText('2 / 5');
  await touch(page, line([300, 400], [80, 405]));
  await expect(viewer(page)).toContainText('3 / 5');
  await touch(page, line([80, 400], [300, 405]));
  await expect(viewer(page)).toContainText('2 / 5');
  await touch(page, line([80, 400], [300, 405]));
  await expect(viewer(page)).toContainText('1 / 5');
  await touch(page, line([80, 400], [300, 405]));
  await expect(viewer(page)).toContainText('1 / 5');
  await touch(page, line([200, 300], [205, 600]));
  await expect(viewer(page)).toHaveCount(0);
  await expect(tile(page, 'IMG_4001.jpg')).toBeVisible();
});

test('double tap and pinch zoom without closing', async ({ page }) => {
  await openPhotos(page);
  await doubleTap(page);
  await expect.poll(() => scale(page)).toBe(2);
  await touch(page, line([200, 300], [205, 600]));
  await expect(viewer(page)).toBeVisible();
  await doubleTap(page);
  await expect.poll(() => scale(page)).toBe(1);
  await touch(page, line([180, 400], [80, 400]), line([220, 400], [320, 400]));
  await expect.poll(() => scale(page)).toBeGreaterThan(2);
  await touch(page, line([20, 400], [190, 400]), line([380, 400], [200, 400]));
  await expect.poll(() => scale(page)).toBe(1);
});

test('saves one photo from the viewer and a whole group at once', async ({ page }) => {
  await page.addInitScript(() => {
    const shared: string[][] = [];
    Object.assign(window, { shared });
    Object.assign(Navigator.prototype, {
      canShare: () => true,
      share: async ({ files }: { files: File[] }) => {
        shared.push(files.map((file) => file.name));
      },
    });
  });
  await openPhotos(page);
  await viewer(page).getByRole('button', { name: '存储' }).click();
  await page.getByRole('button', { name: '关闭' }).click();
  await expect(viewer(page)).toHaveCount(0);
  await page.getByRole('button', { name: '全部存储' }).click();
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { shared: string[][] }).shared))
    .toEqual([['IMG_4002.jpg'], [1, 2, 3, 4, 5].map((index) => `IMG_400${index}.jpg`)]);
});

test('downloads every photo when sharing is unavailable', async ({ page }) => {
  await page.addInitScript(() => {
    Object.assign(Navigator.prototype, { canShare: () => false });
  });
  await page.goto('/#mock=photos');
  const names: string[] = [];
  page.on('download', (download) => names.push(download.suggestedFilename()));
  await page.getByRole('button', { name: '全部存储' }).click();
  await expect.poll(() => names.sort()).toEqual([1, 2, 3, 4, 5].map((n) => `IMG_400${n}.jpg`));
});

test('shows a placeholder for photos the browser cannot decode', async ({ page }) => {
  await page.goto('/#mock=photos');
  const photo = page.locator('[data-photo]').last();
  await expect(photo.locator('svg')).toBeVisible();
  await expect(photo.locator('img')).toHaveCount(0);
  await tile(page, 'IMG_4010.HEIF').click();
  await expect(viewer(page)).toContainText('IMG_4010.HEIF');
  await expect(viewer(page).locator('img')).toHaveCount(0);
  await expect(viewer(page).getByRole('button', { name: '存储' })).toBeVisible();
});
