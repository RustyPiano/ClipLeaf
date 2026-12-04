import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { fileURLToPath } from 'url';

export default defineConfig({
  root: fileURLToPath(new URL('..', import.meta.url)),
  plugins: [tailwindcss(), svelte()],
  resolve: {
    alias: {
      $lib: fileURLToPath(new URL('../src/lib', import.meta.url)),
    },
  },
  server: {
    port: 4176,
    strictPort: true,
  },
});
