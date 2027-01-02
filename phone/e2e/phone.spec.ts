import { expect, test, type Page } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { expectMotion, record } from '../../e2e/motion';

type TestWindow = Window & {
  copied: string[];
  shared: string[];
  keyboard(inset: number): void;
  pinch(scale: number): void;
};

const meeting = '周四下午三点改到 402 会议室，投影已经调好了。';

const fixture = (name: string) => fileURLToPath(new URL(`./fixtures/${name}`, import.meta.url));

const emit = (page: Page, type: 'mock:link' | 'mock:receive', detail: string) =>
  page.evaluate(
    ([type, detail]) => window.dispatchEvent(new CustomEvent(type, { detail })),
    [type, detail]
  );

const item = (page: Page, text: string) => page.locator('li').filter({ hasText: text });
const photo = (page: Page, name: string) =>
  page.locator('li').filter({ has: page.getByRole('button', { name, exact: true }) });
const field = (page: Page) => page.getByRole('textbox', { name: '粘贴或输入文字', exact: true });

async function shareFiles(page: Page, accept: boolean) {
  await page.addInitScript((accept) => {
    const shared: string[] = [];
    Object.assign(window, { shared });
    Object.defineProperty(Navigator.prototype, 'canShare', {
      configurable: true,
      value: () => accept,
    });
    Object.defineProperty(Navigator.prototype, 'share', {
      configurable: true,
      value: async (data: { files?: File[] }) => {
        shared.push(...(data.files ?? []).map((file) => file.name));
      },
    });
  }, accept);
}

test('sends text with line breaks and several files', async ({ page }) => {
  await page.goto('/#mock=empty');
  await expect(page.locator('ol')).toBeEmpty();
  await expect(page.getByRole('button', { name: '发送', exact: true })).toHaveCount(0);

  await field(page).click();
  await page.keyboard.insertText('第一行');
  await field(page).press('Enter');
  await page.keyboard.insertText('second line');
  await expect(field(page)).toHaveValue('第一行\nsecond line');
  await expect(page.locator('li')).toHaveCount(0);

  await page.getByRole('button', { name: '发送', exact: true }).click();
  await expect(field(page)).toHaveValue('');
  await expect(field(page)).toBeFocused();
  await expect(page.getByRole('button', { name: '发送', exact: true })).toHaveCount(0);
  await expect(item(page, 'second line')).toContainText('已存到电脑');
  await expect(page.locator('[aria-live="polite"]')).toHaveText('已存到电脑');

  await page
    .locator('input[type="file"]')
    .setInputFiles([fixture('photo.png'), fixture('notes.txt')]);
  await expect(page.locator('li')).toHaveCount(3);
  const sent = photo(page, 'photo.png');
  await expect(sent).toContainText('正在发送');
  await expect(sent).not.toContainText('正在发送');
  await expect(item(page, 'notes.txt')).toContainText('已存到电脑');
  await expect(page.getByText('已存到电脑', { exact: true })).toHaveCount(2);
});

test('copies text from the computer', async ({ page, context }, info) => {
  const chromium = info.project.name.startsWith('chromium');
  if (chromium) await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.addInitScript(() => {
    const copied: string[] = [];
    Object.assign(window, { copied });
    const write = navigator.clipboard.writeText.bind(navigator.clipboard);
    navigator.clipboard.writeText = (text) => {
      copied.push(text);
      return write(text);
    };
  });
  await page.goto('/#mock=connected');
  const card = item(page, meeting);
  await card.getByRole('button', { name: '复制', exact: true }).click();
  await expect(card.getByRole('button', { name: '已复制', exact: true })).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as TestWindow).copied)).toEqual([meeting]);
  if (chromium) {
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(meeting);
  }
  await expect(card.getByRole('button', { name: '复制', exact: true })).toBeVisible({
    timeout: 4000,
  });
});

test('downloads files and saves photos without a share sheet', async ({ page }) => {
  await shareFiles(page, false);
  await page.goto('/#mock=connected');
  const [file] = await Promise.all([
    page.waitForEvent('download'),
    item(page, '报名表.pdf').getByRole('button', { name: '下载', exact: true }).click(),
  ]);
  expect(file.suggestedFilename()).toBe('报名表.pdf');
  const [image] = await Promise.all([
    page.waitForEvent('download'),
    photo(page, 'IMG_2048.jpg').getByRole('button', { name: '存储', exact: true }).click(),
  ]);
  expect(image.suggestedFilename()).toBe('IMG_2048.jpg');
});

