import { test, expect, openMain, openOverlay } from './fixtures';
import type { Page } from '@playwright/test';

// Обмен результатами (мок сервера в src/mock.ts) и «Поддержать ISK».

const card = (page: Page) => page.getByTestId('share-card');
const mockShare = (page: Page) => page.evaluate(() => JSON.parse(localStorage.getItem('mock-share') ?? '{}'));

test.describe('обмен результатами', () => {
  test('включение обмена: персонаж, псевдоним, имя (занято/ок), режим, блоки, «что хранится»', async ({ page }) => {
    await openMain(page, 'settings');
    const c = card(page);
    await expect(c.locator('h3')).toHaveText('Обмен результатами');
    await expect(c.getByTestId('share-what')).toContainText('Никогда не уходит');
    await expect(c.getByTestId('share-what')).toContainText('системы, станции и регионы, имена персонажей');
    await expect(c.getByTestId('share-on')).toHaveCount(0);
    // единственный персонаж с действующим входом — Main (у Alt вход устарел)
    await c.getByTestId('share-connect').click();
    await expect(c.getByTestId('share-who')).toContainText('Вы на сервере как Pilot-7F3A');
    await expect(c.getByTestId('share-who')).toContainText('подключено через Main Pilot');
    // имя: занято → ошибка; своё — публичное имя
    await c.getByTestId('share-name').fill('Taken Name');
    await c.getByTestId('share-name-save').click();
    await expect(c.getByTestId('share-name-err')).toContainText('Это имя уже занято');
    await c.getByTestId('share-name').fill('Abyss Runner');
    await c.getByTestId('share-name-save').click();
    await expect(c.getByTestId('share-who')).toContainText('Вы на сервере как Abyss Runner');
    await expect(c.getByTestId('share-name-err')).toHaveCount(0);
    // режим и блоки сохраняются
    await c.getByTestId('share-mode').getByRole('button', { name: 'Всегда' }).click();
    await c.locator('label.toggle', { has: page.getByTestId('share-block-loot') }).click();
    await page.reload();
    await expect(card(page).getByTestId('share-mode').locator('button.on')).toHaveText('Всегда');
    await expect(card(page).getByTestId('share-block-loot')).not.toBeChecked();
    await expect(card(page).getByTestId('share-block-fit')).toBeChecked();
    const s = await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).sharing);
    expect(s).toMatchObject({ enabled: true, mode: 'always', display_name: 'Abyss Runner', blocks: { combat: true, fit: true, loot: false } });
    // «Что хранится» — сводка и JSON
    await card(page).getByTestId('share-me').click();
    const me = card(page).getByTestId('share-me-view');
    await expect(me).toContainText('Публичное имя');
    await expect(me).toContainText('Abyss Runner');
    await expect(me).toContainText('только для дедупликации и банов');
    await expect(me.locator('details summary')).toHaveText('Ответ сервера (JSON)');
    await card(page).getByTestId('share-site').click();
  });

  test('без адреса сервера (?server=none) — «Дополнительно» открыто, включить нельзя', async ({ page }) => {
    await openMain(page, 'settings', 'server=none');
    const c = card(page);
    await expect(c.getByTestId('share-no-server')).toBeVisible();
    await expect(c.getByTestId('share-connect')).toBeDisabled();
    await expect(c.getByTestId('share-server')).toBeVisible();
    await c.getByTestId('share-server').fill('http://example.com');
    await c.getByTestId('share-server').locator('xpath=..').getByRole('button').click();
    await expect(c.getByTestId('share-server-err')).toContainText('только https://');
    await c.getByTestId('share-server').fill('https://abyss.example.org');
    await c.getByTestId('share-server').locator('xpath=..').getByRole('button').click();
    await expect(c.getByTestId('share-connect')).toBeEnabled();
  });

  test('подключение не прошло (?share=fail) — понятная ошибка', async ({ page }) => {
    await openMain(page, 'settings', 'share=fail');
    await card(page).getByTestId('share-connect').click();
    await expect(card(page).getByTestId('share-err')).toContainText('Сервер не принял вход');
    await expect(card(page).getByTestId('share-err')).toContainText('token expired');
  });

  test('вопрос после забега: «Без лута» → в очередь → отправлен', async ({ page }) => {
    await openOverlay(page, 'mock=after&share=on');
    const ask = page.getByTestId('ov-share-ask');
    await expect(ask).toContainText('Поделиться забегом?');
    await expect(ask).toContainText('Gila');
    await expect(ask.locator('button')).toHaveText(['Всё', 'Без лута', 'Нет', 'Всегда']);
    await ask.getByTestId('ov-share-noloot').click();
    await expect(ask).toHaveCount(0);
    await expect.poll(async () => Object.values((await mockShare(page)).statuses).filter((x: any) => x.status === 'sent').length).toBe(6);
    // больше не спрашивает
    await page.reload();
    await expect(page.locator('.ov-card')).toBeVisible();
    await page.waitForTimeout(1200);
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
  });

  test('вопрос: «Нет» — не отправляется; «Всегда» — режим «всегда»', async ({ page }) => {
    await openOverlay(page, 'mock=after&share=on');
    await page.getByTestId('ov-share-no').click();
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
    const st = await mockShare(page);
    expect(Object.values(st.statuses).filter((x: any) => x.status === 'declined').length).toBe(2);
    // новая сессия — «Всегда»
    await page.evaluate(() => localStorage.clear());
    await openOverlay(page, 'mock=idle&share=on');
    await page.getByTestId('ov-share-always').click();
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
    await expect.poll(async () => page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).sharing.mode)).toBe('always');
    await openMain(page, 'settings', 'share=on');
    await expect(card(page).getByTestId('share-mode').locator('button.on')).toHaveText('Всегда');
  });

  test('вопрос скрывается сам через 2 минуты (= «Нет»)', async ({ page }) => {
    await page.clock.install();
    await openOverlay(page, 'mock=after&share=on');
    await expect(page.getByTestId('ov-share-ask')).toBeVisible();
    await page.clock.runFor(125_000);
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
    const st = await mockShare(page);
    expect(Object.values(st.statuses).filter((x: any) => x.status === 'declined').length).toBe(2);
  });

  test('без обмена вопроса нет', async ({ page }) => {
    await openOverlay(page, 'mock=after');
    await page.waitForTimeout(1200);
    await expect(page.getByTestId('ov-share-ask')).toHaveCount(0);
  });

  test('«Забеги»: значки отправлен / в очереди / ошибка / не отправлялся и «Поделиться»', async ({ page }) => {
    await openMain(page, 'runs', 'share=on');
    const marks = page.getByTestId('share-st');
    await expect(marks.first()).toBeVisible();
    for (const k of ['sent', 'queued', 'error', 'none']) await expect(page.locator(`[data-testid="share-st"][data-status="${k}"]`).first()).toBeVisible();
    await expect(page.locator('[data-testid="share-st"][data-status="sent"]').first()).toHaveAttribute('title', 'отправлен');
    // ошибка: текст сервера в деталях, «Повторить»
    await page.locator('.run-row', { has: page.locator('[data-status="error"]') }).first().click();
    const box = page.getByTestId('share-box');
    await expect(box).toContainText('ошибка');
    await expect(box).toContainText('HTTP 422');
    await expect(box.getByTestId('share-run')).toHaveText('Повторить');
    await page.locator('.run-row.open').click();
    // не отправлялся → «Поделиться» → в очереди → отправлен
    const row = page.locator('.run-row', { has: page.locator('[data-status="none"]') }).first();
    await row.click();
    await expect(box).toContainText('не отправлялся');
    await box.getByTestId('share-run').click();
    await expect(box).toContainText(/в очереди|отправлен/);
    await expect(box).toContainText('отправлен');
    await expect(box.getByTestId('share-run')).toHaveCount(0);
  });

  test('«Удалить мои данные на сервере» — с подтверждением; «Отключить»', async ({ page }) => {
    await openMain(page, 'settings', 'share=on');
    const c = card(page);
    await expect(c.getByTestId('share-status')).toContainText('Отправлено 5 · в очереди 1 · ошибок 1');
    await c.getByTestId('share-delete').click();
    const conf = c.getByTestId('share-delete-confirm');
    await expect(conf).toContainText('Это нельзя отменить');
    await conf.getByTestId('share-delete-no').click();
    await expect(conf).toHaveCount(0);
    await expect(c.getByTestId('share-who')).toBeVisible();
    await c.getByTestId('share-delete').click();
    await c.getByTestId('share-delete-yes').click();
    await expect(page.locator('.toast')).toContainText('Ваши данные на сервере удалены');
    await expect(c.getByTestId('share-connect')).toBeVisible();
    const st = await mockShare(page);
    expect(st.statuses).toEqual({});
    await openMain(page, 'runs', 'share=on');
    await expect(page.locator('.run-row').first()).toBeVisible();
    await expect(page.getByTestId('share-st')).toHaveCount(0);
    // снова включить и отключить
    await openMain(page, 'settings');
    await card(page).getByTestId('share-connect').click();
    await expect(card(page).getByTestId('share-who')).toContainText('Pilot-7F3A');
    await card(page).getByTestId('share-disconnect').click();
    await expect(card(page).getByTestId('share-connect')).toBeVisible();
  });

  test('английский интерфейс: «Sharing → Delete my data on the server», вопрос в оверлее', async ({ page }) => {
    await openMain(page, 'settings', 'lang=en&share=on');
    const c = card(page);
    await expect(c.locator('h3')).toHaveText('Sharing');
    await expect(c.getByTestId('share-delete')).toHaveText('Delete my data on the server');
    await expect(c.getByTestId('share-site')).toHaveText('View common statistics');
    await openOverlay(page, 'lang=en&mock=after&share=on');
    await expect(page.getByTestId('ov-share-ask')).toContainText('Share this run?');
    await expect(page.getByTestId('ov-share-ask').locator('button')).toHaveText(['All', 'No loot', 'No', 'Always']);
  });
});

