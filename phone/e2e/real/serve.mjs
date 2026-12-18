import { access } from 'node:fs/promises';
import { build, preview } from 'vite';

const config = { configFile: false, base: '/ClipLeaf/', publicDir: '../../dist' };
await access('../../dist/index.html');
await build({ ...config, build: { rolldownOptions: { input: 'session.html' } } });
await preview({ ...config, preview: { host: '127.0.0.1', port: 4186, strictPort: true } });
