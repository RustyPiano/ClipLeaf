import { expect, test, type Page } from '@playwright/test';
import { expectMotion, record } from './motion';
import { useTauriMock } from './tauri-mock';

const HOME = { x: 124, y: 278, width: 180, height: 180 };

useTauriMock('pocket', () => {
  const w = window as any;
  w.pocketCalls = [];
  return async (cmd: string, args: any) => {
    if (cmd.startsWith('pocket_')) w.pocketCalls.push([cmd, args]);
    if (cmd === 'pocket_state') return w.pocketState;
    if (cmd === 'pocket_picture') {
      const canvas = document.createElement('canvas');
      [canvas.width, canvas.height] = [208, 140];
      const context = canvas.getContext('2d')!;
      context.fillStyle = '#4a7dcf';
      context.fillRect(0, 0, 208, 140);
      return { url: canvas.toDataURL(), width: 208, height: 140, paper: true };
    }
    return null;
  };
});

test.use({ viewport: { width: 428, height: 736 } });

const base = {
  revision: 1,
  visit: 0,
  shown: false,
  intro: false,
  fromLeft: true,
  locale: 'zh-CN',
  area: { x: -400, y: -200, width: 1600, height: 1000 },
  entries: [] as { id: string; kind: string; name: string; text: string | null; photo: boolean }[],
  dragged: [] as string[],
  arrival: null as [number, number] | null,
  source: null as string | null,
  target: 'none',
  notice: null as [string, number] | null,
  phone: null as string | null,
  phoneShown: false,
  send: 'ready',
  progress: 0,
};

const files = (count: number) =>
  Array.from({ length: count }, (_, index) => ({
    id: 'item-' + index,
    kind: 'file',
    name: `旅行照片 ${index + 1}.png`,
    text: null,
    photo: false,
  }));

let state = { ...base };

async function open(page: Page) {
  state = { ...base };
  await page.addInitScript((value) => ((window as any).pocketState = value), state);
  await page.goto('/');
  await expect
    .poll(() => page.evaluate(() => (window as any).pocketCalls.length))
    .toBeGreaterThan(0);
  await update(page, { visit: 1, shown: true });
  await expect(page.locator('.card')).toBeVisible();
  await page.waitForFunction(() => document.getAnimations().length === 0);
}

function update(page: Page, change: Partial<typeof base>) {
  state = { ...state, ...change, revision: state.revision + 1 };
  return page.evaluate((value) => (window as any).emitTestEvent('pocket', value), state);
}

const calls = (page: Page, name: string) =>
  page.evaluate(
    (name) =>
      (window as any).pocketCalls
        .filter(([cmd]: [string]) => cmd === name)
        .map(([, args]: [string, any]) => args),
    name
  );

const actions = async (page: Page) =>
  (await calls(page, 'pocket_action')).map(({ action }: any) => action);

test('Pocket opens, takes items and spreads them out', async ({ page }) => {
  await open(page);
  await expect(page.locator('.card')).toContainText('拖到这里');
  await update(page, { target: 'card' });
  await expect(page.locator('.card')).toContainText('松手放入');

  const drop = await record(page, { card: '.card', item: '[data-entry="item-0"]' }, () =>
    update(page, { target: 'none', entries: files(1), arrival: [280, 420] })
  );
  expectMotion(drop, { card: 'still' });
  await update(page, { entries: files(3), arrival: [150, 300] });
  await expect(page.locator('.title .text:not([inert])')).toHaveText('3 个文件');

  const grow = await record(page, { card: '.card' }, () =>
    page.locator('[data-entry="item-2"] img').click()
  );
  expectMotion(grow, { card: 'smooth' });
  const layouts = await calls(page, 'pocket_layout');
  expect(layouts.at(-1).card).toEqual({ x: 74, y: 278, width: 280, height: 178 });
  await expect(page.locator('.name')).toHaveCount(3);

  await page.locator('[data-entry="item-1"] img').hover();
  await page.locator('.remove[data-entry="item-1"]').click();
  expect((await actions(page)).at(-1)).toEqual({ type: 'remove', ids: ['item-1'] });

  const shrink = await record(page, { card: '.card' }, () =>
    page.locator('.card').click({ position: { x: 140, y: 14 } })
  );
  expectMotion(shrink, { card: 'smooth' });
  expect((await calls(page, 'pocket_layout')).at(-1).card).toEqual(HOME);
});

test('dragging sends the pile, one item or the window', async ({ page }) => {
  await open(page);
  await update(page, { entries: files(2) });
  const drag = async (x: number, y: number) => {
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 12, y + 4);
    await page.mouse.up();
  };
  await drag(214, 356);
  expect((await actions(page)).at(-1)).toEqual({ type: 'drag', ids: ['item-0', 'item-1'] });
  await drag(134, 380);
  expect((await actions(page)).at(-1)).toEqual({ type: 'move' });
  await page.locator('[data-entry="item-1"] img').click();
  await page.waitForTimeout(600);
  const box = (await page.locator('[data-entry="item-0"] img').boundingBox())!;
  await drag(box.x + box.width / 2, box.y + box.height / 2);
  expect((await actions(page)).at(-1)).toEqual({ type: 'drag', ids: ['item-0'] });
});

