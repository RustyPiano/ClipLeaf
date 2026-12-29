import { expect, test, type Page } from '@playwright/test';
import { record, expectMotion } from './motion';
import { openFavorites, useQuickbarMock } from './quickbar-fixture';

useQuickbarMock();
test.use({ reducedMotion: 'no-preference' });

async function waitForMotion(page: Page) {
  await page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      )
  );
  await page.waitForFunction(
    () =>
      !document
        .getAnimations()
        .some(
          (a) =>
            a.playState !== 'finished' && Number.isFinite(a.effect?.getComputedTiming().endTime)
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
    for (const expanded of [true, false]) {
      const action = expanded ? 'opens' : 'closes';
      test(`${tab} ${action} without moving the pressed title`, async ({ page }) => {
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
          if (!expanded) {
            await page.locator(button).click();
            await expect(page.locator(button)).toHaveAttribute('aria-expanded', 'true');
            await waitForMotion(page);
          }
          await page.locator(button).hover();
          expectMotion(await record(page, { title }, () => page.mouse.down()), { title: 'still' });
          const film = await record(page, { panel, below, title }, () => page.mouse.up(), {
            frameMs: 1000 / 120,
          });
          expectMotion(film, { panel: 'smooth', below: 'smooth', title: 'still' });
          await expect(page.locator(button)).toHaveAttribute('aria-expanded', String(expanded));
          expect(film.frames.at(-1)!.panel.height > 0).toBe(expanded);
          if (expanded) {
            await page.locator(button).click();
            await waitForMotion(page);
          }
        }
      });
    }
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
  await page.getByRole('button', { name: 'Toggle preview' }).click();
  await expect(page.locator('.qb-body')).not.toHaveClass(/resizing/);
  await page.locator('#quickbar-search').focus();
  await waitForMotion(page);
  const clock = await page.evaluateHandle(() => {
    let now = performance.now() + 150;
    performance.now = () => now;
    return { step: () => (now += 30) };
  });
  const slow = await record(page, targets, () => page.keyboard.press('ArrowDown'), { settle: 0 });
  expectMotion(slow, { highlight: 'smooth', first: 'still', second: 'still' });
  for (let i = 2; i <= 4; i++) {
    await clock.evaluate((c) => c.step());
    const fast = await record(page, targets, () => page.keyboard.down('ArrowDown'), { settle: 0 });
    expectMotion(fast, { highlight: 'instant', first: 'still', second: 'still' });
    const selected = page.locator('#clip-item-clip-' + i);
    await expect(selected).toHaveAttribute('data-active', 'true');
    expect(fast.frames.at(-1)!.highlight.y).toBe((await selected.boundingBox())!.y);
  }
  await page.keyboard.up('ArrowDown');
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
    const targets = {
      menu: '#menu-entries',
      header: '.qb-body > main > .qb-header',
      list: '#clipboard-results',
      preview: '.qb-body > aside [data-select-text]',
      star: '.qb-body > aside header .preview-icon-btn svg',
    };
    const opening = await record(page, targets, () =>
      trigger === 'More'
        ? page.locator(footer.more).click()
        : page.locator('#clip-item-clip-0 .clip-hit').click({ button: 'right' })
    );
    const modes = { menu: 'smooth', header: 'smooth', list: 'smooth', star: 'smooth' } as const;
    expectMotion(opening, { ...modes, preview: 'still' });
    const start = opening.frames.findIndex(({ list }) => list.opacity < 1);
    expect(opening.frames[start + 10].menu.opacity).toBeGreaterThan(0.25);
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
    expectMotion(closing, { ...modes, preview: 'still' });
    await expect(page.locator(targets.menu)).toHaveCount(0);
  });
}

test('actions fade the preview in and out when it is hidden', async ({ page }) => {
  await page.getByRole('button', { name: 'Toggle preview' }).click();
  await waitForMotion(page);
  await expect(page.locator('.qb-body > aside')).toHaveCount(0);
  const targets = {
    menu: '#menu-entries',
    preview: '.qb-body > aside',
    button: '[data-actions-menu] .qb-go',
    below: '.qb-body > aside [data-tip].qb-go',
  };
  const opening = await record(page, targets, () => page.keyboard.press('ControlOrMeta+k'));
  expectMotion(opening, { menu: 'smooth', preview: 'smooth', button: 'smooth' });
  const closing = await record(page, targets, () => page.keyboard.press('Escape'));
  expectMotion(closing, { menu: 'smooth', preview: 'smooth', button: 'smooth' });
  for (const { below } of [...opening.frames, ...closing.frames]) expect(below.opacity).toBe(0);
  await expect(page.locator(targets.preview)).toHaveCount(0);
});

