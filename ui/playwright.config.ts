import { defineConfig, devices } from '@playwright/test';

// E2E интерфейса в обычном браузере: вне Tauri приложение работает на мок-данных (src/mock.ts).
// Сервер — `vite preview` поверх свежей сборки. Браузер — стандартный Chromium Playwright
// (`npx playwright install chromium`); свой Chrome/Chromium — через PW_CHROMIUM_PATH.
const PORT = Number(process.env.PW_PORT ?? 4199);
const executablePath = process.env.PW_CHROMIUM_PATH || undefined;
const launchOptions = { executablePath, args: executablePath ? ['--no-sandbox'] : [] };

export default defineConfig({
  testDir: './e2e',
  timeout: 30_000,
  expect: { timeout: 5_000 },
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: `http://localhost:${PORT}/`,
    locale: 'ru-RU',
    timezoneId: 'Europe/Moscow',
    trace: 'retain-on-failure',
  },
  projects: [
    {
      name: 'chromium',
      testIgnore: ['**/screenshots.spec.ts'],
      use: { ...devices['Desktop Chrome'], launchOptions },
    },
    {
      // Скриншоты для README (`npm run screenshots`) — не входят в обычный прогон.
      name: 'screenshots',
      testMatch: ['**/screenshots.spec.ts'],
      use: { ...devices['Desktop Chrome'], launchOptions },
    },
  ],
  webServer: {
    command: `npx vite build --logLevel warn && npx vite preview --port ${PORT} --strictPort`,
    url: `http://localhost:${PORT}/`,
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