test('the grid scrolls and stays inside the screen', async ({ page }) => {
  await open(page);
  await update(page, {
    entries: files(14),
    area: { x: 0, y: -400, width: 316, height: 900 },
  });
  await page.locator('[data-entry="item-13"] img').click();
  const layout = (await calls(page, 'pocket_layout')).at(-1).card;
  expect(layout).toEqual({ x: 24, y: 118, width: 280, height: 370 });
  await page.waitForTimeout(600);
  await expect(page.locator('.clip')).toHaveClass(/below/);
  await page.mouse.move(layout.x + 140, layout.y + 200);
  await page.mouse.wheel(0, 2000);
  await expect(page.locator('.clip')).toHaveClass(/above/);
  await expect(page.locator('.clip')).not.toHaveClass(/below/);
});

test('the buttons stay on a screen too short for the grid', async ({ page }) => {
  await open(page);
  await update(page, { entries: files(14), area: { x: 0, y: 100, width: 420, height: 340 } });
  await page.locator('[data-entry="item-13"] img').click();
  const layout = (await calls(page, 'pocket_layout')).at(-1).card;
  expect(layout).toEqual({ x: 74, y: 112, width: 280, height: 370 });
  await page.waitForTimeout(600);
  await page.mouse.move(layout.x + 140, layout.y + 200);
  await page.getByRole('button', { name: '关闭' }).click();
  expect((await actions(page)).at(-1)).toEqual({ type: 'close' });
});

test('phone strip shows the send result', async ({ page }) => {
  await open(page);
  await update(page, { phone: 'iPhone', phoneShown: true });
  const strip = page.locator('.phone');
  await expect(strip).toHaveText('发到 iPhone');
  expect((await calls(page, 'pocket_layout')).at(-1).phone).toEqual({
    x: 124,
    y: 466,
    width: 180,
    height: 56,
  });
  await update(page, { send: 'sending', progress: 40 });
  await expect(strip).toHaveText('正在发送');
  await update(page, { send: 'failed' });
  await expect(strip).toHaveText('没能发出');
  await update(page, { locale: 'en', send: 'done' });
  await expect(strip).toHaveText('Sent');
});

test('the first Pocket says what it is and can be turned off', async ({ page }, info) => {
  await open(page);
  const card = page.locator('.card');
  await expect(card).toContainText('口袋');
  await expect(card).toContainText('拖到这里');
  await update(page, { visit: 2, intro: true });
  await expect(card).toContainText('先放进来，再一起拖走');
  await expect(card).toContainText('右键可选“不再弹出”');
  await page.screenshot({ path: info.outputPath('pocket-intro.png') });
  const fits = () =>
    card.locator('.hint p').evaluateAll((lines) =>
      lines.every((line) => {
        const range = document.createRange();
        range.selectNodeContents(line.querySelector('span') ?? line);
        return range.getBoundingClientRect().width <= 172;
      })
    );
  expect(await fits()).toBe(true);
  await update(page, { locale: 'en' });
  await expect(card).toContainText('Right-click to turn off');
  expect(await fits()).toBe(true);
  await update(page, { locale: 'zh-CN' });
  await card.click({ button: 'right' });
  const off = card.getByRole('button', { name: '不再弹出' });
  await expect(off).toBeVisible();
  await page.screenshot({ path: info.outputPath('pocket-menu.png') });
  await off.click();
  expect((await actions(page)).at(-1)).toEqual({ type: 'disable' });
  await expect(off).toHaveCount(0);
});

test('closing Pocket leaves the sending strip in place with a cancel button', async ({
  page,
}, info) => {
  await open(page);
  await update(page, { phone: 'iPhone', phoneShown: true, entries: files(3) });
  await page.locator('[data-entry="item-2"] img').click();
  await page.waitForTimeout(600);
  const strip = page.locator('.phone');
  const before = await strip.boundingBox();
  await update(page, { send: 'sending', progress: 40 });
  const layouts = (await calls(page, 'pocket_layout')).length;
  await update(page, { shown: false });
  await update(page, { entries: [] });
  await page.waitForTimeout(600);
  await expect(page.locator('.card')).toHaveCSS('opacity', '0');
  expect(await strip.boundingBox()).toEqual(before);
  expect((await calls(page, 'pocket_layout')).length).toBe(layouts);
  await page.screenshot({ path: info.outputPath('pocket-sending-alone.png') });
  await strip.getByRole('button', { name: '取消发送' }).click();
  expect((await actions(page)).at(-1)).toEqual({ type: 'cancel' });
});

test('titles name what the Pocket holds', async ({ page }) => {
  await open(page);
  const title = page.locator('.title .text:not([inert])');
  const text = { id: 'text', kind: 'text', name: '一段话', text: '一段话', photo: false };
  await update(page, { entries: [text] });
  await expect(title).toHaveText('一段话');
  await update(page, { entries: [text, ...files(1)] });
  await expect(title).toHaveText('2 项');
  await update(page, { source: 'iPhone' });
  await expect(title).toHaveText('iPhone 发来 2 项');
  await update(page, {
    entries: files(2).map((entry) => ({ ...entry, photo: true })),
  });
  await expect(title).toHaveText('iPhone 的 2 张照片');
  await update(page, { locale: 'en' });
  await expect(title).toHaveText('2 photos from iPhone');
  await update(page, { notice: ['copied', 1] });
  await expect(title).toHaveText('Copied');
});

