import { expect, test, type Page } from '@playwright/test';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import process from 'node:process';
import type { Snapshot } from '../../web/src/lib/types';
import { samples } from './samples';

type Row = { id: string; hash: string; kind: string; phone: string };

declare global {
  interface Window {
    snapshot: Snapshot;
    receivedHashes: string[];
  }
}

function host(directory: string) {
  const child = spawn(
    process.env.PHONE_HOST!,
    ['--ignored', '--exact', 'phone::tests::phone_test_host', '--nocapture'],
    {
      env: { ...process.env, PHONE_DOWNLOADS: directory },
      stdio: ['pipe', 'pipe', 'inherit'],
    }
  );
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  async function request(command?: string) {
    if (command) child.stdin.write(command + '\n');
    for (;;) {
      const { value, done } = await lines.next();
      if (done) throw new Error('Phone test host exited');
      if (value.startsWith('route ')) console.log(value);
      const start = value.indexOf('host {');
      if (start >= 0) return JSON.parse(value.slice(start + 5));
    }
  }
  return { request, close: () => child.stdin.end() };
}

const sha = (bytes: Uint8Array) => createHash('sha256').update(bytes).digest('hex');

function sessionState(page: Page) {
  return page.evaluate(() => window.snapshot.state);
}

test('one-time QR, bidirectional phone transfers and refresh', async ({ page }, info) => {
  const directory = info.outputPath('downloads');
  await mkdir(directory, { recursive: true });
  const desktop = host(directory);
  try {
    const { url } = await desktop.request();
    expect(url).toMatch(/^https:\/\/clipleaf\.app\/m\/#[-_A-Za-z0-9]+$/);
    const hash = new URL(url).hash;
    const sessionURL = './session.html' + hash;
    const connected = { kind: 'connected', computer: 'Phone Test Computer' };
    await page.goto(sessionURL);
    await expect.poll(() => sessionState(page)).toEqual(connected);
    const other = await page.context().newPage();
    await other.goto(sessionURL);
    await expect.poll(() => sessionState(other)).toMatchObject({ kind: 'closed', reason: 'used' });
    await other.close();

    const [text, image, file] = samples;
    await page.getByLabel('Session.sendFiles').setInputFiles([image, file]);
    await expect
      .poll(async () => (await desktop.request('history')).history.length, { timeout: 135000 })
      .toBe(2);
    await page.goto('./' + hash);
    const input = page.getByPlaceholder(/^(粘贴或输入文字|Paste or type text)$/);
    await input.fill(text.buffer.toString());
    await page.getByRole('button', { name: /^(发送|Send)$/ }).click();
    await expect.poll(async () => (await desktop.request('history')).history.length).toBe(3);
    const rows: Row[] = (await desktop.request('history')).history;
    expect(sha(await readFile(join(directory, file.name)))).toBe(sha(file.buffer));
    for (const [index, sample] of samples.entries()) {
      expect(rows).toContainEqual(
        expect.objectContaining({
          hash: sha(sample.buffer),
          kind: ['text', 'image', 'files'][index],
          phone: 'iPhone',
        })
      );
    }

    await page.addInitScript(() => {
      window.receivedHashes = [];
      const create = URL.createObjectURL.bind(URL);
      URL.createObjectURL = (value) => {
        if (value instanceof Blob) {
          void value
            .arrayBuffer()
            .then((data) => crypto.subtle.digest('SHA-256', data))
            .then((hash) => {
              window.receivedHashes.push(
                Array.from(new Uint8Array(hash), (b) => b.toString(16).padStart(2, '0')).join('')
              );
            });
        }
        return create(value);
      };
    });
    await page.reload();
    await expect(input).toBeEnabled();
    const actions = [/^(复制|Copy)$/, /^(存储|Save)$/, /^(下载|Download)$/];
    for (const [index, sample] of samples.entries()) {
      const id = rows.find((row) => row.hash === sha(sample.buffer))!.id;
      expect((await desktop.request('send ' + id)).sent).toBe(id);
      await expect(page.getByRole('button', { name: actions[index] })).toBeVisible();
      if (sample === text) await expect(page.locator('body')).toContainText(text.buffer.toString());
      else
        await expect
          .poll(() => page.evaluate(() => window.receivedHashes))
          .toContain(sha(sample.buffer));
    }
    await page.goto(sessionURL);
    await expect.poll(() => sessionState(page)).toEqual(connected);
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await desktop.request('disconnect');
    await expect.poll(() => sessionState(page)).toMatchObject({ kind: 'closed', reason: 'ended' });
  } finally {
    desktop.close();
  }
});
