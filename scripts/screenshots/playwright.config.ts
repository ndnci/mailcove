import { defineConfig } from '@playwright/test'

// Screenshots of the README and the documentation (screens.spec.ts). Run by capture.sh against a
// Mailcove started in demo mode; never used as a test suite.
export default defineConfig({
  testDir: '.',
  testMatch: 'screens.spec.ts',
  workers: 1,
  retries: 0,
  timeout: 300_000,
  expect: { timeout: 20_000 },
  reporter: 'list',
  outputDir: process.env.PLAYWRIGHT_OUTPUT_DIR ?? 'test-results',
  use: { browserName: 'chromium', trace: 'retain-on-failure' },
})
