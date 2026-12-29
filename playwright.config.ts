import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  projects: [
    { name: 'chromium', use: { browserName: 'chromium' } },
    { name: 'webkit', use: { browserName: 'webkit' } },
  ],
  use: {
    baseURL: 'http://127.0.0.1:4175',
    viewport: { width: 820, height: 600 },
    locale: 'en-US',
    trace: 'retain-on-failure',
  },
  webServer: {
    command: 'bun scripts/serve-ui.js',
    url: 'http://127.0.0.1:4175',
    reuseExistingServer: false,
  },
});
