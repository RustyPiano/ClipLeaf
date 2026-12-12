import { chromium, type Browser, type Frame, type Page } from '@playwright/test';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { parseArgs } from 'node:util';
import { createServer } from 'vite';
import { DEVICE_SCALE, DOCK_BUNDLES, FORMATS, FORMAT_IDS, type FormatId } from './src/layout';
import { DURATION as DEMO_DURATION, FPS, LOOPS, LOOP_CROSSFADE, MUSIC } from './src/schedule';
import { FILM_DURATION } from './src/film';
import { filmSound } from './sound';
import { APP_BUNDLES, LANGS, NOW, STORIES, type Lang } from './src/story';
import { SYMBOLS } from './src/system';
import type { Action } from './src/timeline';

const DRAFT_FPS = 30;
const DRAFT_SCALE = 0.5;
const CHUNK_FRAMES = 300;

const { values } = parseArgs({
  options: {
    lang: { type: 'string' },
    format: { type: 'string' },
    film: { type: 'boolean', default: false },
    stills: { type: 'string' },
    loops: { type: 'boolean', default: false },
    draft: { type: 'boolean', default: false },
    jobs: { type: 'string', default: '12' },
  },
});

function pickList<T extends string>(raw: string, allowed: T[], name: string): T[] {
  return raw.split(',').map((value) => {
    if (!allowed.includes(value as T)) throw new Error(`Unknown ${name}: ${value}`);
    return value as T;
  });
}

const OUT_DIR = 'promo/out';
if (values.film && values.loops) {
  throw new Error('--loops uses the full-length demos');
}
const DURATION = values.film ? FILM_DURATION : DEMO_DURATION;
const langs = pickList(values.lang ?? (values.film ? 'zh' : LANGS.join(',')), LANGS, 'lang');
const formats = pickList(
  values.format ?? (values.film ? '16x9' : FORMAT_IDS.join(',')),
  FORMAT_IDS,
  'format'
);
const stillTimes = values.stills?.split(',').map(Number) ?? [];
const fps = values.draft ? DRAFT_FPS : FPS;
const SEGMENT_DIR = `${OUT_DIR}/${values.film ? 'film-' : ''}segments`;

const masterPath = (lang: Lang, format: FormatId, draft = false) =>
  `${OUT_DIR}/clipleaf-${values.film ? 'film-' : ''}${lang}-${format}${draft ? '-draft' : ''}.mp4`;

function run(command: string[]): void {
  const result = Bun.spawnSync(command, { stderr: 'pipe' });
  if (result.exitCode !== 0) throw new Error(`${command[0]} failed: ${result.stderr.toString()}`);
}

if (values.loops) {
  await cutLoops();
} else {
  await renderMasters();
}

