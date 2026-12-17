import { defineConfig } from '@playwright/test'
export default defineConfig({
  testDir: './ui/e2e',
  use: { channel: 'chrome', viewport: { width: 1440, height: 940 }, screenshot: 'only-on-failure' },
  workers: 1,
  timeout: 25000,
  expect: { timeout: 4000 },
})
