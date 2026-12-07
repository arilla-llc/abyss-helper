// Скриншоты для README: docs/screenshots/*.png на мок-данных (персонажи Main Pilot / Alt Pilot).
// Запуск: `npm run screenshots` (не входит в `npm run test:e2e`). После съёмки PNG сжимаются (e2e/compress-png.py).
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { test, expect } from './fixtures';
import type { Page } from '@playwright/test';

const OUT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../docs/screenshots');
const MAIN_VIEW = { width: 1280, height: 820 };

test.describe.configure({ mode: 'parallel' });
test.use({ colorScheme: 'dark', locale: 'ru-RU' });

/** Прокрутить область содержимого так, чтобы элемент оказался сверху (с отступом). */
async function scrollTo(page: Page, selector: string, offset = 24) {
  await page.evaluate(([sel, off]) => {
    const el = document.querySelector(sel as string) as HTMLElement;
    const box = document.querySelector('.content') as HTMLElement;
    box.scrollTop += el.getBoundingClientRect().top - (off as number);
  }, [selector, offset] as const);
  await page.waitForTimeout(150);
}

/** Оверлей в 2x на «сцене игры» (фон-заглушка для браузера). */
async function overlay(page: Page, q: string, name: string, before?: () => Promise<void>, ready = '.ov-run') {
  await page.setViewportSize({ width: 400, height: 640 });
  await page.goto(`${q ? '?' + q : ''}#/overlay`);
  await expect(page.locator(ready)).toBeVisible();
  await page.waitForTimeout(1200);
  if (before) { await before(); await page.waitForTimeout(300); }
  const stage = await page.locator('.ov-card').boundingBox();
  const pad = 22;
  await page.screenshot({
    path: `${OUT}/${name}.png`,
    clip: { x: stage!.x - pad, y: stage!.y - pad, width: stage!.width + pad * 2, height: stage!.height + pad * 2 },
  });
}

test.describe('оверлей 2x', () => {
  test.use({ deviceScaleFactor: 2 });
  test('успеваешь, угрозы', async ({ page }) => { await overlay(page, '', 'overlay-run'); });
  test('не успеваешь', async ({ page }) => { await overlay(page, 'mock=danger', 'overlay-danger'); });
  test('мобы комнаты: урон по нам', async ({ page }) => {
    await overlay(page, '', 'overlay-mobs', async () => { await page.locator('.ov-room').click(); });
  });
  test('после забега: итог и ⚠ заряды', async ({ page }) => { await overlay(page, 'mock=idle', 'overlay-after', undefined, '.ov-idle'); });
});

test.describe('главное окно', () => {
  test.use({ viewport: MAIN_VIEW, deviceScaleFactor: 1 });

  test('Сейчас: между забегами', async ({ page }) => {
    await page.setViewportSize({ width: MAIN_VIEW.width, height: 1000 });
    await page.goto('?mock=idle#/main/now');
    await expect(page.getByTestId('ready').first()).toBeVisible();
    await page.getByTestId('chk-supply').first().getByRole('button', { name: /все расходники/ }).click();
    await page.waitForTimeout(600);
    await page.screenshot({ path: `${OUT}/main-now.png` });
  });

  test('Забеги: раскрытый забег с лутом', async ({ page }) => {
    await page.setViewportSize({ width: MAIN_VIEW.width, height: 900 });
    await page.goto('#/main/runs');
    const row = page.locator('.run-row').first();
    await row.click();
    await page.locator('.run-detail .rd-row').nth(1).click();
    await expect(page.locator('.run-detail .loot-items')).toBeVisible();
    await page.screenshot({ path: `${OUT}/main-runs.png` });
  });

  test('Статистика: заработано и что выпало', async ({ page }) => {
    await page.setViewportSize({ width: MAIN_VIEW.width, height: 900 });
    await page.goto('#/main/stats');
    await expect(page.locator('.panel h2', { hasText: 'Что выпало' })).toBeVisible();
    await scrollTo(page, '.page > .kpis', 9);
    await page.screenshot({ path: `${OUT}/main-stats.png` });
  });

  test('Статистика: по фитам и мобам', async ({ page }) => {
    await page.setViewportSize({ width: MAIN_VIEW.width, height: 900 });
    await page.goto('#/main/stats');
    const fits = page.locator('.panel', { has: page.locator('h2', { hasText: 'По фитам' }) });
    await expect(fits).toBeVisible();
    await page.evaluate(() => {
      const h = [...document.querySelectorAll('.panel h2')].find((x) => x.textContent?.startsWith('По фитам'))!;
      h.closest('.panel')!.setAttribute('data-shot', 'fits');
    });
    await scrollTo(page, '[data-shot="fits"]', 9);
    await page.screenshot({ path: `${OUT}/main-stats-fits-mobs.png` });
  });

  test('Статистика: расход за забег', async ({ page }) => {
    await page.setViewportSize({ width: MAIN_VIEW.width, height: 640 });
    await page.goto('#/main/stats');
    await expect(page.getByTestId('use-stats')).toBeVisible();
    await scrollTo(page, '[data-testid="use-stats"]', 9);
    await page.screenshot({ path: `${OUT}/main-stats-use.png` });
  });

  test('Настройки: EVE API', async ({ page }) => {
    await page.setViewportSize({ width: MAIN_VIEW.width, height: 640 });
    await page.goto('#/main/settings');
    await page.addStyleTag({ content: '.foot-note { display: none }' });
    const esi = page.locator('.card.setting', { has: page.locator('h3', { hasText: 'EVE API (ESI)' }) });
    await expect(esi.locator('.esi-char')).toHaveCount(2);
    await page.evaluate(() => {
      const h = [...document.querySelectorAll('.card.setting h3')].find((x) => x.textContent?.startsWith('EVE API'))!;
      h.closest('.card')!.setAttribute('data-shot', 'esi');
    });
    await scrollTo(page, '[data-shot="esi"]', 9);
    await page.screenshot({ path: `${OUT}/main-settings-esi.png` });
  });

  test('Сейчас: подключить EVE', async ({ page }) => {
    await page.setViewportSize({ width: MAIN_VIEW.width, height: 560 });
    await page.goto('?esi=none&mock=idle#/main/now');
    await expect(page.getByTestId('esi-connect')).toBeVisible();
    await page.waitForTimeout(300);
    await page.screenshot({ path: `${OUT}/main-now-connect.png` });
  });
});