test('the main button stays put while actions open and close', async ({ page }) => {
  const button = page.locator('.qb-body > aside [data-tip].qb-go');
  await expect(button).toContainText('Paste');
  const before = (await button.boundingBox())!;
  const label = await button.innerText();
  await page.keyboard.press('ControlOrMeta+k');
  const inMenu = page.locator('[data-actions-menu] .qb-go');
  expect(await inMenu.innerText()).toBe(label);
  expect(await inMenu.boundingBox()).toEqual(before);
  await expect(button).toBeHidden();
  await page.keyboard.press('ArrowDown');
  await expect(inMenu).toContainText('Copy');
  await waitForMotion(page);
  const buttons = {
    list: '.qb-body > aside [data-tip].qb-go',
    menu: '[data-actions-menu] .qb-go',
  };
  const closing = await record(page, buttons, () => page.keyboard.press('Escape'));
  for (const { list, menu } of closing.frames) expect(list.opacity + menu.opacity).toBe(1);

  await page.keyboard.press('ControlOrMeta+k');
  await page.locator('#action-transform').click();
  await expect(page.locator('[data-result]')).toBeVisible();
  await waitForMotion(page);
  const leaving = await record(page, buttons, () => page.keyboard.press('ControlOrMeta+k'));
  for (const { list, menu } of leaving.frames) expect(list.opacity + menu.opacity).toBe(1);
  await expect(inMenu).toBeHidden();
  await expect(button).toBeVisible();
});

test('the copied check appears at once and fades back', async ({ page }) => {
  await page.locator('#clip-item-clip-4').hover();
  const file = page.locator('.qb-body > aside li').first();
  await expect(file).toContainText('report.pdf');
  await file.hover();
  await waitForMotion(page);
  const button = file.locator('.preview-icon-btn').first();
  const film = await record(page, { check: '.qb-body > aside li .lucide-check' }, () =>
    button.click()
  );
  expectMotion(film, { check: 'instant' });
});

test('file buttons in the preview respond to hover instantly', async ({ page }) => {
  await page.locator('#clip-item-clip-4').hover();
  const file = page.locator('.qb-body > aside li').first();
  await expect(file).toContainText('report.pdf');
  await waitForMotion(page);
  const film = await record(page, { copy: '.qb-body > aside li .preview-icon-btn' }, () =>
    file.hover()
  );
  expectMotion(film, { copy: 'instant' });
  expect(film.frames.at(-1)!.copy.opacity).toBeGreaterThan(film.frames[0].copy.opacity);
});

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

