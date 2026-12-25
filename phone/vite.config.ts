import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { fileURLToPath } from 'node:url';

const local = (path: string) => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig(({ mode }) => ({
  root: local('./web'),
  base: './',
  plugins: [tailwindcss(), svelte({ configFile: false })],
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
