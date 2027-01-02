import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import { env } from 'node:process';

const local = (path: string) => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig(({ mode }) => ({
  root: local('./web'),
  base: './',
  plugins: [
    tailwindcss(),
    svelte({ configFile: false }),
    {
      name: 'phone-license',
      apply: (config, { command }) => command === 'build' && config.build?.write !== false,
      generateBundle() {
        const revision = env.GITHUB_SHA;
        const repo = 'https://github.com/RustyPiano/ClipLeaf';
        const source = revision ? `${repo}/tree/${revision}` : repo;
        const notice = readFileSync(local('../NOTICE'), 'utf8');
        const license = readFileSync(local('../LICENSE'), 'utf8');
        const thirdParty = readFileSync(local('./web/src/pkg/third-party.txt'), 'utf8');
        this.emitFile({
          type: 'asset',
          fileName: 'license.txt',
          source: `Source code / 对应源码\n${source}\n\n${notice}\n${license}\n\nThird-party licenses / 第三方许可\n\n${thirdParty}`,
        });
      },
    },
  ],
  resolve: {
    alias: {
      $lib: local('../src/lib'),
      $session: local(
        mode === 'mock' ? './web/src/lib/mock-session.ts' : './web/src/lib/session.ts'
      ),
    },
  },
  clearScreen: false,
  server: {
    preTransformRequests: mode !== 'mock',
    port: 4177,
    strictPort: true,
  },
  build: {
    outDir: local('./dist'),
    emptyOutDir: true,
    target: ['es2021', 'chrome111', 'safari16.4'],
  },
}));
