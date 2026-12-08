import { test, expect, openMain } from './fixtures';

// Первый запуск (?first=1 — как settings.first_run после самого первого запуска приложения) и «Запускать свёрнутым в трей».
test.describe('первый запуск', () => {
  test('блок «первый запуск»: логи найдены, подключить EVE, подсказки по оверлею; «Понятно» скрывает навсегда', async ({ page }) => {
    await openMain(page, 'now', 'first=1&lang=ru&esi=none');
    const card = page.getByTestId('first-run');
    await expect(card).toBeVisible();
    await expect(card.locator('h3')).toHaveText('Первый запуск');
    await expect(card.getByTestId('first-logs')).toContainText('Логи EVE найдены:');
    await expect(card.getByTestId('first-logs')).toContainText('D:\\Games\\EVE\\logs');
    await expect(card.getByTestId('first-esi')).toBeVisible();
    await expect(card.getByTestId('esi-connect')).toHaveCount(1);
    await expect(page.getByTestId('esi-connect')).toHaveCount(1); // не дублируется над блоком
    await expect(card.getByTestId('first-overlay')).toContainText('Ctrl+Shift+A');
    await expect(card.getByTestId('first-overlay')).toContainText('Ctrl+Shift+O');
    await card.getByTestId('first-ok').click();
    await expect(page.getByTestId('first-run')).toHaveCount(0);
    expect(await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).first_run)).toBe(false);
    await page.goto('?lang=ru&esi=none#/main/now'); // без ?first=1 — флаг из настроек
    await expect(page.locator('.app .content h1')).toBeVisible();
    await expect(page.getByTestId('first-run')).toHaveCount(0);
    await expect(page.getByTestId('esi-connect')).toHaveCount(1); // обычная карточка «подключить EVE»
  });

  test('логи не найдены — выбор папки; английский интерфейс', async ({ page }) => {
    await openMain(page, 'now', 'first=1&mock=nologs&lang=en');
    const logs = page.getByTestId('first-logs');
    await expect(logs).toHaveText(/EVE logs not found/);
    await expect(page.locator('.banner.warn')).toHaveCount(0); // вместо баннера — шаг блока
    await logs.getByTestId('first-pick').click();
    await expect(logs).toContainText('EVE logs found:', { timeout: 5000 });
    await expect(page.getByTestId('first-overlay')).toContainText('click-through');
  });

  test('без первого запуска блока нет; «Запускать свёрнутым в трей» сохраняется', async ({ page }) => {
    await openMain(page, 'now', 'lang=en');
    await expect(page.getByTestId('first-run')).toHaveCount(0);
    await openMain(page, 'settings', 'lang=en');
    const sw = page.getByTestId('start-minimized');
    await expect(sw).not.toBeChecked();
    await page.getByTestId('startup-card').getByText('Start minimized to tray').click();
    await expect(sw).toBeChecked();
    await page.reload();
    await expect(page.getByTestId('start-minimized')).toBeChecked();
    expect(await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).start_minimized)).toBe(true);
  });
});