test.describe('Motion continuity', () => {
  test('generating another pairing code expands the dialog smoothly', async ({ page }) => {
    await settings(page, 'Devices');
    await page.getByRole('button', { name: 'Add computer' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    await waitForMotion(page);
    await page.evaluate(() =>
      (window as any).emitTestEvent('pairing-finished', { error: 'pairing_rejected' })
    );
    await expect(dialog.getByRole('alert')).toContainText('Pairing failed');
    await expect(dialog.getByText('ABCD 2345 EFGH')).toHaveCount(0);
    await waitForMotion(page);
    const film = await record(page, { card: 'dialog .settings-dialog' }, () =>
      dialog.getByText('Generate new code').click()
    );
    await expect(dialog).toContainText('ABCD 2345 EFGH');
    expectMotion(film, { card: 'smooth' });
  });

  test('reordering a favorite moves its highlight with it', async ({ page }) => {
    await openFavorites(page);
    const film = await record(page, { row: '#clip-item-clip-1', highlight: '.row-indicator' }, () =>
      page.getByRole('combobox').press('Control+Shift+ArrowDown')
    );
    expectMotion(film, { row: 'smooth', highlight: 'smooth' });
    for (const { row, highlight } of film.frames) expect(highlight.y).toBeCloseTo(row.y, 1);
  });

  for (const chinese of [false, true]) {
    test.describe(chinese ? 'Chinese' : 'English', () => {
      test.use({ userAgent: 'Windows NT 10.0' });
      test.beforeEach(async ({ page }) => {
        if (chinese) {
          await page.evaluate(() => {
            const w = window as any;
            w.locale = 'zh-CN';
            w.emitTestEvent('settings-changed');
          });
          await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN');
        }
      });
      test('pinned paste feedback keeps all three buttons in place', async ({ page }) => {
        await page
          .getByRole('button', { name: chinese ? '保持窗口打开' : 'Keep open', exact: true })
          .click();
        await waitForMotion(page);
        const paste = page.locator(footer.paste);
        const film = await record(page, footer, async () => {
          await page.locator('#clip-item-clip-0 .clip-hit').click();
          await expect(paste).toContainText(chinese ? '已粘贴' : 'Pasted');
          await expect(paste).not.toContainText(chinese ? '已粘贴' : 'Pasted');
          await expect(paste).toContainText('PowerPoint');
        });
        expectMotion(film, { more: 'still', copy: 'still', paste: 'still' });
      });

      for (const width of [820, 510]) {
        test('selection actions stay aligned at ' + width, async ({ page }) => {
          if (width === 510) await page.setViewportSize({ width, height: 450 });
          else await page.locator('.qb-header .qb-control:last-child').click();
          await waitForMotion(page);
          await page.locator('#clip-item-clip-0 .clip-glyph').click();
          await expect(page.locator('.selection')).toBeVisible();
          await waitForMotion(page);
          const film = await record(
            page,
            {
              more: '.selection [aria-haspopup=menu]',
              favorite: '.selection .icon',
              remove: '.selection .danger',
            },
            () => page.locator('#clip-item-clip-1 .clip-glyph').click()
          );
          await expect(page.locator('#clip-item-clip-1 .clip-check')).toHaveText('2');
          expectMotion(film, { more: 'still', favorite: 'still', remove: 'still' });
          await expect(page.locator('.selection .sequence')).toBeVisible();
          expect(
            await page.locator('.selection').evaluate((el) => el.scrollWidth <= el.clientWidth)
          ).toBe(true);
        });
      }
    });
  }

  test('deleting one item slides subsequent rows up', async ({ page }) => {
    const film = await record(
      page,
      { second: '#clip-item-clip-1', third: '#clip-item-clip-2' },
      () => page.keyboard.press('ControlOrMeta+Backspace')
    );
    expectMotion(film, { second: 'smooth', third: 'smooth' });
    for (const key of ['second', 'third'])
      expect(film.frames[0][key].y - film.frames.at(-1)![key].y).toBe(film.frames[0][key].height);
  });

  test('consecutive deletes place the new undo toast at its final position', async ({ page }) => {
    await page.evaluate(() => {
      for (const key of ['drag', 'favorite', 'reorder'])
        localStorage.setItem('learned-' + key, '3');
    });
    await page.keyboard.press('ControlOrMeta+Backspace');
    const toast = '.qb-toast-pill';
    await expect(page.locator(toast)).toBeVisible();
    await waitForMotion(page);
    await page.locator(toast).evaluate((el) => el.setAttribute('data-old', ''));
    const film = await record(
      page,
      { old: toast + '[data-old]', toast: toast + ':not([data-old])' },
      () => page.keyboard.press('ControlOrMeta+Backspace')
    );
    expect(film.frames.at(-1)!.toast.y).toBe(film.frames[0].old.y);
    expectMotion(film, { toast: 'smooth', old: 'smooth' });
    for (const { old } of film.frames) if (old.opacity) expect(old.y).toBe(film.frames[0].old.y);
  });

  test('wide preview changes list width and height together', async ({ page }) => {
    const toggle = page.getByRole('button', { name: 'Toggle preview' });
    for (const open of [false, true]) {
      const film = await record(page, { list: '#clipboard-results', pane: '.qb-preview' }, () =>
        toggle.click()
      );
      await expect(toggle).toHaveAttribute('aria-pressed', String(open));
      expectMotion(film, { list: 'smooth', pane: 'smooth' });
      await expect(page.locator('.qb-body')).not.toHaveClass(/resizing/);
      const start = film.frames[0].list;
      const end = film.frames.at(-1)!.list;
      for (const { list } of film.frames) {
        const progress = (list.width - start.width) / (end.width - start.width);
        expect(
          Math.abs(list.height - start.height - progress * (end.height - start.height))
        ).toBeLessThan(1);
      }
    }
  });

  test('narrow preview fades in and out over the list', async ({ page }) => {
    await page.setViewportSize({ width: 510, height: 450 });
    await expect(page.locator('.qb-preview')).toHaveCount(0);
    await waitForMotion(page);
    for (const open of [true, false]) {
      const film = await record(page, { list: 'main', pane: '.qb-preview' }, () =>
        open
          ? page.getByRole('button', { name: 'Toggle preview' }).click()
          : page.keyboard.press('Escape')
      );
      expectMotion(film, { list: 'smooth', pane: 'smooth' });
      expect(film.frames.at(-1)!.pane.opacity).toBe(Number(open));
    }
  });

  test('release notes error expands to its full line height', async ({ page }) => {
    await page.evaluate(() => localStorage.setItem('last-run-version', '2.8.0'));
    await page.reload();
    await page.getByRole('button', { name: 'What’s new' }).click();
    await waitForMotion(page);
    await page.evaluate(() => {
      const api = (window as any).__TAURI_INTERNALS__;
      const invoke = api.invoke;
      api.invoke = (cmd: string, args: unknown) =>
        cmd === 'open_url' ? Promise.reject('Failed to open') : invoke(cmd, args);
    });
    const film = await record(page, { alert: 'dialog [role=alert]' }, () =>
      page.getByRole('button', { name: 'All release notes' }).click()
    );
    await expect(page.getByRole('dialog').getByRole('alert')).toBeVisible();
    expectMotion(film, { alert: 'smooth' });
  });

  test('first tooltip fades in and its neighbor replaces it immediately', async ({ page }) => {
    await page.mouse.move(1, 1);
    const targets = { tip: '.tip' };
    const first = await record(
      page,
      targets,
      () => page.getByRole('button', { name: 'Settings', exact: true }).hover(),
      { settle: 600 }
    );
    expectMotion(first, { tip: 'smooth' });
    const next = await record(page, targets, () =>
      page.getByRole('button', { name: 'Toggle preview' }).hover()
    );
    expectMotion(next, { tip: 'instant' });
    await expect(page.locator('.tip span')).toHaveText('Toggle preview');
  });

  test('search count changes leave Clear in place', async ({ page }) => {
    const input = page.getByRole('combobox');
    await input.fill('m');
    await expect(page.locator('.qb-count')).toHaveText('1 result');
    await waitForMotion(page);
    const film = await record(
      page,
      { clear: '.query button', input: '#quickbar-search' },
      async () => {
        await input.fill('many');
        await expect(page.locator('.qb-count')).toContainText('1000');
      }
    );
    expectMotion(film, { clear: 'still', input: 'still' });
  });

  test('search count fades out under a toast', async ({ page }) => {
    await page.getByRole('combobox').fill('many');
    await expect(page.locator('.qb-count')).toContainText('1000');
    await waitForMotion(page);
    const film = await record(page, { count: '.qb-count' }, () =>
      page.locator('.qb-body > aside header').getByRole('button', { name: 'Delete' }).click()
    );
    expectMotion(film, { count: 'smooth' });
    await expect(page.locator('.qb-count')).toHaveCSS('opacity', '0');
  });

  test('closing the favorite form expands the list without overshoot', async ({ page }) => {
    await openFavorites(page);
    await page.getByRole('button', { name: 'New', exact: true }).click();
    await expect(page.locator('[data-row-editor] textarea')).toBeFocused();
    await waitForMotion(page);
    const film = await record(
      page,
      { list: '#clipboard-results', hint: '.qb-hints' },
      () => page.keyboard.press('Escape'),
      { settle: 800 }
    );
    await expect(page.locator('.new-favorite')).toBeVisible();
    expectMotion(film, { list: 'smooth', hint: 'smooth' });
  });
});
