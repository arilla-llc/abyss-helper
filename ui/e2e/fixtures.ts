import { test as base, expect, type Page } from '@playwright/test';

/** Ошибки консоли и необработанные исключения страницы — тест падает, если они были. */
export const test = base.extend<{ consoleErrors: string[] }>({
  consoleErrors: [async ({ page }, use) => {
    const errors: string[] = [];
    page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
    page.on('pageerror', (e) => errors.push(String(e)));
    page.on('response', (r) => { if (r.status() >= 400) errors.push(`HTTP ${r.status()} ${r.url()}`); });
    await use(errors);
    expect(errors, 'ошибки в консоли браузера').toEqual([]);
  }, { auto: true }],
});
export { expect };

/** Оверлей в мок-режиме: `q` — строка параметров без «?». */
export async function openOverlay(page: Page, q = '') {
  await page.goto(`${q ? '?' + q : ''}#/overlay`);
  await expect(page.locator('.ov-card')).toBeVisible();
}

/** Главное окно на вкладке. */
export async function openMain(page: Page, tab: 'now' | 'runs' | 'stats' | 'systems' | 'multibox' | 'settings' = 'now', q = '') {
  await page.goto(`${q ? '?' + q : ''}#/main/${tab}`);
  await expect(page.locator('.app .content h1')).toBeVisible();
}