test('saves photos through the share sheet when it accepts files', async ({ page }) => {
  await shareFiles(page, true);
  await page.goto('/#mock=connected');
  await photo(page, 'IMG_2048.jpg').getByRole('button', { name: '存储', exact: true }).click();
  await expect
    .poll(() => page.evaluate(() => (window as unknown as TestWindow).shared))
    .toEqual(['IMG_2048.jpg']);
});

test('shows progress until a file from the computer arrives', async ({ page }) => {
  await page.goto('/#mock=connected');
  await emit(page, 'mock:receive', 'file');
  const incoming = page.locator('li').last();
  await expect(incoming).toBeInViewport();
  await expect(incoming).toContainText('正在接收');
  await expect(incoming.getByRole('button')).toHaveCount(0);
  await expect(incoming.getByRole('button', { name: '下载', exact: true })).toBeVisible();
  await expect(incoming).not.toContainText('正在接收');
  await expect(page.locator('[aria-live="polite"]')).toHaveText('收到文件');
});

test('queues text while reconnecting and sends it once connected', async ({ page }) => {
  await page.goto('/#mock=reconnecting');
  await expect(page.getByRole('status')).toHaveText('正在重新连接');
  await field(page).fill('稍后发送');
  await page.getByRole('button', { name: '发送', exact: true }).click();
  await expect(item(page, '稍后发送')).toContainText('等待连接');
  await expect(item(page, '现场照片.zip')).toContainText('已暂停');

  await emit(page, 'mock:link', 'connected');
  await expect(page.getByRole('status')).toHaveText('已连接');
  await expect(item(page, '稍后发送')).toContainText('已存到电脑');
  await expect(item(page, '现场照片.zip')).toContainText('11.8 MB');
});

test('retries a file that failed to send', async ({ page }) => {
  await page.goto('/#mock=connected');
  const sheet = item(page, '预算.xlsx');
  await expect(sheet).toContainText('发送失败');
  await sheet.getByRole('button', { name: '重试' }).click();
  await expect(sheet).toContainText('已存到电脑');
  await expect(sheet.getByRole('button', { name: '重试' })).toHaveCount(0);
});

test('disconnects and explains how to connect again', async ({ page }) => {
  await page.goto('/#mock=empty');
  await page.getByRole('button', { name: '断开' }).click();
  await expect(page.getByRole('heading', { name: '已与 MacBook Pro 断开' })).toBeVisible();
  await expect(page.locator('textarea')).toHaveCount(0);
});

test('keeps shared items and read-only drafts accessible after closing', async ({
  page,
  context,
}, info) => {
  if (info.project.name.startsWith('chromium')) {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  }
  await shareFiles(page, false);
  await page.goto('/#mock=connected');
  await page.getByRole('button', { name: '断开' }).click();
  await expect(page.locator('footer').getByRole('status')).toContainText('已断开');
  await expect(page.locator('header')).not.toContainText('已连接');
  await expect(page.getByRole('button', { name: '重试' })).toHaveCount(0);
  await item(page, meeting).getByRole('button', { name: '复制' }).click();
  await expect(item(page, meeting)).toContainText('已复制');
  for (const [action, name] of [
    ['存储', 'IMG_2048.jpg'],
    ['下载', '报名表.pdf'],
  ]) {
    const [download] = await Promise.all([
      page.waitForEvent('download'),
      page.getByRole('button', { name: action }).click(),
    ]);
    expect(download.suggestedFilename()).toBe(name);
  }

  await page.goto('/#mock=empty');
  await expect(page.getByRole('status')).toHaveText('已连接');
  await field(page).fill('未发送的草稿');
  await emit(page, 'mock:link', 'expired');
  await expect(page.locator('footer').getByRole('status')).toContainText('连接已超时');
  await expect(field(page)).not.toBeEditable();
  await expect(page.getByRole('button', { name: '添加照片或文件' })).toBeDisabled();
  await expect(page.getByRole('button', { name: '发送', exact: true })).toHaveCount(0);
  await field(page).press('Control+Enter');
  await expect(field(page)).toHaveValue('未发送的草稿');
  await expect(page.locator('li')).toHaveCount(0);
});

for (const draft of ['', '未发送的草稿']) {
  test(`closing with ${draft ? 'a draft' : 'shared items'} moves smoothly`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await page.goto('/#mock=connected');
    await expect(page.getByRole('status')).toHaveText('已连接');
    await expect(page.locator('li').last()).toBeInViewport();
    if (draft) await field(page).fill(draft);
    const film = await record(
      page,
      { title: 'header h1', footer: 'footer', last: 'li:last-child' },
      () => emit(page, 'mock:link', 'ended')
    );
    expectMotion(film, { title: 'smooth', footer: 'smooth' });
    expect(film.frames.every(({ last }) => last.content)).toBe(true);
  });
}

