import { flushSync, mount } from 'svelte';
import Stage from './Stage.svelte';
import { loadSystem } from './system';
import { INTRO } from './schedule';
import { ACTIONS } from './timeline';
import './stage.css';

await loadSystem();
const stage = mount(Stage, { target: document.getElementById('stage')! });
const startTime = Number(new URLSearchParams(location.search).get('t') ?? 0);
stage.setTime(startTime - INTRO);

Object.assign(window, {
  __promoMeta: { actions: ACTIONS.map((action) => ({ ...action, t: action.t + INTRO })) },
  __setTime(value: number) {
    stage.setTime(value - INTRO);
    flushSync();
  },
});
