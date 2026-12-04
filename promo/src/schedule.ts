export const FPS = 60;
export const INTRO = 3.2;
export const DURATION = INTRO + 48.3;
export const BEAT = 60 / 105;

export const MUSIC = {
  path: 'promo/assets/music.m4a',
  start: 15.011,
  jump: { at: 59.997, to: 147.428 },
  fadeIn: 0.4,
  fadeOut: 1.5,
  loudness: -16,
};

export const LOOP_CROSSFADE = 0.5;

export const LOOPS = [
  { name: 'plain-paste', start: INTRO - 0.9, end: INTRO + 8.0 },
  { name: 'join-lines', start: INTRO + 8.0, end: INTRO + 19.3 },
  { name: 'search', start: INTRO + 19.3, end: INTRO + 27.5 },
  { name: 'favorites', start: INTRO + 27.5, end: INTRO + 35.7 },
  { name: 'menu-bar', start: INTRO + 35.7, end: INTRO + 39.5 },
];