test('the first item takes the place of the empty page', async ({ page }) => {
  await page.goto('/#mock=empty');
  const welcome = page.locator('[data-welcome]');
  await expect(welcome).toContainText('内容会出现在这里');
  const film = await record(page, { welcome: '[data-welcome]', first: 'li' }, () =>
    emit(page, 'mock:receive', 'text')
  );
  expectMotion(film, { welcome: 'smooth', first: 'smooth' });
  await expect(welcome).toHaveCount(0);
});

test('connecting keeps the empty page in place', async ({ page }) => {
  await page.goto('/#mock=connecting');
  const film = await record(
    page,
    { choose: '[data-welcome] button', input: 'textarea', title: 'header h1' },
    () => emit(page, 'mock:link', 'connected')
  );
  expectMotion(film, { choose: 'still', input: 'still' });
  expect(film.frames.every(({ title }) => title.content)).toBe(true);
});

test('chooses files from the empty page', async ({ page }) => {
  await page.goto('/#mock=empty');
  const [chooser] = await Promise.all([
    page.waitForEvent('filechooser'),
    page.getByRole('button', { name: '选择照片或文件' }).click(),
  ]);
  await chooser.setFiles(fixture('notes.txt'));
  await expect(item(page, 'notes.txt')).toContainText('已存到电脑');
});

test('the saved label moves to the latest item', async ({ page }) => {
  await page.goto('/#mock=long');
  await expect(page.locator('[data-caption]')).toHaveText('已存到电脑');
  await field(page).fill('再发一条');
  const film = await record(
    page,
    { before: 'li:nth-child(41) article', added: 'li:nth-child(42)', footer: 'footer' },
    () => page.getByRole('button', { name: '发送', exact: true }).click()
  );
  expectMotion(film, { before: 'smooth', added: 'smooth', footer: 'still' });
  await expect(page.locator('[data-caption]')).toHaveCount(1);
  await expect(item(page, '再发一条').locator('[data-caption]')).toHaveText('已存到电脑');
});

test('progress turns into a download button in place', async ({ page }) => {
  await page.goto('/#mock=connected');
  await emit(page, 'mock:receive', 'file');
  const incoming = page.locator('li').last();
  await page.waitForFunction(() =>
    /[4-6]\d%/.test(document.querySelector('li:last-child')!.textContent!)
  );
  const film = await record(
    page,
    { card: 'li:last-child article', button: 'li:last-child [data-slot] button' },
    () => expect(incoming.getByRole('button', { name: '下载' })).toBeVisible()
  );
  expectMotion(film, { card: 'still', button: 'smooth' });
});

test('progress leaves finished items untouched', async ({ page }) => {
  await page.goto('/#mock=photos');
  await expect(page.locator('[data-photo] img')).toHaveCount(11);
  await emit(page, 'mock:receive', 'file');
  await expect(page.locator('li').last()).toContainText('8%');
  await page.evaluate(() => {
    const work: string[] = [];
    Object.assign(window, { work });
    const { fetch } = window;
    window.fetch = (...request) => {
      work.push(`fetch ${request[0]}`);
      return fetch(...request);
    };
    const observer = new MutationObserver((records) => {
      for (const { target } of records) {
        const row = (target instanceof Element ? target : target.parentElement)?.closest('li');
        if (row?.nextElementSibling) work.push(row.textContent!);
      }
    });
    observer.observe(document.querySelector('ol')!, {
      subtree: true,
      childList: true,
      attributes: true,
      characterData: true,
    });
  });
  await expect(page.locator('li').last().getByRole('button', { name: '下载' })).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as { work: string[] }).work)).toEqual([]);
});

test('long text opens on request and copies in full', async ({ page, context }, info) => {
  if (info.project.name.startsWith('chromium')) {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  }
  await page.addInitScript(() => {
    navigator.clipboard.writeText = async (text) => {
      Object.assign(window, { copied: [text] });
    };
  });
  await page.goto('/#mock=long-text');
  const card = page.locator('li').first();
  await expect(card).not.toContainText('400. ');
  await card.getByRole('button', { name: '复制', exact: true }).click();
  const copied = await page.evaluate(() => (window as unknown as TestWindow).copied[0]);
  expect(copied).toContain('\n400. ');
  const top = await card.evaluate((node) => node.getBoundingClientRect().top);
  await card.getByRole('button', { name: '显示全部' }).click();
  await expect(card).toContainText('400. ');
  await expect(card.getByRole('button', { name: '显示全部' })).toHaveCount(0);
  expect(await card.evaluate((node) => node.getBoundingClientRect().top)).toBeCloseTo(top, 0);
});

