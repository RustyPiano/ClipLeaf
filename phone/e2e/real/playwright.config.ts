import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: '**/*.real.ts',
  workers: 1,
  timeout: 360000,
  expect: { timeout: 30000 },
  use: {
    baseURL: 'http://127.0.0.1:4186/ClipLeaf/',
    viewport: { width: 390, height: 844 },
    locale: 'en-US',
    userAgent:
      'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Version/18.0 Mobile/15E148 Safari/604.1',
  },
  projects: [
    { name: 'chromium', use: { browserName: 'chromium' } },
    { name: 'webkit', use: { browserName: 'webkit' } },
  ],
  webServer: {
    command: 'node serve.mjs',
    url: 'http://127.0.0.1:4186/ClipLeaf/',
  },
});