test.describe('«Поддержать ISK»', () => {
  test('без имени персонажа для донатов (?donate=none) — кнопки нет', async ({ page }) => {
    await openMain(page, 'settings', 'donate=none');
    await expect(page.getByTestId('share-card')).toBeVisible();
    await expect(page.getByTestId('donate-link')).toHaveCount(0);
    await expect(page.getByTestId('donate-card')).toHaveCount(0);
  });

  test('панель: текст, «Скопировать имя», «Открыть в игре» (первый раз — вход с правом), ссылки', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await openMain(page, 'now');
    await expect(page.getByTestId('donate-panel')).toHaveCount(0);
    await page.getByTestId('donate-link').click();
    const p = page.getByTestId('donate-panel');
    await expect(p).toContainText('Поддержать проект ISK: перевод персонажу Abyss Helper Fund в игре.');
    await expect(p).toContainText('Хочешь анонимно — напиши в причине anon');
    await p.getByTestId('donate-copy').click();
    await expect(p.getByTestId('donate-msg')).toContainText('Имя скопировано');
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('Abyss Helper Fund');
    await p.getByTestId('donate-open').click();
    await expect(p.getByTestId('donate-msg')).toContainText('Право выдано');
    await p.getByTestId('donate-open').click();
    await expect(p.getByTestId('donate-msg')).toHaveText('Открыто в клиенте игры');
    await expect(p.getByTestId('donate-boosty')).toBeVisible();
    await expect(p.getByTestId('donate-github')).toHaveCount(0);
    await p.getByTestId('donate-close').click();
    await expect(p).toHaveCount(0);
    // в оверлее — нет
    await openOverlay(page);
    await expect(page.getByTestId('donate-link')).toHaveCount(0);
  });

  test('игра не запущена (?donate=fail) — понятный текст; строка в «Настройках»', async ({ page }) => {
    await openMain(page, 'settings', 'donate=fail');
    await page.getByTestId('donate-settings').click();
    const p = page.getByTestId('donate-panel');
    await p.getByTestId('donate-open').click();
    await expect(p.getByTestId('donate-msg')).toContainText('Игра не запущена этим персонажем');
  });
});