test('links to the website only after the connection ends', async ({ page }) => {
  const link = page.getByRole('link', { name: 'ClipLeaf：免费的电脑剪贴板工具' });
  await page.goto('/#mock=connected');
  await expect(link).toHaveCount(0);
  await page.getByRole('button', { name: '断开' }).click();
  await expect(link).toHaveAttribute('href', 'https://clipleaf.app/');
  await expect(link).toHaveAttribute('target', '_blank');
  await page.goto('/#mock=closed-used');
  await expect(link).toBeVisible();
});

test('touch targets are at least 44 pixels', async ({ page }) => {
  await page.goto('/#mock=photos');
  await emit(page, 'mock:receive', 'file');
  await expect(page.locator('li').last().getByRole('button', { name: '下载' })).toBeVisible();
  const small = await page.locator('button').evaluateAll((buttons) =>
    buttons.flatMap((button) => {
      const { width, height } = button.getBoundingClientRect();
      const extra = getComputedStyle(button, '::after');
      const grow = (side: 'top' | 'left') =>
        extra.content === 'none' ? 0 : -2 * parseFloat(extra[side]);
      return width + grow('left') < 44 || height + grow('top') < 44
        ? [button.ariaLabel ?? button.textContent]
        : [];
    })
  );
  expect(small).toEqual([]);
});

test('refreshes the page when asked to', async ({ page }) => {
  await page.goto('/#mock=closed-reload');
  await Promise.all([
    page.waitForEvent('load'),
    page.getByRole('button', { name: '刷新' }).click(),
  ]);
  await expect(page.getByRole('heading', { name: '请刷新网页' })).toBeVisible();
});

test('keeps the reading position while new items arrive', async ({ page }) => {
  await page.goto('/#mock=long');
  const items = page.locator('li');
  const scroller = page.locator('div:has(> ol)');
  await expect(items.last()).toBeInViewport();
  const tall = await items.first().evaluate((node) => node.getBoundingClientRect().height);
  expect(tall).toBeGreaterThan(await scroller.evaluate((node) => node.clientHeight));

  await scroller.evaluate((node) => node.scrollTo(0, 0));
  await expect(items.first()).toBeInViewport();
  await emit(page, 'mock:receive', 'text');
  const jump = page.getByRole('button', { name: '查看新内容' });
  await expect(jump).toBeVisible();
  expect(await scroller.evaluate((node) => node.scrollTop)).toBe(0);

  await jump.click();
  await expect(items.last()).toBeInViewport();
  await expect(jump).toHaveCount(0);

  await scroller.evaluate((node) => node.scrollTo(0, 0));
  await field(page).fill('看完了');
  await page.getByRole('button', { name: '发送', exact: true }).click();
  await expect(item(page, '看完了')).toBeInViewport();
});

test('follows new items when already at the bottom', async ({ page }) => {
  await page.goto('/#mock=connected');
  await emit(page, 'mock:receive', 'image');
  const incoming = page.locator('li').last();
  await expect(incoming.getByRole('button', { name: '存储', exact: true })).toBeVisible();
  await expect(incoming).toBeInViewport({ ratio: 0.9 });
  await expect(page.getByRole('button', { name: '查看新内容' })).toHaveCount(0);
});

async function fakeViewport(page: Page) {
  await page.addInitScript(() => {
    const viewport = new EventTarget();
    let inset = 0;
    let scale = 1;
    Object.defineProperties(viewport, {
      width: { get: () => window.innerWidth / scale },
      height: { get: () => (window.innerHeight - inset) / scale },
      offsetTop: { get: () => 0 },
      offsetLeft: { get: () => 0 },
      pageTop: { get: () => 0 },
      pageLeft: { get: () => 0 },
      scale: { get: () => scale },
    });
    Object.defineProperty(window, 'visualViewport', { get: () => viewport });
    Object.assign(window, {
      keyboard(next: number) {
        inset = next;
        viewport.dispatchEvent(new Event('resize'));
      },
      pinch(next: number) {
        scale = next;
        viewport.dispatchEvent(new Event('resize'));
      },
    });
  });
}

test('pinching the page keeps its layout', async ({ page }) => {
  await fakeViewport(page);
  await page.goto('/#mock=connected');
  const box = await page.locator('footer').boundingBox();
  await page.evaluate(async () => {
    (window as unknown as TestWindow).pinch(2);
    await new Promise(requestAnimationFrame);
  });
  expect(await page.locator('footer').boundingBox()).toEqual(box);
});

