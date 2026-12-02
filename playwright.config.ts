import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: './tests/e2e',
  testMatch: '**/*.e2e.ts',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  // 80 parallel tests share one fake server; a correction round trip that answers in 200ms alone
  // landed at 5.0s and failed the 5s default. Longer waits, still zero retries: real failures fail.
  expect: { timeout: 10_000 },
  reporter: [['list'], ['json']],
  use: { baseURL: 'http://127.0.0.1:4173', trace: 'retain-on-failure', screenshot: 'only-on-failure' },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'], viewport: { width: 1280, height: 900 } } },
    { name: 'phone', use: { ...devices['Desktop Chrome'], viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true } },
  ],
  webServer: {
    command: 'pnpm build && cargo run --locked -p answergraph-api --example trace_fixture',
    url: 'http://127.0.0.1:4173',
    env: { PORT: '4173', EMBER_MODE: 'fake', ALLOW_LIVE_EMBER: '0' },
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
