import { writeFile } from 'node:fs/promises';
import {
  FAVORITE,
  FILM_DURATION,
  JOIN,
  LOGO,
  PASTE,
  PICKS,
  PLAIN,
  QR,
  THEMES,
  TYPING,
} from './src/film';
import { BEAT } from './src/schedule';

const rate = 48000;
const cycle = Math.PI * 2;

export async function filmSound(directory: string) {
  const samples = new Float32Array(FILM_DURATION * rate * 2);
  let seed = 9813;
  function noise() {
    seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
    return seed / 2147483648 - 1;
  }

  function mix(at: number, duration: number, pan: number, sample: (s: number) => number) {
    const start = Math.round(at * rate);
    for (let i = 0; i < duration * rate; i++) {
      const signal = sample(i / rate);
      samples[2 * (start + i)] += signal * Math.sqrt(1 - pan);
      samples[2 * (start + i) + 1] += signal * Math.sqrt(1 + pan);
    }
  }

  function note(at: number, hz: number, level: number, decay: number, pan = 0) {
    mix(at, decay * 7, pan, (s) => {
      const phase = cycle * hz * (s - 0.004 * Math.exp(-s * 90));
      const ring = Math.sin(phase) + 0.18 * Math.sin(phase * 2.01) * Math.exp(-s * 28);
      return level * ring * (1 - Math.exp(-s * 650)) * Math.exp(-s / decay);
    });
  }

  function key(at: number, level = 1, pan = 0) {
    const pitch = 480 + 90 * noise();
    for (const delay of [0, 0.058]) {
      let body = 0;
      mix(at + delay, 0.085, pan, (s) => {
        body += 0.29 * (noise() - body);
        const knock = Math.sin(cycle * pitch * s) + 0.6 * Math.sin(cycle * pitch * 2.65 * s);
        return level * (delay ? 0.03 : 0.084) * (knock * 0.6 + 2.8 * body) * Math.exp(-s * 125);
      });
    }
  }

  function swish(at: number, duration: number, direction: number) {
    let low = 0;
    let high = 0;
    mix(at, duration, direction * 0.24, (s) => {
      const arc = Math.sin((Math.PI * s) / duration) ** 3;
      high += (0.055 + arc * 0.14) * (noise() - high);
      low += 0.028 * (high - low);
      return 0.043 * (high - low) * arc;
    });
  }

  note(0.18, 659.25, 0.135, 0.12, -0.23);
  note(0.29, 987.77, 0.09, 0.17, -0.12);
  for (const t of [
    2.39,
    2.53,
    2.69,
    TYPING.at(-1)!,
    PASTE,
    9.54,
    11.83,
    PLAIN,
    JOIN,
    20.54,
    QR,
    FAVORITE,
  ])
    key(t);
  for (const t of TYPING.slice(0, -1)) key(t, 0.69, noise() * 0.18);
  for (const [index, t] of PICKS.entries()) {
    key(t, 0.84, -0.25);
    note(t, [659.25, 830.61, 987.77][index], 0.115, 0.074, -0.22 + index * 0.16);
  }
  for (const t of [3.05, PASTE + 0.1, 9.56, PLAIN + 0.08, 20.53, QR + 0.04, FAVORITE]) {
    note(t, 329.63, 0.13, 0.055);
    note(t + 0.06, 659.25, 0.076, 0.072, 0.18);
  }
  for (const [index, at] of [
    2.88,
    7.96,
    11.0,
    16.76,
    20.34,
    22.37,
    25.15,
    THEMES - 0.32,
    THEMES + 0.81,
    THEMES + 1.72,
    LOGO - 0.45,
  ].entries()) {
    swish(at, 0.46, index % 2 ? 1 : -1);
  }

  const path = `${directory}/keys.f32`;
  await writeFile(path, samples);
  const cut = 39 * BEAT;
  return {
    inputs: ['-f', 'f32le', '-ar', String(rate), '-ac', '2', '-i', path],
    filter: [
      `[1:a]atrim=start=15.429:duration=${cut},asetpts=PTS-STARTPTS,afade=t=in:d=0.24,afade=t=out:st=${cut - 0.015}:d=0.015[verse]`,
      `[1:a]atrim=start=139.429:duration=${FILM_DURATION - cut},asetpts=PTS-STARTPTS,afade=t=in:d=0.015[coda]`,
      `[verse][coda]concat=n=2:v=0:a=1,afade=t=out:st=${FILM_DURATION - 1.4}:d=1.4,volume=0.66[bed]`,
      '[bed][2:a]amix=inputs=2:normalize=0,loudnorm=I=-16:TP=-1.5:LRA=10,aresample=48000[music]',
    ].join(';'),
  };
}
