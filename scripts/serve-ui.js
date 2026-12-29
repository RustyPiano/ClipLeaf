import { build, preview } from 'vite';

const outDir = 'node_modules/.cache/clipleaf-e2e';
await build({
  build: {
    outDir,
    rolldownOptions: {
      input: {
        main: 'index.html',
        clipboard: 'src/lib/stores/clipboard.svelte.ts',
        split: 'src/lib/split/model.ts',
      },
      preserveEntrySignatures: 'strict',
      output: { entryFileNames: '[name].js' },
    },
  },
});
await preview({ build: { outDir }, preview: { host: '127.0.0.1', port: 4175, strictPort: true } });
