import { test, expect } from './fixtures';

// Светлая и тёмная тема (prefers-color-scheme): страницы рисуются без ошибок, переменные темы применяются.
for (const scheme of ['light', 'dark'] as const) {
  test.describe(`тема ${scheme}`, () => {
    test.use({ colorScheme: scheme, viewport: { width: 1200, height: 800 } });

    for (const tab of ['now', 'runs', 'stats', 'settings']) {
      test(`главное окно: ${tab}`, async ({ page }, info) => {
        await page.goto(`#/main/${tab}`);
        await expect(page.locator('.content h1')).toBeVisible();
        await expect(page.locator('.loading')).toHaveCount(0);
        const bg = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--bg').trim());
        expect(bg).toBe(scheme === 'dark' ? '#101116' : '#f4f4f7');
        await info.attach(`${tab}-${scheme}`, { body: await page.screenshot(), contentType: 'image/png' });
      });
    }

    test('оверлей', async ({ page }, info) => {
      await page.goto('#/overlay');
      await expect(page.locator('.ov-run')).toBeVisible();
      await info.attach(`overlay-${scheme}`, { body: await page.locator('.ov-card').screenshot(), contentType: 'image/png' });
    });
  });
}