test('keeps the input bar above the keyboard', async ({ page }) => {
  await fakeViewport(page);
  await page.goto('/#mock=connected');
  await field(page).click();
  await page.evaluate(() => (window as unknown as TestWindow).keyboard(330));
  const limit = await page.evaluate(() => window.innerHeight - 330);
  await expect
    .poll(async () => {
      const box = (await field(page).boundingBox())!;
      return box.y + box.height;
    })
    .toBeLessThanOrEqual(limit);
  const footer = page.locator('footer');
  const bottom = await footer.evaluate((node) => node.getBoundingClientRect().bottom);
  expect(bottom).toBeLessThanOrEqual(limit + 1);
  expect(bottom).toBeGreaterThan(limit - 2);
  await expect(page.locator('li').last()).toBeInViewport();
  await page.waitForFunction(() =>
    document.getAnimations().every((animation) => animation.playState !== 'running')
  );
  const lastBottom = await page
    .locator('li')
    .last()
    .evaluate((node) => node.getBoundingClientRect().bottom);
  expect(lastBottom).toBeLessThanOrEqual(limit);

  await field(page).fill('未发送的草稿');
  await emit(page, 'mock:link', 'ended');
  await expect(page.locator('footer').getByRole('status')).toContainText('已断开');
  await expect(field(page)).toHaveValue('未发送的草稿');
  await expect(page.locator('li').last()).toBeInViewport();
  expect(await footer.evaluate((node) => node.getBoundingClientRect().bottom)).toBeLessThanOrEqual(
    limit + 1
  );
});

test('keeps the input bar visible in a short viewport', async ({ page }) => {
  await page.goto('/#mock=connected');
  const size = page.viewportSize()!;
  await page.setViewportSize({ width: size.width, height: 380 });
  await expect(field(page)).toBeInViewport();
  const box = (await field(page).boundingBox())!;
  expect(box.y + box.height).toBeLessThanOrEqual(380);
  await expect(page.locator('li').last()).toBeInViewport();
});

test('grows the input to about five lines with 16px text', async ({ page }) => {
  await page.goto('/#mock=empty');
  const input = field(page);
  expect(await input.evaluate((node) => getComputedStyle(node).fontSize)).toBe('16px');
  const single = (await input.boundingBox())!.height;
  await input.fill('一\n二');
  const double = (await input.boundingBox())!.height;
  expect(double).toBeGreaterThan(single + 20);
  await input.fill(Array.from({ length: 12 }, (_, index) => `第 ${index + 1} 行`).join('\n'));
  const tall = (await input.boundingBox())!.height;
  expect(tall).toBeGreaterThan(single + 90);
  expect(tall).toBeLessThan(single + 110);
  await page.getByRole('button', { name: '发送', exact: true }).click();
  await expect.poll(async () => (await input.boundingBox())!.height).toBe(single);
});

test('names every control and announces the connection state', async ({ page }) => {
  await page.goto('/#mock=connecting');
  await expect(page.getByRole('status')).toHaveText('正在连接');
  await expect(page.getByRole('heading', { name: 'ClipLeaf' })).toBeVisible();
  await emit(page, 'mock:link', 'connected');
  await expect(page.getByRole('status')).toHaveText('已连接');
  await expect(page.getByRole('heading', { name: 'MacBook Pro' })).toBeVisible();
  await expect(page.getByRole('button', { name: '添加照片或文件', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: '断开' })).toBeVisible();
  for (const button of await page.getByRole('button').all()) {
    expect((await button.getAttribute('aria-label')) ?? (await button.innerText())).not.toBe('');
  }
});

test.describe('English', () => {
  test.use({ locale: 'en-US' });

  test('names the controls in English', async ({ page, context }, info) => {
    if (info.project.name.startsWith('chromium')) {
      await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    }
    await page.goto('/#mock=connected');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(page.getByRole('button', { name: 'Copy', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Download', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'Add photos or files', exact: true })
    ).toBeVisible();
    const input = page.getByRole('textbox', { name: 'Paste or type text', exact: true });
    await expect(input).toHaveAttribute('placeholder', 'Paste or type text');
    await input.fill('Hello');
    await page.getByRole('button', { name: 'Send', exact: true }).click();
    await expect(item(page, 'Hello')).toContainText('Saved to computer');
    await page.getByRole('button', { name: 'Copy', exact: true }).first().click();
    await expect(page.getByRole('button', { name: 'Copied', exact: true })).toBeVisible();
  });

  test('explains unused codes in English', async ({ page }) => {
    await page.goto('/#mock=closed-used');
    await expect(
      page.getByRole('heading', { name: 'This code has already been used' })
    ).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  });
});
