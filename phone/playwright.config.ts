import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: './e2e',
  outputDir: './test-results',
  fullyParallel: true,
  projects: [
    { name: 'webkit-iphone-15', use: { ...devices['iPhone 15'] } },
    { name: 'chromium-pixel-7', use: { ...devices['Pixel 7'] } },
  ],
  use: {
    baseURL: 'http://127.0.0.1:4178',
    locale: 'zh-CN',
    trace: 'retain-on-failure',
  },
  webServer: {
    command: 'bun run phone:dev --host 127.0.0.1 --port 4178',
    cwd: '..',
    url: 'http://127.0.0.1:4178',
    reuseExistingServer: false,
  },
});
