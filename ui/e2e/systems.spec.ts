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

  test('«Маршрут в игре»: первый раз — отдельное право (вопрос → вход), дальше сразу; один запрос на нажатие', async ({ page }) => {
    await openMain(page, 'systems');
    await pickBase(page, 'dod', 'Dodixie');
    const calls = () => page.evaluate(() => (window as any).__abyssRouteCalls ?? []);
    const msg = page.getByTestId('sys-route-msg');
    const btn = row(page, 'Botane').getByTestId('sys-route');
    await expect(btn).toHaveAttribute('title', 'Проложить маршрут до Botane в клиенте EVE (Main Pilot)');
    // один персонаж с действующим входом — выбора нет
    await expect(page.getByTestId('sys-route-who')).toHaveCount(0);
    // кнопка в строке не раскрывает карточку; права ещё нет — сначала объяснение, запроса нет
    await btn.click();
    await expect(page.getByTestId('sys-detail')).toHaveCount(0);
    await expect(msg).toHaveAttribute('data-kind', 'ask');
    await expect(msg).toContainText('Нужно отдельное право EVE — «ставить точку маршрута»');
    await expect(msg.locator('code')).toHaveText('esi-ui.write_waypoint.v1');
    await expect(msg).toContainText('Откроется страница входа EVE для Main Pilot');
    await expect(msg).toContainText('умеет только ставить маршрут');
    expect(await calls()).toEqual([]);
    // «Отмена» — ничего не произошло
    await msg.getByTestId('sys-route-cancel').click();
    await expect(msg).toHaveCount(0);
    expect(await calls()).toEqual([]);
    // «Продолжить» — вход с правом и маршрут: ровно один запрос
    await btn.click();
    await msg.getByTestId('sys-route-allow').click();
    await expect(msg).toHaveAttribute('data-kind', 'ok');
    await expect(msg).toContainText('Право выдано.');
    await expect(msg).toContainText('Маршрут до Botane отправлен в клиент EVE — Main Pilot.');
    const first = await calls();
    expect(first).toHaveLength(1);
    expect(first[0].systemId).toBeGreaterThan(30000000);
    // дальше — сразу, без вопроса; из раскрытой карточки — та же кнопка с подписью
    await row(page, 'Botane').click();
    const det = page.getByTestId('sys-detail');
    await expect(det.getByTestId('sys-route-detail')).toHaveText('Маршрут в игре');
    await expect(det).toContainText('для Main Pilot');
    await det.getByTestId('sys-route-detail').click();
    await expect(msg).toHaveAttribute('data-kind', 'ok');
    await expect(msg).not.toContainText('Право выдано.');
    expect(await calls()).toHaveLength(2);
    expect((await calls())[1]).toEqual(first[0]);
    // другая система — другой id, по-прежнему один запрос на нажатие
    await row(page, 'Dodixie').getByTestId('sys-route').click();
    await expect(msg).toContainText('Маршрут до Dodixie отправлен');
    const all = await calls();
    expect(all).toHaveLength(3);
    expect(all[2].systemId).not.toBe(first[0].systemId);
    await msg.getByTestId('sys-route-close').click();
    await expect(msg).toHaveCount(0);
    // выбор персонажа запомнен в настройках
    expect(await page.evaluate(() => JSON.parse(localStorage.getItem('mock-settings')!).systems.route_char)).toBe(all[0].charId);
  });

  test('«Маршрут в игре»: несколько персонажей (?esi=two) — выбор, кому ставить, запоминается', async ({ page }) => {
    await openMain(page, 'systems', 'esi=two');
    await pickBase(page, 'dod', 'Dodixie');
    const who = page.getByTestId('sys-route-char');
    await expect(page.getByTestId('sys-route-who')).toContainText('Маршрут ставить');
    await expect(who.locator('option')).toHaveText(['Main Pilot', 'Alt Pilot']);
    // по умолчанию — «активное окно EVE» (в демо первый персонаж)
    await expect(who.locator('option:checked')).toHaveText('Main Pilot');
    await who.selectOption({ label: 'Alt Pilot' });
    await expect(row(page, 'Botane').getByTestId('sys-route')).toHaveAttribute('title', /\(Alt Pilot\)$/);
    await row(page, 'Botane').getByTestId('sys-route').click();
    const msg = page.getByTestId('sys-route-msg');
    await expect(msg).toContainText('Откроется страница входа EVE для Alt Pilot');
    await msg.getByTestId('sys-route-allow').click();
    await expect(msg).toContainText('отправлен в клиент EVE — Alt Pilot');
    const calls = await page.evaluate(() => (window as any).__abyssRouteCalls);
    expect(calls).toHaveLength(1);
    // выбор запомнен: после перезагрузки — снова Alt, и право у него уже есть (без вопроса)
    await page.reload();
    await expect(page.getByTestId('sys-route-char').locator('option:checked')).toHaveText('Alt Pilot');
    await row(page, 'Dodixie').getByTestId('sys-route').click();
    await expect(page.getByTestId('sys-route-msg')).toHaveAttribute('data-kind', 'ok');
    // у Main права ещё нет — для него снова вопрос
    await page.getByTestId('sys-route-char').selectOption({ label: 'Main Pilot' });
    await row(page, 'Dodixie').getByTestId('sys-route').click();
    await expect(page.getByTestId('sys-route-msg')).toHaveAttribute('data-kind', 'ask');
  });

  test('«Маршрут в игре»: понятные ошибки — персонаж не в игре, нет права, сеть, EVE не подключён', async ({ page }) => {
    const go = async (q: string) => {
      await openMain(page, 'systems', q);
      if (!(await page.getByTestId('sys-base').count())) await pickBase(page, 'dod', 'Dodixie');
      await row(page, 'Botane').getByTestId('sys-route').click();
      const msg = page.getByTestId('sys-route-msg');
      if ((await msg.getAttribute('data-kind')) === 'ask') await msg.getByTestId('sys-route-allow').click();
      return msg;
    };
    let msg = await go('route=fail');
    await expect(msg).toHaveAttribute('data-code', 'not_in_game');
    await expect(msg).toContainText('Main Pilot сейчас не в игре (или клиент ещё не вошёл) — маршрут ставится только в запущенный клиент');
    await expect(msg).toContainText('HTTP 504');
    msg = await go('route=net');
    await expect(msg).toHaveAttribute('data-code', 'network');
    await expect(msg).toContainText('Нет связи с EVE ESI');
    await expect(msg).toContainText('connection refused');
    msg = await go('route=noscope');
    await expect(msg).toHaveAttribute('data-code', 'need_scope');
    await expect(msg).toContainText('Нет права ставить маршрут — нажмите ещё раз и разрешите его при входе EVE');
    // ошибка — тоже ровно один запрос, без повторов (noscope до запроса не доходит)
    await openMain(page, 'systems', 'route=fail');
    await row(page, 'Botane').getByTestId('sys-route').click();
    await expect(page.getByTestId('sys-route-msg')).toHaveAttribute('data-kind', 'err');
    expect(await page.evaluate(() => (window as any).__abyssRouteCalls.length)).toBe(1);
    // EVE не подключён — подсказка войти, запроса нет
    await openMain(page, 'systems', 'esi=none');
    await row(page, 'Botane').getByTestId('sys-route').click();
    await expect(page.getByTestId('sys-route-msg')).toHaveAttribute('data-kind', 'need_esi');
    await expect(page.getByTestId('sys-route-msg')).toContainText('сначала войдите через EVE');
    expect(await page.evaluate(() => (window as any).__abyssRouteCalls ?? [])).toEqual([]);
  });
});
