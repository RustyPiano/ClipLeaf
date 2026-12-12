import { flushSync, mount } from 'svelte';
import Stage from './Stage.svelte';
import Film from './Film.svelte';
import { FILM_ACTIONS } from './film-story';
import { loadSystem } from './system';
import { INTRO } from './schedule';
import { ACTIONS } from './timeline';
import './stage.css';

await loadSystem();
const params = new URLSearchParams(location.search);
const film = params.has('film');
const intro = film ? 0 : INTRO;
const stage = mount(film ? Film : Stage, { target: document.getElementById('stage')! });
stage.setTime(Number(params.get('t') ?? 0) - intro);

Object.assign(window, {
  __promoMeta: {
    actions: film ? FILM_ACTIONS : ACTIONS.map((action) => ({ ...action, t: action.t + INTRO })),
  },
  __setTime(value: number) {
    stage.setTime(value - intro);
    flushSync();
  },
});
