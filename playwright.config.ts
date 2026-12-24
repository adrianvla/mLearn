import { defineConfig } from '@playwright/test';
export default defineConfig({
  testDir: './tests/web',
  timeout: 30_000,
  fullyParallel: false,
  workers: 1,
  // One step never waits as long as a whole journey may take: a missing control fails the test at once.
  use: { baseURL: 'http://127.0.0.1:4173', actionTimeout: 30_000, screenshot: 'only-on-failure', trace: 'retain-on-failure' },
  webServer: { command: 'node tools/serve-web.mjs', url: 'http://127.0.0.1:4173', reuseExistingServer: !process.env.CI },
  projects: [{ name: 'chromium', use: { browserName: 'chromium', viewport: { width: 1080, height: 900 } } }],
});