async function renderMasters(): Promise<void> {
  const systemDir = `${OUT_DIR}/system`;
  const wallpaper = '/System/Library/Desktop Pictures/Sonoma.heic';
  await mkdir(systemDir, { recursive: true });
  const requestPath = `${systemDir}/request.json`;
  await writeFile(
    requestPath,
    JSON.stringify({
      apps: [...new Set([...DOCK_BUNDLES, ...Object.values(APP_BUNDLES)])],
      symbols: SYMBOLS,
    })
  );
  run(['swift', 'promo/system-assets.swift', systemDir, requestPath]);
  run([
    'sips',
    '-s',
    'format',
    'jpeg',
    '-Z',
    '3024',
    wallpaper,
    '--out',
    `${systemDir}/wallpaper.jpg`,
  ]);

  const server = await createServer({
    configFile: 'promo/vite.config.ts',
    logLevel: 'warn',
    server: { ws: false },
  });
  await server.listen();
  const baseUrl = `http://localhost:${server.config.server.port}`;
  const variants = langs.flatMap((lang) => formats.map((format) => ({ lang, format })));
  const totalFrames = Math.round(DURATION * fps);
  const jobs: Job[] = variants.flatMap((variant) => {
    if (stillTimes.length) {
      return [
        { ...variant, frames: stillTimes.map((time) => Math.round(time * fps)), segment: null },
      ];
    }
    const count = Math.ceil(totalFrames / CHUNK_FRAMES);
    return Array.from({ length: count }, (_, index) => {
      const first = index * CHUNK_FRAMES;
      const last = Math.min(totalFrames, first + CHUNK_FRAMES);
      return {
        ...variant,
        frames: Array.from({ length: last - first }, (_, offset) => first + offset),
        segment: `${SEGMENT_DIR}/${variant.lang}-${variant.format}-${String(index).padStart(3, '0')}.mp4`,
      };
    });
  });
  if (!stillTimes.length) {
    await rm(SEGMENT_DIR, { recursive: true, force: true });
    await mkdir(SEGMENT_DIR, { recursive: true });
  }

  const started = performance.now();
  let done = 0;
  const queue = [...jobs];
  const browsers = await Promise.all(
    Array.from({ length: Math.min(Number(values.jobs), queue.length) }, () => chromium.launch())
  );
  try {
    await Promise.all(
      browsers.map(async (browser) => {
        for (let job = queue.shift(); job; job = queue.shift()) {
          await renderJob(browser, baseUrl, job);
          done++;
          if (job.segment) console.log(`${done}/${jobs.length} ${job.segment}`);
        }
      })
    );
  } finally {
    await Promise.all(browsers.map((browser) => browser.close()));
    await server.close();
  }

  if (!stillTimes.length) {
    const sound = values.film
      ? await filmSound(SEGMENT_DIR)
      : { inputs: [], filter: musicFilter() };
    for (const variant of variants) {
      const segments = jobs
        .filter((job) => job.lang === variant.lang && job.format === variant.format)
        .map((job) => `file '${job.segment!.split('/').pop()}'`);
      const listPath = `${SEGMENT_DIR}/${variant.lang}-${variant.format}.txt`;
      await writeFile(listPath, segments.join('\n'));
      const output = masterPath(variant.lang, variant.format, values.draft!);
      run([
        'ffmpeg',
        '-y',
        '-loglevel',
        'error',
        '-f',
        'concat',
        '-safe',
        '0',
        '-i',
        listPath,
        '-i',
        MUSIC.path,
        ...sound.inputs,
        '-filter_complex',
        sound.filter,
        '-map',
        '0:v',
        '-map',
        '[music]',
        '-c:v',
        'copy',
        '-c:a',
        'aac',
        '-b:a',
        '256k',
        '-t',
        String(DURATION),
        '-movflags',
        '+faststart',
        output,
      ]);
      console.log(output);
    }
    await rm(SEGMENT_DIR, { recursive: true, force: true });
  }
  console.log(`${((performance.now() - started) / 1000).toFixed(1)}s`);
}

interface Job {
  lang: Lang;
  format: FormatId;
  frames: number[];
  segment: string | null;
}