test('a press the system interrupts is not a click', async ({ page }) => {
  await open(page);
  await update(page, { entries: files(3) });
  await page.waitForTimeout(600);
  const pile = page.locator('[data-entry="item-2"] img');
  const box = (await pile.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await pile.dispatchEvent('pointercancel', { bubbles: true });
  await page.mouse.up();
  await page.waitForTimeout(600);
  await expect(page.locator('.title')).toHaveAttribute('aria-expanded', 'false');
  await pile.click();
  await expect(page.locator('.title')).toHaveAttribute('aria-expanded', 'true');
});

test('round buttons take clicks just outside their circle', async ({ page }) => {
  await open(page);
  await update(page, { phone: 'iPhone', phoneShown: true, entries: files(3) });
  await page.locator('[data-entry="item-2"] img').click();
  await page.waitForTimeout(600);
  const beside = async (name: string, x: number) => {
    const box = (await page.getByRole('button', { name, exact: true }).first().boundingBox())!;
    await page.mouse.click(x < 0 ? box.x + x : box.x + box.width + x, box.y - 4);
    return (await actions(page)).at(-1).type;
  };
  await page.locator('[data-entry="item-0"] img').hover();
  expect(await beside('移除', 4)).toBe('remove');
  expect(await beside('复制', -4)).toBe('copy');
  expect(await beside('关闭', -4)).toBe('close');
  await update(page, { send: 'sending' });
  expect(await beside('取消发送', -4)).toBe('cancel');
});

test('Pocket holds together with the worst names and dozens of files', async ({ page }, info) => {
  await open(page);
  const phone = '一台名字特别特别长的手机 Nano’s iPhone 17 Pro Max 1TB';
  const long = [
    '第三季度华东区经销商返利核对明细表最终版不要再改了'.repeat(9) + '.xlsx',
    'W'.repeat(250) + '.png',
    '👨‍👩‍👧‍👦'.repeat(20) + '.heic',
    'تقرير المبيعات السنوي النهائي '.repeat(8) + '.pdf',
  ];
  const entries = files(60).map((entry, index) => ({ ...entry, name: long[index] ?? entry.name }));
  const card = page.locator('.card');
  const title = page.locator('.title .text:not([inert])');
  const inside = (outer: string, inner: string) =>
    page.evaluate(
      ([outer, inner]) => {
        const limit = document.querySelector(outer)!.getBoundingClientRect();
        return [...document.querySelectorAll(inner)].every((node) => {
          const range = document.createRange();
          range.selectNodeContents(node);
          const box = range.getBoundingClientRect();
          return box.left >= limit.left && box.right <= limit.right;
        });
      },
      [outer, inner]
    );
  const settled = () => page.waitForTimeout(600);

  await update(page, { phone, phoneShown: true });
  await settled();
  const strip = (await page.locator('.phone').boundingBox())!;
  const icon = (await page.locator('.phone .message svg').boundingBox())!;
  expect(icon.x).toBeGreaterThanOrEqual(strip.x + 8);
  expect(icon.width).toBe(20);
  const label = (await page.locator('.phone .truncate').boundingBox())!;
  expect(label.x + label.width).toBeLessThanOrEqual(strip.x + strip.width - 8);

  for (const entry of entries.slice(0, 4)) {
    await update(page, { entries: [entry] });
    await settled();
    await expect(title).toContainText('…');
    expect(await inside('.title', '.title .text:not([inert])')).toBe(true);
  }
  await update(page, { source: phone, entries: entries.map((e) => ({ ...e, photo: true })) });
  await settled();
  await expect(title).toContainText('60 张照片');
  expect(await inside('.title', '.title .text:not([inert])')).toBe(true);
  await page.screenshot({ path: info.outputPath('pocket-worst-pile.png') });

  await page.locator('[data-entry="item-59"] img').click();
  await settled();
  for (const index of [0, 1, 2, 3]) {
    const name = page.locator('.name').nth(index);
    const width = await name.evaluate((node) => {
      const range = document.createRange();
      range.selectNodeContents(node);
      return range.getBoundingClientRect().width;
    });
    expect(width).toBeLessThanOrEqual(78);
  }
  await page.screenshot({ path: info.outputPath('pocket-worst-grid.png') });
  const box = (await card.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, 20000);
  await settled();
  const last = (await page.locator('[data-entry="item-59"] img').boundingBox())!;
  expect(last.y).toBeGreaterThan(box.y + 40);
  expect(last.y + last.height).toBeLessThan(box.y + box.height - 42);

  for (const locale of ['zh-CN', 'en'])
    for (const notice of ['copied', 'copyFailed', 'receiveFailed', 'missing', 'closesForGood']) {
      await update(page, { locale, notice: [notice, 88] });
      await expect(title).not.toContainText('…');
    }
});
