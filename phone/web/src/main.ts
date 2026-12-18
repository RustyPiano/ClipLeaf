import './app.css';
import { mount } from 'svelte';
import App from './App.svelte';
import { t } from './lib/i18n';

document.documentElement.lang = t.lang;

mount(App, {
  target: document.getElementById('app')!,
});