async function renderJob(browser: Browser, baseUrl: string, job: Job): Promise<void> {
  const format = FORMATS[job.format];
  const label = `${values.film ? 'film-' : ''}${job.lang}-${job.format}`;
  const context = await browser.newContext({
    viewport: { width: format.width, height: format.height },
    deviceScaleFactor: DEVICE_SCALE,
    colorScheme: 'light',
    locale: STORIES[job.lang].locale === 'en' ? 'en-US' : 'zh-CN',
    timezoneId: 'Asia/Shanghai',
  });
  const page = await context.newPage();
  const pageErrors: string[] = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  await page.clock.install({ time: NOW });
  await page.goto(
    `${baseUrl}/promo/index.html?lang=${job.lang}&format=${job.format}${values.film ? '&film' : ''}`
  );

  const quickbar = await waitForQuickbar(page);
  const cdp = await context.newCDPSession(page);
  const actions = await page.evaluate(
    () => (window as unknown as { __promoMeta: { actions: Action[] } }).__promoMeta.actions
  );
  await page.evaluate(() => {
    const starts = new WeakMap<Animation, number>();
    const iframe = document.getElementById('quickbar') as HTMLIFrameElement;
    Object.assign(window, {
      __syncAnimations(now: number) {
        for (const doc of [document, iframe.contentDocument!]) {
          for (const animation of doc.getAnimations()) {
            let start = starts.get(animation);
            if (start === undefined) {
              start = now;
              starts.set(animation, now);
              animation.pause();
            }
            const end = animation.effect?.getComputedTiming().endTime ?? 0;
            const elapsed = now - start;
            if (Number(end) !== Infinity && elapsed >= Number(end)) animation.finish();
            else animation.currentTime = elapsed;
          }
        }
      },
    });
  });

  const clip = {
    x: 0,
    y: 0,
    width: format.width,
    height: format.height,
    scale: values.draft ? DRAFT_SCALE : DEVICE_SCALE,
  };
  const capture = async () =>
    Buffer.from(
      (await cdp.send('Page.captureScreenshot', { format: 'png', optimizeForSpeed: true, clip }))
        .data,
      'base64'
    );
  const encoder = job.segment
    ? Bun.spawn(
        [
          'ffmpeg',
          '-y',
          '-loglevel',
          'error',
          '-f',
          'image2pipe',
          '-framerate',
          String(fps),
          '-c:v',
          'png',
          '-i',
          '-',
          '-c:v',
          'libx264',
          '-preset',
          values.draft ? 'veryfast' : 'slow',
          '-crf',
          values.draft ? '23' : '16',
          '-threads',
          '2',
          '-pix_fmt',
          'yuv420p',
          job.segment,
        ],
        { stdin: 'pipe', stderr: 'inherit' }
      )
    : null;

  const perform = async (action: Action): Promise<void> => {
    switch (action.kind) {
      case 'cue':
        return;
      case 'push':
        await quickbar.evaluate((name) => {
          (window as unknown as { __promo: { push: (name: string) => void } }).__promo.push(name);
        }, action.clip);
        return;
      case 'open':
        await quickbar.evaluate(() => {
          const w = window as unknown as { __promo: { emit: (event: string) => void } };
          w.__promo.emit('quickbar-opened');
          document.getElementById('quickbar-search')!.focus();
        });
        return;
      case 'hide':
        await quickbar.evaluate(() => {
          const w = window as unknown as { __promo: { emit: (event: string) => void } };
          w.__promo.emit('quickbar-hidden');
        });
        return;
      case 'press':
        await page.keyboard.press(action.key);
        return;
      case 'compose':
        await cdp.send('Input.imeSetComposition', {
          text: action.text,
          selectionStart: action.text.length,
          selectionEnd: action.text.length,
        });
        return;
      case 'commit':
        await cdp.send('Input.insertText', { text: action.text });
        return;
      case 'click':
        await quickbar.evaluate(
          ([selector, text]) => {
            const button = [...document.querySelectorAll<HTMLElement>(selector)].find((element) =>
              element.textContent?.includes(text)
            );
            if (!button) throw new Error(`${selector} "${text}" not found`);
            button.click();
          },
          [action.selector ?? 'button', action.text] as const
        );
        return;
    }
  };

  const wanted = new Set(job.frames);
  const firstFrame = Math.min(...job.frames);
  const lastFrame = Math.max(...job.frames);
  const pending = [...actions];
  let elapsedMs = 0;
  for (let index = 0; index <= lastFrame; index++) {
    const time = index / fps;
    const targetMs = Math.round(time * 1000);
    if (targetMs > elapsedMs) await page.clock.runFor(targetMs - elapsedMs);
    elapsedMs = targetMs;
    while (pending.length && pending[0].t <= time) await perform(pending.shift()!);
    await page.evaluate((value) => {
      const w = window as unknown as {
        __setTime: (value: number) => void;
        __syncAnimations: (now: number) => void;
      };
      w.__setTime(value);
      w.__syncAnimations(value * 1000);
    }, time);
    if (index === firstFrame) await capture();
    if (!wanted.has(index)) continue;
    const frame = await capture();
    if (encoder) {
      await encoder.stdin.write(frame);
    } else {
      const path = `${OUT_DIR}/still-${label}-${time.toFixed(2)}.png`;
      await writeFile(path, frame);
      console.log(path);
    }
  }

  if (encoder) {
    await encoder.stdin.end();
    if ((await encoder.exited) !== 0) throw new Error(`ffmpeg failed for ${job.segment}`);
  }
  await context.close();
  if (pageErrors.length) throw new Error(`${label}: ${pageErrors.join('\n')}`);
}

