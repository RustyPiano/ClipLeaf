import { render } from 'svelte/server';
import App from './App.svelte';
import type { Locale } from './lib/i18n';
import { HTML_LANG, PAGE_PATH, renderHead } from './lib/seo';

export function renderPage(locale: Locale): {
  path: string;
  lang: string;
  head: string;
  body: string;
} {
  const rendered = render(App, { props: { locale } });
  return {
    path: PAGE_PATH[locale],
    lang: HTML_LANG[locale],
    head: `${renderHead(locale)}${rendered.head}`,
    body: rendered.body,
  };
}
