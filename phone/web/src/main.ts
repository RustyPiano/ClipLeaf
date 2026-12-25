import './app.css';
import { mount } from 'svelte';
import App from './App.svelte';
import { t } from './lib/i18n';

document.documentElement.lang = t.lang;

const scheme = matchMedia('(prefers-color-scheme: dark)');
const applyScheme = () => document.documentElement.classList.toggle('dark', scheme.matches);
applyScheme();
scheme.addEventListener('change', applyScheme);
document.addEventListener('touchstart', () => {}, { passive: true });

mount(App, {
  target: document.getElementById('app')!,
});
