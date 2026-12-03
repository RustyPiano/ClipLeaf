import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

type Locale = 'zh' | 'en';
type RenderPage = (locale: Locale) => { path: string; lang: string; head: string; body: string };

const websiteRoot = fileURLToPath(new URL('..', import.meta.url));
const distDir = `${websiteRoot}dist`;
const serverEntry = `${websiteRoot}dist-ssr/entry-server.js`;
const { renderPage } = (await import(serverEntry)) as { renderPage: RenderPage };
const template = await readFile(`${distDir}/index.html`, 'utf8');

function replaceOnce(html: string, anchor: string, next: string): string {
  const first = html.indexOf(anchor);
  if (first === -1 || html.indexOf(anchor, first + 1) !== -1) {
    throw new Error(`index.html must contain ${anchor} exactly once`);
  }
  return html.slice(0, first) + next + html.slice(first + anchor.length);
}

for (const locale of ['zh', 'en'] as const) {
  const page = renderPage(locale);
  let html = replaceOnce(template, '<html lang="zh-CN">', `<html lang="${page.lang}">`);
  html = replaceOnce(html, '</head>', `  ${page.head}\n  </head>`);
  html = replaceOnce(html, '<div id="app"></div>', `<div id="app">${page.body}</div>`);
  const outDir = `${distDir}${page.path}`;
  await mkdir(outDir, { recursive: true });
  await writeFile(`${outDir}index.html`, html);
}
