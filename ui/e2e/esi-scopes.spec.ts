import { test, expect, openMain } from './fixtures';
import type { Locator } from '@playwright/test';

// «Что программа будет читать и зачем»: права ESI видны ДО входа (первый запуск, карточка «подключить EVE»,
// настройки без персонажей) и свёрнуты после входа. Блока сохранённых в игре фитов больше нет.

const REQUIRED = [
  'esi-assets.read_assets.v1',
  'esi-wallet.read_character_wallet.v1',
  'esi-killmails.read_killmails.v1',
  'esi-location.read_ship_type.v1',
  'esi-fleets.read_fleet.v1',
];
const OPTIONAL = ['esi-ui.open_window.v1', 'esi-ui.write_waypoint.v1'];
const NOT_REQUESTED = ['esi-fittings.read_fittings.v1', 'esi-location.read_location.v1'];

/** Короткий список: по строке на каждое право, видно сразу. */
async function briefVisible(box: Locator) {
  const list = box.getByTestId('esi-scopes-list');
  await expect(list).toBeVisible();
  for (const s of REQUIRED) await expect(list.locator(`li[data-scope="${s}"]`)).toBeVisible();
  await expect(list.locator('li[data-scope]')).toHaveCount(REQUIRED.length);
}

/** Подробности: каждое право с кодом, опциональное отдельно, только чтение / токены / обмен. */
async function detailsComplete(box: Locator) {
  const d = box.getByTestId('esi-scopes-details');
  await expect(d).toBeVisible();
  for (const s of [...REQUIRED, ...OPTIONAL]) await expect(d.locator(`[data-scope="${s}"] code`)).toHaveText(s);
  for (const s of NOT_REQUESTED) await expect(d).not.toContainText(s);
  await expect(d).toContainText('Поддержать ISK');
  await expect(d).toContainText('при первом нажатии');
  // право ставить маршрут: единственное «на запись», только точка маршрута, запрашивается отдельно
  const wp = d.locator('[data-scope="esi-ui.write_waypoint.v1"]');
  await expect(wp).toContainText('ставить маршрут в игре');
  await expect(wp).toContainText('единственное право на запись, и умеет оно только это');
  await expect(wp).toContainText('«Маршрут в игре» на вкладке «Системы»');
  await expect(wp).toContainText('EVE спросит его отдельно при первом нажатии');
  // в коротком списке «при входе» его нет
  await expect(box.getByTestId('esi-scopes-list').locator('[data-scope="esi-ui.write_waypoint.v1"]')).toHaveCount(0);
  const p = d.getByTestId('esi-scopes-privacy');
  await expect(p).toContainText('Только чтение');
  await expect(p).toContainText('Исключения — только два необязательных права: «открыть окно» и «поставить маршрут»');
  await expect(p).toContainText('только на этом ПК');
  await expect(p).toContainText('DPAPI');
  await expect(p.getByTestId('esi-scopes-share')).toHaveText('обмена результатами');
}

test.describe('права ESI: что читаем и зачем', () => {
  test('первый запуск: список прав виден до кнопки «Войти через EVE», подробности раскрываются', async ({ page }) => {
    await openMain(page, 'now', 'first=1&lang=ru&esi=none');
    const card = page.getByTestId('first-run');
    const box = card.getByTestId('esi-scopes');
    await expect(box).toContainText('Что программа будет читать и зачем');
    await briefVisible(box);
    await expect(card.getByRole('button', { name: 'Войти через EVE' })).toBeVisible();
    await expect(box.getByTestId('esi-scopes-details')).toHaveCount(0);
    await box.getByTestId('esi-scopes-more').click();
    await detailsComplete(box);
    // ссылка на «Обмен результатами» ведёт в «Настройки» к карточке обмена
    await box.getByTestId('esi-scopes-share').click();
    await expect(page.getByTestId('share-card')).toBeInViewport();
  });

  test('карточка «подключить EVE» на «Сейчас» и «Настройки» без персонажей — список сразу', async ({ page }) => {
    await openMain(page, 'now', 'esi=none');
    await briefVisible(page.getByTestId('esi-connect').getByTestId('esi-scopes'));
    await openMain(page, 'settings', 'esi=none');
    const esi = page.locator('.card.setting', { has: page.locator('h3', { hasText: 'EVE API (ESI)' }) });
    await briefVisible(esi.getByTestId('esi-scopes'));
  });

  test('после входа — свёрнуто в настройках ESI, раскрывается и содержит каждое право', async ({ page }) => {
    await openMain(page, 'settings');
    const esi = page.locator('.card.setting', { has: page.locator('h3', { hasText: 'EVE API (ESI)' }) });
    await expect(esi.locator('.esi-char')).toHaveCount(2);
    const box = esi.getByTestId('esi-scopes');
    const toggle = box.getByTestId('esi-scopes-toggle');
    await expect(toggle).toHaveText('Какие данные читаем и зачем');
    await expect(box.getByTestId('esi-scopes-list')).toHaveCount(0);
    await toggle.click();
    await briefVisible(box);
    await detailsComplete(box);
    await toggle.click();
    await expect(box.getByTestId('esi-scopes-details')).toHaveCount(0);
  });

  test('английский: тот же список, без кириллицы', async ({ page }) => {
    await openMain(page, 'now', 'esi=none&lang=en');
    const box = page.getByTestId('esi-connect').getByTestId('esi-scopes');
    await expect(box).toContainText('What the app will read and why');
    await briefVisible(box);
    await box.getByTestId('esi-scopes-more').click();
    for (const s of [...REQUIRED, ...OPTIONAL]) await expect(box.getByTestId('esi-scopes-details')).toContainText(s);
    expect(await box.innerText()).not.toMatch(/[А-Яа-яЁё]/);
  });

  test('блока сохранённых в игре фитов больше нет', async ({ page }) => {
    await openMain(page, 'settings');
    await expect(page.locator('.card.setting', { has: page.locator('h3', { hasText: 'EVE API (ESI)' }) })).toBeVisible();
    await expect(page.locator('.card.setting h3', { hasText: /^Фиты$/ })).toHaveCount(0);
    await expect(page.getByText('Сохранённые в игре фиты')).toHaveCount(0);
    await expect(page.locator('.fit-row, .fits')).toHaveCount(0);
  });
});
