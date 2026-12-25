import { expect, test, type Page } from '@playwright/test';
import { record, expectMotion } from './motion';
import { useQuickbarMock } from './quickbar-fixture';

useQuickbarMock();
test.use({ reducedMotion: 'no-preference' });

async function waitForMotion(page: Page) {
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((a) => Number.isFinite(a.effect?.getComputedTiming().endTime))
        .map((a) => a.finished)
    )
  );
}

test.beforeEach(async ({ page }) => {
  await waitForMotion(page);
});

async function settings(page: Page, tab: string) {
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.locator('.settings-sheet .pane')).toBeVisible();
  if (tab === 'General') return;
  const film = await record(
    page,
    { pane: '.settings-sheet .pane', current: '.settings-shell aside [aria-current=page]' },
    () =>
      page.locator('.settings-shell aside').getByRole('button', { name: tab, exact: true }).click()
  );
  expectMotion(film, { pane: 'instant', current: 'instant' });
  await expect(page.locator('.settings-sheet h2')).toHaveText(tab);
}

test.describe('Settings disclosures', () => {
  test.use({ userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)' });
  for (const tab of ['General', 'Clipboard', 'About']) {
    test(tab + ' opens and closes without moving the pressed title', async ({ page }) => {
      await settings(page, tab);
      const panels = page.locator('.settings-sheet .panel');
      await expect(panels.first()).toBeAttached();
      for (const node of await panels.all()) {
        const id = await node.getAttribute('id');
        const panel = '#' + id;
        const button = 'button[aria-controls="' + id + '"]';
        const title = button + ' span';
        const below = 'div:has(> ' + panel + ') + *';
        await expect(page.locator(below)).toBeVisible();
        for (const expanded of [true, false]) {
          await page.locator(button).hover();
          expectMotion(await record(page, { title }, () => page.mouse.down()), { title: 'still' });
          const film = await record(page, { panel, below, title }, () => page.mouse.up());
          expectMotion(film, { panel: 'smooth', below: 'smooth', title: 'still' });
          await expect(page.locator(button)).toHaveAttribute('aria-expanded', String(expanded));
          expect(film.frames.at(-1)!.panel.height > 0).toBe(expanded);
        }
      }
    });
  }
});

const preview = '.preview-body';
const footer = {
  copy: '.qb-takebar .take .qb-action',
  paste: '.qb-takebar .qb-go',
  more: '.qb-takebar [aria-haspopup=menu]',
};

async function switchRecord(page: Page, index: number, action: () => Promise<unknown>) {
  const film = await record(page, { preview, ...footer }, action);
  await expect(page.locator('#clip-item-clip-' + index)).toHaveAttribute('data-active', 'true');
  expectMotion(film, { copy: 'still', paste: 'still', more: 'still' });
  for (const target of Object.keys(footer)) expect(film.frames[0][target].opacity).toBe(1);
  const before = film.frames[0].preview;
  const after = film.frames.at(-1)!.preview;
  expect(before.content && after.content).toBe(true);
  expect(after.id).not.toBe(before.id);
  return film;
}

function clickRow(page: Page, index: number) {
  return page.locator('#clip-item-clip-' + index).click({ position: { x: 2, y: 28 } });
}

test('text, links and files replace the preview instantly without moving actions', async ({
  page,
}) => {
  for (const [index, input] of [
    [1, 'ArrowDown'],
    [4, 'click'],
    [5, 'ArrowDown'],
    [6, 'ArrowDown'],
    [1, 'click'],
    [0, 'click'],
    [4, 'click'],
  ] as const) {
    const film = await switchRecord(page, index, () =>
      input === 'click' ? clickRow(page, index) : page.keyboard.press(input)
    );
    expectMotion(film, { preview: 'instant' });
  }
});

for (const [from, to, input] of [
  [3, 2, 'ArrowUp'],
  [2, 9, 'click'],
] as const) {
  test(
    input + ' switches from clip ' + from + ' to image ' + to + ' without a blank preview',
    async ({ page }) => {
      await clickRow(page, from);
      await expect(
        page.locator(from === 3 ? '.preview-body pre' : '[data-preview-image="clip-2"] img:visible')
      ).toBeVisible();
      await waitForMotion(page);
      const film = await switchRecord(page, to, () =>
        input === 'click' ? clickRow(page, to) : page.keyboard.press(input)
      );
      await expect(
        page.locator('[data-preview-image="clip-' + to + '"] img:visible')
      ).toBeVisible();
      const bodies = film.frames.map(({ preview }) => preview);
      expect(bodies.filter((body, i) => i && body.id !== bodies[i - 1].id)).toHaveLength(1);
      const { x, y, width, height } = bodies[0];
      for (const body of bodies) expect(body).toMatchObject({ x, y, width, height, opacity: 1 });
      test.fail(
        true,
        'ImagePreview hides the new image until decode completes after the old preview unmounts'
      );
      expectMotion(film, { preview: 'instant' });
    }
  );
}

test('filter results and preview switch instantly', async ({ page }) => {
  const images = await record(page, { selected: '.clip-row[data-active=true]' }, () =>
    page.locator('.qb-filters').getByText('Images').click()
  );
  expectMotion(images, { selected: 'instant' });
  await expect(page.locator('[data-preview-image="clip-2"] img:visible')).toBeVisible();
  for (const [filter, index] of [
    ['Links', 1],
    ['Files', 4],
    ['All', 0],
  ] as const) {
    const film = await record(page, { preview, selected: '.clip-row[data-active=true]' }, () =>
      page.locator('.qb-filters').getByText(filter, { exact: true }).click()
    );
    expectMotion(film, { preview: 'instant', selected: 'instant' });
    await expect(page.locator('#clip-item-clip-' + index)).toHaveAttribute('data-active', 'true');
  }
});

test('the selection glides on a single step and snaps on repeat without moving rows', async ({
  page,
}) => {
  const targets = {
    highlight: '.row-indicator',
    first: '#clip-item-clip-0',
    second: '#clip-item-clip-1',
  };
  await page.waitForTimeout(110);
  const slow = await record(page, targets, () => page.keyboard.press('ArrowDown'));
  expectMotion(slow, { highlight: 'smooth', first: 'still', second: 'still' });
  const fast = await record(page, targets, () =>
    page.locator('#quickbar-search').evaluate(async (input) => {
      for (let i = 0; i < 3; i++) {
        input.dispatchEvent(
          new KeyboardEvent('keydown', {
            key: 'ArrowDown',
            repeat: i > 0,
            bubbles: true,
            cancelable: true,
          })
        );
        await Promise.resolve();
      }
    })
  );
  expectMotion(fast, { highlight: 'instant', first: 'still', second: 'still' });
  await expect(page.locator('#clip-item-clip-4')).toHaveAttribute('data-active', 'true');
  expect(fast.frames.at(-1)!.highlight.y).toBe(
    (await page.locator('#clip-item-clip-4').boundingBox())!.y
  );
});

test('scrolling down never moves the list back up', async ({ page }) => {
  const film = await record(page, { row: '#clip-item-clip-6' }, async () => {
    for (let i = 0; i < 12; i++) await page.keyboard.press('ArrowDown');
  });
  const positions = film.frames.map((f) => f.row.y);
  expect(film.frames.every(({ row }) => row.id === film.frames[0].row.id && row.id !== 0)).toBe(
    true
  );
  expect(positions.at(-1)).toBeLessThan(positions[0]);
  expect(positions).toEqual([...positions].sort((a, b) => b - a));
});

for (const trigger of ['More', 'Right click']) {
  test(trigger + ' opens and closes actions and switches submenus', async ({ page }) => {
    const targets = { menu: '[data-actions-menu]', list: '#clipboard-results' };
    const opening = await record(page, targets, () =>
      trigger === 'More'
        ? page.locator(footer.more).click()
        : page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' })
    );
    expectMotion(opening, { menu: 'smooth', list: 'smooth' });
    const cursor = { highlight: '#menu-entries .indicator' };
    const move = await record(page, cursor, () => page.keyboard.press('ArrowDown'));
    expectMotion(move, { highlight: 'smooth' });
    const submenu = { items: '#menu-entries', first: '#menu-entries > button:first-of-type' };
    const enter = await record(page, submenu, () => page.locator('#action-transform').click());
    expectMotion(enter, { items: 'still', first: 'instant' });
    await expect(page.locator('#action-upper')).toBeVisible();
    const back = await record(page, submenu, () => page.keyboard.press('ArrowLeft'));
    expectMotion(back, { items: 'still', first: 'instant' });
    await expect(page.locator('#action-transform')).toBeVisible();
    const closing = await record(page, targets, () => page.keyboard.press('Escape'));
    expectMotion(closing, { menu: 'smooth', list: 'smooth' });
    await expect(page.locator(targets.menu)).toHaveCount(0);
  });
}

test('device menu opens and closes smoothly', async ({ page }) => {
  await page.evaluate(() => {
    const w = window as any;
    Object.assign(w.syncStatus, {
      devices: [w.peer],
      receiveToClipboard: true,
      syncFavorites: false,
    });
    w.emitTestEvent('sync-status', structuredClone(w.syncStatus));
  });
  await settings(page, 'Devices');
  const menu = '.settings-sheet [role=menu]';
  const open = await record(page, { menu }, () =>
    page.getByRole('button', { name: 'Manage Office PC' }).click()
  );
  expectMotion(open, { menu: 'smooth' });
  await expect(page.locator(menu)).toBeVisible();
  expectMotion(await record(page, { menu }, () => page.keyboard.press('Escape')), {
    menu: 'smooth',
  });
  await expect(page.locator(menu)).toHaveCount(0);
});

test('phone and pairing dialogs open and close smoothly', async ({ page }) => {
  const card = 'dialog .settings-dialog';
  await page.keyboard.press('ControlOrMeta+k');
  await waitForMotion(page);
  const phone = await record(page, { card }, () => page.locator('#action-sendToPhone').click());
  expectMotion(phone, { card: 'smooth' });
  await expect(page.getByRole('dialog', { name: 'Connect phone' })).toBeVisible();
  expectMotion(await record(page, { card }, () => page.keyboard.press('Escape')), {
    card: 'smooth',
  });
  await expect(page.locator(card)).toHaveCount(0);
  await settings(page, 'Devices');
  const pairing = await record(page, { card }, () =>
    page.getByRole('button', { name: 'Add computer' }).click()
  );
  expectMotion(pairing, { card: 'smooth' });
  await expect(page.locator(card)).toBeVisible();
  expectMotion(await record(page, { card }, () => page.keyboard.press('Escape')), {
    card: 'smooth',
  });
  await expect(page.locator(card)).toHaveCount(0);
});

test('reset dialog opens and closes smoothly', async ({ page }) => {
  await settings(page, 'General');
  const card = 'dialog .settings-dialog';
  const open = await record(page, { card }, () =>
    page.getByRole('button', { name: 'Reset', exact: true }).click()
  );
  expectMotion(open, { card: 'smooth' });
  await expect(page.locator(card)).toBeVisible();
  expectMotion(await record(page, { card }, () => page.keyboard.press('Escape')), {
    card: 'smooth',
  });
  await expect(page.locator(card)).toHaveCount(0);
});
