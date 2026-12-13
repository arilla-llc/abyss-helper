import { test, expect, openMain } from './fixtures';
import type { Page } from '@playwright/test';

// «Системы» (0.5.0): база с автодополнением, радиус и фильтры, таблица с сортировкой, «тихие часы» по клику.
// Мок: кусок настоящей карты вокруг Dodixie (src/mockMap.ts), активность выдуманная; ?sys=fresh — 3 ч истории,
// ?sys=none — истории нет. Сбор из ESI (Rust) здесь не проверить — только интерфейс.

const rows = (page: Page) => page.getByTestId('sys-row');
const row = (page: Page, name: string) => page.locator(`[data-testid="sys-row"][data-name="${name}"]`);

/** Значения колонки (по номеру ячейки) у всех строк. */
const col = (page: Page, i: number) => rows(page).evaluateAll((trs, i) => trs.map((tr) => (tr.children[i] as HTMLElement).innerText.trim()), i);

async function pickBase(page: Page, q: string, name: string) {
  await page.getByTestId('sys-base-input').fill(q);
  await page.getByTestId('sys-hit').filter({ hasText: name }).first().click();
  await expect(page.getByTestId('sys-base')).toContainText(name);
}

test.describe('Системы', () => {
  test('без базы: подсказка, приватность и честность про пилотов', async ({ page }) => {
    await openMain(page, 'systems');
    await expect(page.locator('.content h1')).toHaveText('Системы');
    await expect(page.locator('nav.side .nav.active')).toContainText('Системы');
    await expect(page.getByTestId('sys-pick-base')).toContainText('Выберите базу');
    await expect(page.getByTestId('sys-table')).toHaveCount(0);
    await expect(page.getByTestId('sys-privacy')).toContainText('Только на этом компьютере');
    await expect(page.getByTestId('sys-privacy')).toContainText('в обмене результатами систем нет');
    await expect(page.getByTestId('sys-no-pilots')).toContainText('через API недоступно — ориентир по людям: прыжки');
    await expect(page.getByTestId('sys-calm-formula')).toContainText('100 − прыжки/ч ÷ 2 − 5 × уничтожено судов (24 ч) − 2 × капсул (24 ч)');
    // по умолчанию: радиус 5, только хайсек, сбор включён
    await expect(page.getByTestId('sys-radius')).toHaveValue('5');
    await expect(page.getByTestId('sys-only-hs')).toBeChecked();
    await expect(page.getByTestId('sys-collect')).toBeChecked();
    await expect(page.getByTestId('sys-hs-route')).not.toBeChecked();
  });

  test('автодополнение, таблица, звёздочка своих забегов, база запоминается', async ({ page }) => {
    await openMain(page, 'systems');
    await page.getByTestId('sys-base-input').fill('dod');
    const hits = page.getByTestId('sys-hit');
    await expect(hits.first()).toContainText('Dodixie');
    await expect(hits.first()).toContainText('0.9');
    await expect(hits.first()).toContainText('Sinq Laison');
    // клавиатура: Enter — выбрать подсвеченное
    await page.getByTestId('sys-base-input').press('Enter');
    await expect(page.getByTestId('sys-base')).toContainText('Dodixie');
    await expect(page.getByTestId('sys-coverage')).toContainText('Данные за 24 ч из 24 · за 7 дней — 61 ч');

    await expect(row(page, 'Dodixie')).toBeVisible();
    await expect(row(page, 'Dodixie').locator('td').nth(3)).toHaveText('0');
    const secs = (await col(page, 1)).map(Number);
    expect(secs.length).toBeGreaterThan(10);
    expect(secs.every((s) => s >= 0.5), 'по умолчанию только хайсек').toBe(true);
    expect(Math.max(...(await col(page, 3)).map(Number))).toBeLessThanOrEqual(5);
    // цвет security как в игре
    await expect(row(page, 'Dodixie').locator('.sys-sec')).toHaveCSS('color', 'rgb(72, 240, 192)');
    // свои забеги: Botane ★12
    await expect(row(page, 'Botane').getByTestId('sys-star')).toHaveText('★12');
    await expect(row(page, 'Botane').getByTestId('sys-star')).toHaveAttribute('title', /12 раз/);
    await expect(row(page, 'Dodixie').getByTestId('sys-star')).toHaveCount(0);
    // оценка спокойствия: Botane 95 (9.5 прыжка/ч), хаб Dodixie — 0, «ганкерская» Ourapheh — 100 − 18 − 20 − 6 = 56
    await expect(row(page, 'Botane').getByTestId('sys-calm')).toHaveText('95');
    await expect(row(page, 'Dodixie').getByTestId('sys-calm')).toHaveText('0');
    await expect(row(page, 'Ourapheh').getByTestId('sys-calm')).toHaveText('56');
    await expect(row(page, 'Ourapheh').locator('td.bad').first()).toBeVisible();
    // подсказка формулы — у заголовка
    await expect(page.locator('th', { has: page.locator('[data-sort="calm"]') })).toHaveAttribute('title', /100 − прыжки\/ч/);

    // база и фильтры запоминаются
    await page.getByTestId('sys-radius').selectOption('3');
    await page.reload();
    await expect(page.getByTestId('sys-base')).toContainText('Dodixie');
    await expect(page.getByTestId('sys-radius')).toHaveValue('3');
    expect(Math.max(...(await col(page, 3)).map(Number))).toBeLessThanOrEqual(3);
    // сбросить базу
    await page.getByTestId('sys-base-clear').click();
    await expect(page.getByTestId('sys-pick-base')).toBeVisible();
  });

  test('сортировка по любой колонке', async ({ page }) => {
    await openMain(page, 'systems');
    await pickBase(page, 'Dodixie', 'Dodixie');
    // по умолчанию — спокойствие по убыванию
    let calm = (await col(page, 14)).map(Number);
    expect(calm).toEqual([...calm].sort((a, b) => b - a));
    await page.locator('[data-sort="calm"]').click();
    calm = (await col(page, 14)).map(Number);
    expect(calm).toEqual([...calm].sort((a, b) => a - b));
    await expect(page.locator('th', { has: page.locator('[data-sort="calm"]') })).toHaveAttribute('aria-sort', 'ascending');
    // прыжков от базы — по возрастанию
    await page.locator('[data-sort="jumps_from_base"]').click();
    const d = (await col(page, 3)).map(Number);
    expect(d).toEqual([...d].sort((a, b) => a - b));
    // имя — по алфавиту
    await page.locator('[data-sort="name"]').click();
    const sorted = await rows(page).evaluateAll((trs) => {
      const n = trs.map((tr) => tr.getAttribute('data-name')!);
      return n.every((x, i) => i === 0 || n[i - 1].localeCompare(x) <= 0);
    });
    expect(sorted).toBe(true);
    // уничтожено судов за 24 ч — по убыванию: Dodixie (9) первой
    await page.locator('[data-sort="ships_24h"]').click();
    await expect(rows(page).first()).toHaveAttribute('data-name', 'Dodixie');
    // прыжки сейчас
    await page.locator('[data-sort="jumps_1h"]').click();
    const j = (await col(page, 5)).map((x) => Number(x.replace(/\s/g, '')));
    expect(j).toEqual([...j].sort((a, b) => b - a));
  });

  test('фильтры: хайсек, мин. sec, станция, маршрут только через хайсек, радиус', async ({ page }) => {
    await openMain(page, 'systems');
    await pickBase(page, 'Dodixie', 'Dodixie');
    await page.getByTestId('sys-radius').selectOption('7');
    const hs = await rows(page).count();
    // все системы — появляются лоу (sec < 0.5)
    await page.getByTestId('sys-only-hs').locator('..').click();
    await expect(page.getByTestId('sys-only-hs')).not.toBeChecked();
    await expect.poll(async () => (await col(page, 1)).map(Number).some((s) => s < 0.5)).toBe(true);
    expect(await rows(page).count()).toBeGreaterThan(hs);
    // мин. sec 0.7
    await page.getByTestId('sys-min-sec').selectOption('0.7');
    await expect.poll(async () => (await col(page, 1)).map(Number).every((s) => s >= 0.7)).toBe(true);
    await page.getByTestId('sys-min-sec').selectOption('');
    await page.getByTestId('sys-only-hs').locator('..').click();
    await expect.poll(() => rows(page).count()).toBe(hs);
    // только со станцией
    await page.getByTestId('sys-only-station').locator('..').click();
    await expect.poll(async () => (await col(page, 4)).every((x) => x === '✓')).toBe(true);
    expect(await rows(page).count()).toBeLessThan(hs);
    await page.getByTestId('sys-only-station').locator('..').click();
    // маршрут только через хайсек: в радиус попадает не больше систем, расстояния не короче
    const nameList = () => rows(page).evaluateAll((trs) => trs.map((tr) => tr.getAttribute('data-name')!));
    const before = new Map((await nameList()).map((n, i) => [n, i]));
    const distBefore = await col(page, 3);
    await page.getByTestId('sys-hs-route').locator('..').click();
    await expect(page.getByTestId('sys-hs-route')).toBeChecked();
    await expect.poll(() => rows(page).count()).toBeLessThanOrEqual(hs);
    const names = await nameList();
    const dist = await col(page, 3);
    names.forEach((n, i) => { if (before.has(n)) expect(Number(dist[i])).toBeGreaterThanOrEqual(Number(distBefore[before.get(n)!])); });
    // радиус 1 — только соседи
    await page.getByTestId('sys-radius').selectOption('1');
    await expect.poll(async () => Math.max(...(await col(page, 3)).map(Number))).toBeLessThanOrEqual(1);
  });

  test('клик по строке — тихие часы по местному времени', async ({ page }) => {
    await openMain(page, 'systems');
    await pickBase(page, 'Botane', 'Botane');
    await row(page, 'Botane').click();
    const det = page.getByTestId('sys-detail');
    await expect(det.getByTestId('sys-hours')).toContainText('Тихие часы — Botane');
    await expect(det.getByTestId('sys-hours')).toContainText('истории 61 ч');
    await expect(det.getByTestId('sys-hour')).toHaveCount(24);
    // мок: тише всего в 04 UTC → в Москве (UTC+3) 07:00
    await expect(det.getByTestId('sys-quiet')).toContainText('07:00');
    await expect(det.locator('[data-hour="7"] rect.bar')).toHaveClass(/quiet/);
    // повторный клик — свернуть
    await row(page, 'Botane').click();
    await expect(page.getByTestId('sys-detail')).toHaveCount(0);
  });

  test('честно о накопленной истории: 3 ч из 24 и «истории пока нет»', async ({ page }) => {
    await openMain(page, 'systems', 'sys=fresh');
    await pickBase(page, 'Botane', 'Botane');
    await expect(page.getByTestId('sys-coverage')).toContainText('Данные за 3 ч из 24 · за 7 дней — 3 ч');
    await openMain(page, 'systems', 'sys=none');
    await expect(page.getByTestId('sys-base')).toContainText('Botane');
    await expect(page.getByTestId('sys-no-history')).toContainText('Истории пока нет');
    await expect(row(page, 'Botane').locator('td').nth(5)).toHaveText('—');
    await expect(row(page, 'Botane').getByTestId('sys-calm')).toHaveCount(0);
    await row(page, 'Botane').click();
    await expect(page.getByTestId('sys-hours-none')).toBeVisible();
    // выключить сбор
    await page.getByTestId('sys-collect').locator('..').click();
    await expect(page.getByTestId('sys-collect-off')).toContainText('Сбор активности выключен');
  });
});