async function waitForQuickbar(target: Page): Promise<Frame> {
  for (let attempt = 0; attempt < 200; attempt++) {
    const frame = target
      .frames()
      .find((entry) => entry.url().includes('quickbar.html') && !entry.url().includes('theme='));
    if (frame && (await frame.locator('[role="row"]').count()) > 0) return frame;
    await target.clock.runFor(50);
  }
  throw new Error('QuickBar did not render');
}

function musicFilter(): string {
  const edge = 0.012;
  const firstLength = MUSIC.jump.at - MUSIC.start;
  const secondLength = DURATION - firstLength;
  return [
    `[1:a]atrim=start=${MUSIC.start}:end=${MUSIC.jump.at},asetpts=PTS-STARTPTS,afade=t=out:st=${(firstLength - edge).toFixed(3)}:d=${edge}[first]`,
    `[1:a]atrim=start=${MUSIC.jump.to}:duration=${secondLength.toFixed(3)},asetpts=PTS-STARTPTS,afade=t=in:d=${edge}[second]`,
    `[first][second]concat=n=2:v=0:a=1,afade=t=in:d=${MUSIC.fadeIn},afade=t=out:st=${(DURATION - MUSIC.fadeOut).toFixed(3)}:d=${MUSIC.fadeOut},loudnorm=I=${MUSIC.loudness}:TP=-1.5:LRA=11,aresample=48000[music]`,
  ].join(';');
}

async function cutLoops(): Promise<void> {
  const loopDir = `${OUT_DIR}/loops`;
  await mkdir(loopDir, { recursive: true });
  for (const lang of langs) {
    const master = masterPath(lang, '16x9');
    if (!(await Bun.file(master).exists())) throw new Error(`Render ${master} first`);
    for (const loop of LOOPS) {
      const length = loop.end - loop.start;
      const fade = LOOP_CROSSFADE;
      const base = `${loopDir}/clipleaf-${lang}-${loop.name}`;
      run([
        'ffmpeg',
        '-y',
        '-loglevel',
        'error',
        '-ss',
        String(loop.start),
        '-t',
        String(length),
        '-i',
        master,
        '-filter_complex',
        [
          '[0:v]split[a][b]',
          `[a]trim=start=${fade},setpts=PTS-STARTPTS[body]`,
          `[b]trim=end=${fade},setpts=PTS-STARTPTS[head]`,
          `[body][head]xfade=transition=fade:duration=${fade}:offset=${(length - 2 * fade).toFixed(3)},format=yuv420p[v]`,
        ].join(';'),
        '-map',
        '[v]',
        '-c:v',
        'libx264',
        '-preset',
        'slow',
        '-crf',
        '18',
        '-movflags',
        '+faststart',
        `${base}.mp4`,
      ]);
      run([
        'ffmpeg',
        '-y',
        '-loglevel',
        'error',
        '-i',
        `${base}.mp4`,
        '-vf',
        'fps=15,scale=960:-1:flags=lanczos,split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=4',
        `${base}.gif`,
      ]);
      console.log(`${base}.mp4`, `${base}.gif`);
    }
  }
}
