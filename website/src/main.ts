import { hydrate, mount } from 'svelte';
import './site.css';
import App from './App.svelte';
import type { Locale } from './lib/i18n';

const target = document.getElementById('app');
if (target) {
  const locale: Locale = /^\/en(\/|$)/.test(location.pathname) ? 'en' : 'zh';
  const start = import.meta.env.DEV ? mount : hydrate;
  start(App, { target, props: { locale } });
}
