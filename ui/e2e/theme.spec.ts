import { test, expect } from './fixtures';
import type { Page } from '@playwright/test';

// Тема главного окна — Settings.theme: dark (по умолчанию, независимо от темы ОС) / light / system.
// Оверлей — всегда тёмное стекло.
const DARK = '#101116';
const LIGHT = '#f4f4f7';
const bg = (page: Page) => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--bg').trim());

test.describe('тема', () => {
  test.use({ viewport: { width: 1200, height: 800 } });

  for (const os of ['light', 'dark'] as const) {
    test(`по умолчанию тёмная, ОС — ${os}`, async ({ page }, info) => {
      await page.emulateMedia({ colorScheme: os });
      for (const tab of ['now', 'runs', 'stats', 'settings']) {
        await page.goto(`#/main/${tab}`);
        await expect(page.locator('.content h1')).toBeVisible();
        await expect(page.locator('.loading')).toHaveCount(0);
        expect(await bg(page)).toBe(DARK);
        await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
        if (os === 'light') await info.attach(`${tab}-dark`, { body: await page.screenshot(), contentType: 'image/png' });
      }
    });
  }

  test('светлая (?theme=light): все вкладки', async ({ page }, info) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    for (const tab of ['now', 'runs', 'stats', 'settings']) {
      await page.goto(`?theme=light#/main/${tab}`);
      await expect(page.locator('.content h1')).toBeVisible();
      await expect(page.locator('.loading')).toHaveCount(0);
      expect(await bg(page)).toBe(LIGHT);
      await info.attach(`${tab}-light`, { body: await page.screenshot(), contentType: 'image/png' });
    }
  });

  test('«как в системе» следует за ОС на лету', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'light' });
    await page.goto('?theme=system#/main/now');
    await expect(page.locator('.content h1')).toBeVisible();
    expect(await bg(page)).toBe(LIGHT);
    await page.emulateMedia({ colorScheme: 'dark' });
    await expect.poll(() => bg(page)).toBe(DARK);
    await page.emulateMedia({ colorScheme: 'light' });
    await expect.poll(() => bg(page)).toBe(LIGHT);
  });

  test('переключатель в «Настройках» применяется сразу и сохраняется', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'light' });
    await page.goto('#/main/settings');
    const seg = page.getByTestId('theme-seg');
    await expect(seg.locator('button.on')).toHaveAttribute('data-theme-opt', 'dark');
    await seg.locator('[data-theme-opt="light"]').click();
    await expect.poll(() => bg(page)).toBe(LIGHT);
    await seg.locator('[data-theme-opt="system"]').click();
    await expect.poll(() => bg(page)).toBe(LIGHT); // ОС светлая
    await page.emulateMedia({ colorScheme: 'dark' });
    await expect.poll(() => bg(page)).toBe(DARK);
    await page.reload();
    await expect(page.getByTestId('theme-seg').locator('button.on')).toHaveAttribute('data-theme-opt', 'system');
    await page.getByTestId('theme-seg').locator('[data-theme-opt="dark"]').click();
    await page.emulateMedia({ colorScheme: 'light' });
    await expect.poll(() => bg(page)).toBe(DARK);
  });

  for (const theme of ['light', 'system'] as const) {
    test(`оверлей всегда тёмный (?theme=${theme})`, async ({ page }, info) => {
      await page.emulateMedia({ colorScheme: 'light' });
      await page.goto(`?theme=${theme}#/overlay`);
      await expect(page.locator('.ov-run')).toBeVisible();
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
      expect(await bg(page)).toBe(DARK);
      await info.attach(`overlay-${theme}`, { body: await page.locator('.ov-card').screenshot(), contentType: 'image/png' });
    });
  }
});
